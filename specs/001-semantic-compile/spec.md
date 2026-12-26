# 001 首个语义编译切片

[037](../037-semi-additive/spec.md) 增加按实体选择期末明细的 `CLOSING_SUM`。

状态为`implemented`。H101—H111已通过[本地验收](evidence.md)。交付范围为[当前产品边界](../../docs/PROJECT.md)与[Rust设计第8节](../../docs/plans/2026-12-11-semantic-layer-rust-design.md)中的语义编译子集。[依赖审计](dependencies.md)仍因3项传递依赖停维而未通过。

## 目标与边界

[036](../036-fixed-grain-share/spec.md) 增加固定粒度 `FIXED` 和按同一筛选范围计算的 `SHARE`。

[035](../035-ranking-top-n/spec.md) 增加聚合后 `RANK()`、`DENSE_RANK()` 和按排名别名筛选的 `QUALIFY`。

[034](../034-rolling-window/spec.md) 增加按业务日滚动的 `ROLLING_7D` 和 `ROLLING_30D`，支持 SUM 和窗口内精确去重。

[033](../033-period-to-date/spec.md) 增加按业务日累计的 `MTD`、`YTD` 度量引用，展示过滤在累计后生效。

[032](../032-period-comparison/spec.md) 增加受限的自然日、月度量比较函数。请求和响应结构不变，比较查询的 WHERE 决定本期展示范围。

[002 SQL 来源](../002-sql-source/spec.md) 取代了 001 原先只接受表名、拒绝所有 SQL 来源的约定。`source` 现可使用受限的单表 SELECT 或一次 INNER / LEFT 等值 JOIN。H111 的普通 SELECT 和块标量 SELECT 已改为等价性验收。H106 对消费查询 JOIN 的拒绝、表名来源的行为和[原始验收记录](evidence.md)保留。

建立一个可经API和CLI观察的最小语义编译闭环：请求内定义 → PG AST → 公开字段绑定 → MEASURE展开 → DataFusion类型化LogicalPlan。查询粒度由消费查询决定；隐藏源字段不能从消费查询直接访问。

定义体采用Spark metric_view 0.1的YAML结构（version/source/filter/dimensions/measures）。物理表schema来自请求内独立的catalog文档，不读取真实表。生产环境的catalog由数据目录或元数据接口提供，本切片只定义其文档形状。定义不持久化、不依赖会话；JSON请求是传输合同，不是模型管理系统。计算基座使用DataFusion及兼容Arrow。产品不执行数据查询；测试可用内存数据执行编译出的同一个计划作为语义oracle。

范围外的功能包括 `CREATE VIEW ... WITH METRICS` DDL、0.1以外的YAML版本、Spark表达式方言（表达式保持PG，Spark原文需先迁移）、后端物理类型到类型标签的映射、目录/版本管理、持久化、管理界面、后端连接、目标SQL生成、消费查询 JOIN、CTE、子查询、窗口、派生指标、UDF、远端执行和本地补偿策略。本切片仅覆盖Spark能力矩阵中的一部分，不宣称达到完整能力下限。Doris/Druid/PrestoDB适配另立切片。

## 输入合同

`POST /v1/compile`，Content-Type为`application/json`。CLI有两种互斥形式，均离线调用同一编译核心，不启动或请求HTTP服务：`metric compile --request <path|->`读取与API相同的JSON请求（`-`表示stdin）；`metric compile --name <视图名> --metric-view <yaml路径> --catalog <json路径> --query <path|->`分别读取定义体、catalog和查询，由CLI组装为同一请求。

```json
{
  "input_dialect": "postgresql",
  "semantic_profile": "metric_pg@1",
  "metric_view": {
    "name": "sales_metrics",
    "definition": "version: \"0.1\"\nsource: sales\nfilter: amount >= 0\ndimensions:\n  - name: region\n    expr: region\nmeasures:\n  - name: revenue\n    expr: SUM(amount)\n  - name: orders\n    expr: COUNT(*)\n"
  },
  "catalog": {
    "tables": [
      {
        "name": "sales",
        "columns": [
          {"name": "region", "type": "utf8", "nullable": true},
          {"name": "amount", "type": "int64", "nullable": true}
        ]
      }
    ]
  },
  "query": "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region"
}
```

metric_view.definition是一份YAML文档字符串，上例展开为：

```yaml
version: "0.1"
source: sales
filter: amount >= 0
dimensions:
  - name: region
    expr: region
measures:
  - name: revenue
    expr: SUM(amount)
  - name: orders
    expr: COUNT(*)
```

请求字段全部必填，拒绝未知JSON字段。只接受所列dialect/profile值，不能静默回退Generic dialect；profile表示逐步实现的合同，响应还须注明本切片能力范围。

HTTP接受`application/json`（可带charset参数）。JSON语法和请求形状错误统一定位根路径，分文件模式的catalog文档格式错误定位`/catalog`。分文件模式默认使用上述dialect与profile，定义体和查询读取UTF-8文本，按组装后的紧凑JSON检查请求体预算。各输入流均限量读取。

定义体字段与Spark metric_view 0.1一致：version、source必填；filter可省略或为null；dimensions可省略或为空；measures至少一个；每个维度/度量恰好有name和expr。视图名称不在定义体内（Spark中来自CREATE VIEW），由metric_view.name提供。YAML读取规则：单个文档、根为mapping；标量一律按文本读取，因此`version: 0.1`与`version: "0.1"`等价；拒绝未知键、重复键、锚点、别名、显式tag和多文档。plain风格的空值、`~`、`null`、`Null`、`NULL`表示null：filter为null等同省略，dimensions、measures为null等同空列表，其余字段为null即拒绝；带引号的同名文本仍是文本。流首BOM忽略；含NUL字符的定义体拒绝。version仅接受0.1。

`source` 优先按完整的 PG 表名解析。表名可多段，未引用的标识符折叠为小写，双引号精确匹配，各段均不接受单引号。表名必须与 catalog 中恰好一张表的 name 逐段相等，无默认 catalog、schema 或会话上下文。仅在无法解析为表名时，才按 [002 来源语法和作用域](../002-sql-source/spec.md#来源语法和作用域) 解析 SQL。定义中的源列此时仅限 SELECT 的投影输出。

catalog.tables 每项有 name（以点分隔的表全名）和 columns。只有被 source 引用的表参与校验。name 为 1—3 段，至少一列，列名唯一，每列 type 支持 `utf8`、`int64`、`boolean`、[009 固定精度 decimal(p,s)](../009-decimal-semantics/spec.md) 和 [024 date、timestamp 与业务日期转换](../024-temporal-types/spec.md)。该表任一列类型不支持即拒绝，包括浮点和未指定精度的 decimal。其余表不校验。

metric_view.name、被引用表名的各段及其列名、维度和度量名均限制为小写ASCII标识符`[a-z_][a-z0-9_]*`，单名1—63字节。dimension和measure共用公开命名空间，禁止重名；metric_view.name不得与catalog中任何单段表名相同。SQL未引用标识符按PG规则折叠；双引号标识符精确匹配。仅绑定本请求，无默认schema或会话对象。

## 表达式与查询子集

- dimension.expr 允许源列引用、[003 搜索式 CASE](../003-computed-dimensions/spec.md)、[004 标量函数](../004-scalar-dimensions/spec.md) 和 [005 整数算术](../005-arithmetic-dimensions/spec.md)，可通过公开名称重命名。禁止聚合、MEASURE 及引用其他定义字段。
- measure.expr 允许 `SUM(expr)`、`MIN(expr)`、`MAX(expr)`、`AVG(expr)`、`COUNT(*)`、`COUNT(expr)`、`COUNT(DISTINCT expr)`，以及 [011 聚合结果组合](../011-composite-measures/spec.md)。参数按 [006 聚合参数表达式](../006-measure-input-expressions/spec.md) 绑定到来源输出列，签名见 [007 类型化聚合](../007-typed-aggregates/spec.md)。拒绝嵌套聚合。聚合外可按 [018 派生度量](../018-derived-measures/spec.md) 显式引用同模型度量。未被查询使用的定义也必须校验。
- filter 及查询 WHERE 接受列与同类型字面量的 `= <> < <= > >=` 比较（boolean 仅 `= <>`）、`IS NULL`、`IS NOT NULL`、`AND/OR/NOT` 和括号。数字按列类型精确解析为 int64 或 Decimal。[026 时间过滤](../026-temporal-filter/spec.md) 支持日期和时间点字面量。定义 filter 绑定源列及取日、分桶表达式，消费 WHERE 绑定公开维度，均发生于聚合之前。
- query是恰好一条SELECT，可有末尾分号。FROM恰好是metric_view.name，可带单个表别名；允许其限定的公开字段。SELECT仅为维度引用或`MEASURE(measure_name)`，可带AS别名；输出名称必须唯一，MEASURE必须显式指定输出别名。
- GROUP BY 仅显式维度引用（可带表限定），禁止序号、输出别名、GROUP BY ALL。SELECT 至少输出一列，所选维度和分组维度的集合必须一致。[008 纯维度查询](../008-dimension-only-query/spec.md) 允许显式分组时省略 MEASURE。仅选择度量时仍为全局聚合。
- MEASURE 只允许一个度量标识符参数（可带 FROM 别名限定）。禁止普通表达式参数、维度参数、未知参数、外层 DISTINCT/FILTER/OVER 和聚合嵌套。不能出现在 WHERE 或 GROUP BY。查询不能直接调用 SUM、MIN、MAX、AVG、COUNT，也不能直接投影 measure 名称。
- [019 HAVING](../019-measure-filtering/spec.md) 允许按 `MEASURE(name)` 筛选聚合结果，输出别名不可见。ORDER BY仅输出名称、可选ASC/DESC及NULLS FIRST/LAST；默认ASC NULLS LAST、DESC NULLS FIRST。LIMIT仅0—10000的整数字面量。拒绝SELECT DISTINCT、星号、OFFSET、JOIN、UNION等未列出的语法，不能忽略AST节点或修饰符。

直接引用列的维度继承源列类型与 nullable，计算维度按 003 的分支规则、004 的函数签名、005 的整数运算和 009 的 ROUND 规则推导。SUM、MIN、MAX 返回可空 int64 或 Decimal，[010 AVG](../010-average-measures/spec.md) 返回可空 Decimal，COUNT 系列返回非空 int64。全局空集的 SUM、MIN、MAX、AVG 为 NULL，COUNT 为 0。空集分组无行。SUM 溢出不得绕回。编译阶段不扫描数据，不能预报数据依赖的溢出。除 COUNT(*) 外，各聚合均忽略表达式结果中的 NULL。

SQL语法解析与语义支持分开报告；合法PG AST超出本子集时返回UNSUPPORTED_SYNTAX，不能误报PG语法不合法。无真实schema发现：请求内catalog是编译依据，成功不保证源表存在或后端可执行。

## 输出与错误合同

成功HTTP 200 / CLI退出0，返回同一JSON：

```json
{
  "semantic_profile": "metric_pg@1",
  "capability_set": "semantic_compile_v1",
  "output_schema": [
    {"name": "region", "type": "utf8", "nullable": true},
    {"name": "revenue", "type": "int64", "nullable": true}
  ],
  "logical_plan": {"format": "datafusion_logical_plan_text", "text": "..."},
  "diagnostics": []
}
```

表名来源沿用示例中的 `capability_set = "semantic_compile_v1"`，SQL 来源返回 `"semantic_compile_sql_source_v1"`。两者共用同一语义 profile。

output_schema顺序与SELECT一致，是稳定合同。plan.text仅为调试展示，不承诺跨DataFusion版本文本稳定，不是目标SQL或可反序列化的公共IR。响应来自已绑定且类型检查通过的实际计划；内部不得有MEASURE/未解析指标节点。生产编译路径不得collect或执行TableProvider扫描；schema-only provider的scan应明确失败以防意外执行。

错误结构：`{"error":{"code":"UNKNOWN_FIELD","stage":"query_bind","path":"/query","message":"..."}}`。code/stage/path为稳定机器字段，message不作为精确匹配合同。path是指向请求字段的JSON Pointer；定义体内部按解析后的YAML结构继续寻址，例如`/metric_view/definition/measures/0/expr`，YAML语法错误定位到`/metric_view/definition`并在message中给出行列。根错误用空字符串，不强制首版提供SQL字符偏移。一次返回首个错误，校验顺序为：请求（含定义体尺寸）→视图名称→定义体YAML结构（含measures至少一个）→source及其引用的catalog表→视图名称与表名冲突→filter、维度、度量（按声明顺序解析，按依赖绑定）→查询。

| 情形 | HTTP | code | stage |
|---|---:|---|---|
| JSON错误、缺字段、未知字段、参数形状错误 | 400 | INVALID_REQUEST | request |
| dialect/profile不支持 | 422 | UNSUPPORTED_PROFILE | request |
| 被引用表的名称、列名非法或重复，表无列，表名匹配多张表 | 422 | INVALID_CATALOG | catalog |
| 被引用表的类型标签不支持 | 422 | UNSUPPORTED_TYPE | catalog |
| YAML语法或结构错误、version不支持、重名、非法命名、定义不满足约束 | 422 | INVALID_DEFINITION | definition |
| SQL/表达式无法解析 | 422 | SQL_PARSE_ERROR | definition或query_parse |
| 合法 AST 超出对应子集，如括号包裹的来源查询、消费查询 JOIN | 422 | UNSUPPORTED_SYNTAX | definition或query_bind |
| source表不在catalog；查询试图访问源表、其他关系 | 422 | UNKNOWN_RELATION | definition或query_bind |
| 字段不存在或不在当前公开作用域 | 422 | UNKNOWN_FIELD | definition或query_bind |
| MEASURE参数、位置、修饰符不合法 | 422 | INVALID_MEASURE | query_bind |
| 维度分组或输出名称不合法 | 422 | INVALID_QUERY | query_bind |
| 参数类型、谓词类型不匹配 | 422 | TYPE_ERROR | definition或plan |
| body或结构预算超限 | 413或422 | RESOURCE_LIMIT | request |
| 非JSON媒体类型 | 415 | INVALID_REQUEST | request |
| 内部非预期错误 | 500 | INTERNAL_ERROR | internal |
| 编译并发已满 | 503 | COMPILER_BUSY | request |

优先识别非法MEASURE形状，再应用通用AST白名单。CLI成功JSON写stdout；上述用户错误及本地文件/参数读取错误退出2并写stderr（文件错误code为INPUT_IO_ERROR，stage为request，path为空），内部错误退出1；失败stdout为空。CLI参数语法错误可沿用Clap原生文本。HTTP不回显内部堆栈或系统路径。

预算：请求体最多256 KiB（HTTP超限413，CLI退出2）；定义体YAML最多64 KiB；query、source、filter和每个expr各最多16 KiB；被引用表最多128列，最多32个维度、32个度量；SQL AST深度最多64。其他结构超限HTTP422。检查尺寸后解析，并设置parser递归上限；不得仅在无限递归解析结束后检查。API最多4个编译任务并发，占满即503/COMPILER_BUSY、stage=request，不无限排队；CPU规划通过有界阻塞任务执行。任务完成前保留许可，包括客户端断开后。

`/healthz`保持200。`/readyz`仅当本地编译器初始化成功后返回200（status=ready、capabilities=[compile]），不表示后端查询可用。初始化失败应启动失败。原000切片的compile=404及ready=503已由本切片替代，见[000历史证据](../000-harness/evidence.md)。

## 验收场景

统一oracle数据：`(region, amount)`为`('east',10),('east',20),('west',7),('west',NULL),(NULL,5),('east',-1)`，schema同请求，定义filter为`amount >= 0`。filter先排除NULL和负数，剩4行。无ORDER BY按多重集合比较；显式排序则逐行比较。

| ID | 可观察结果 |
|---|---|
| H101 | 示例查询编译成功，schema为region:utf8?、revenue:int64?；计划经测试内存provider执行得到east=30、west=7、NULL=5；无MEASURE残留。 |
| H102 | 去掉维度和GROUP BY，全局revenue=42、orders=4；WHERE region='east'得到30和2，证明两层filter在聚合前作用。 |
| H103 | 同一数据额外包含nullable utf8源列channel并定义同名维度：六行依序web/store/web/store/web/web；两维分组得到(east,web)=10、(east,store)=20、(west,web)=7、(NULL,web)=5。公开维度改名area→region后仍按源region分组；限定名、大小写折叠和精确双引号按合同处理。 |
| H104 | 无定义filter时SUM(amount)=41、COUNT(*)=6、COUNT(amount)=5、COUNT(DISTINCT region)=2；空输入全局SUM=NULL/COUNT=0，分组为空；两行int64::MAX与1的SUM执行报溢出，不绕回。 |
| H105 | 消费查询直接访问amount、source表sales或裸revenue分别报UNKNOWN_FIELD、UNKNOWN_RELATION、INVALID_MEASURE；MEASURE(region)、MEASURE(revenue+1)、错误位置、DISTINCT/FILTER/OVER修饰均报INVALID_MEASURE。 |
| H106 | SQL解析错误定位/query或具体/definition/.../expr。消费查询中的 JOIN、子查询、维度 HAVING 及星号等合法但超范围 AST 报 UNSUPPORTED_SYNTAX。多条语句拒绝，不能只编译第一条。 |
| H107 | 重名、未知源列、SUM(utf8)、非法布尔filter、聚合参数引用度量及未被使用的坏度量均拒绝；分别断言code/stage/path，不能只断言失败。 |
| H108 | 不支持的profile/type、未知JSON字段、所有预算边界与超限、深度限制及非JSON请求按合同拒绝；4个许可均被持有时下一请求返回COMPILER_BUSY，取消请求不能提前释放运行中任务许可。 |
| H109 | API和CLI处理同一fixture产生相同schema和错误code/stage/path；CLI文件/stdin、退出码与输出流正确；生产编译路径的扫描计数为0；实际HTTP与CLI冒烟通过。 |
| H110 | 分组缺失、输出重名和非法GROUP BY拒绝；ORDER BY region ASC NULLS LAST LIMIT 2在oracle中输出east=30、west=7；ready仅标记compile能力。 |
| H111 | 定义体为 Spark 0.1 结构的 YAML。规格示例原文编译并得到 H101 的结果，`version: 0.1` 与带引号写法等价。`source: sales` 换为单行或块标量的 `SELECT region, amount FROM sales` 后结果相同，外层括号包裹的查询报 UNSUPPORTED_SYNTAX。多段表名按 catalog 全名解析，未引用的表含不支持类型仍可编译。缺 version/source、未知键、重复键、锚点/别名、多文档、非 0.1 版本及 YAML 语法错误报 INVALID_DEFINITION。表不在 catalog 报 UNKNOWN_RELATION，被引用表列重名或表名匹配多张表报 INVALID_CATALOG，含不支持类型报 UNSUPPORTED_TYPE。均断言 code/stage/path。 |

H109的跨入口合同由`api_and_cli_share_compile_contract`验证，生产计划的扫描计数由`production_compile_describes_plan_without_scanning`验证。真实HTTP与CLI冒烟另记入验收证据。
