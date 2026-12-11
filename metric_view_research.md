# Spark Metric View 源码研究与独立语义层提取方案

## 1. 研究范围、结论与证据约定

研究对象是本地 `def/spark`，HEAD 为 `b512b4eb2279426bdafae932a4aeaeb6c4daada3`。开始研究时工作树干净。本文基于该检出版本，不推断所有 Apache Spark 发布版或其他商业发行版具有相同能力。已读取仓库 AGENTS.md；只读研究源码，不构建、不运行测试、不切换分支、不联网。本文是唯一研究输出，位于 Spark 仓库之外。链接均相对于本文，`#L` 指向该版本源码行。

证据标记：**【已实现】** 表示源码存在完整路径；**【静态测试证据】** 表示仓库测试包含相关断言，但本次未运行；**【建议】** 表示独立语义层设计，尚非仓库能力；**【未验证】** 表示缺少执行证据或边界测试，不应作为生产承诺。

核心结论：

1. **这是嵌入 Spark 编译器的语义视图实现。** YAML 定义维度、度量、来源与过滤条件；SQL 使用 `MEASURE(度量名)` 请求聚合；Catalog 保存 YAML 和已分析 schema，读取时重新构建计划。
2. **Metric View 主链路不生成目标数据库 SQL。** 它执行 YAML/SQL → Catalyst Expression/LogicalPlan → 分析与规则替换 → 优化后的 LogicalPlan → SparkPlan。`MEASURE` 是不可执行的聚合标记，必须在分析期消失。
3. **V1 与 V2 均有实现，Catalog 能力并不等于远程 OLAP 方言能力。** V1 用 `CatalogTable`，V2 用 `ViewCatalog` 的 typed `View`；V2 读回后仍进入共同的 Spark 分析路径。
4. **可提取的是定义模型和语义编译思想，不能只复制 metricview 包就得到独立服务。** 源识别已依赖 CatalystSqlParser，校验依赖 Spark Analyzer，列身份依赖 ExprId，执行依赖 SparkSession/Catalog。多 OLAP 需要新增独立绑定、类型与函数语义、关系 IR、方言 lowering、SQL emitter 和执行适配器。
5. **当前测试是兼容性资产，不是本次运行结果。** 覆盖基础聚合、过滤、来源解析上下文、V2 元数据和依赖、错误处理；没有证明任意 SQL、任意查询形状、所有后端方言都可工作。

主证据：[定义模型](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewCanonical.scala#L166)、[重写入口](def/spark/sql/core/src/main/scala/org/apache/spark/sql/catalyst/analysis/ResolveMetricView.scala#L165)、[Measure](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/expressions/aggregate/Measure.scala#L49)、[物理计划生成](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/QueryExecution.scala#L368)。

## 2. 能力清单与明确限制

| 能力 | 当前状态与实际语义 | 证据 |
|---|---|---|
| YAML 定义 | 【已实现】仅注册版本 `0.1`；字段为 version/source/filter/dimensions/measures | [Factory](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewFactory.scala#L27)、[V01](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewSerDeV01.scala#L41) |
| SQL 创建 | 【已实现】`CREATE [OR REPLACE] VIEW [IF NOT EXISTS] ... WITH METRICS LANGUAGE YAML AS $$...$$`，REPLACE 和 IF NOT EXISTS 不能并用 | [解析器](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/SparkSqlParser.scala#L883) |
| 来源 | 【已实现】Catalog asset 名称或 Spark SQL 查询；SQL 查询可含 JOIN/子查询 | [Source.apply](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewCanonical.scala#L92)、[JOIN 依赖测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewV2CatalogSuite.scala#L561) |
| 维度 | 【已实现】标量表达式、函数、CASE、分组和查询过滤 | [CASE 测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L567) |
| 度量 | 【已实现】聚合表达式，如 SUM/AVG/MIN/MAX/COUNT DISTINCT、聚合参数内算术 | [多聚合测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L543)、[算术测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L586) |
| 多个聚合组合成比率 | Serde 可保存 `SUM(amount * weight) / SUM(weight)`；重写接收表达式树；该具体比率的运行正确性【未验证】 | [Serde 字符串断言](def/spark/sql/catalyst/src/test/scala/org/apache/spark/sql/metricview/serde/MetricViewFactorySuite.scala#L349) |
| 动态查询粒度 | 【已实现】由查询 GROUP BY 决定；不分组时全局聚合；维度-only 通过 GROUP BY 查询 | [基础查询测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L441) |
| 排序、分页 | 【已实现】ORDER BY 和 LIMIT 由常规 Spark SQL 承接 | [测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L486) |
| 来源过滤叠加查询过滤 | 【已实现】定义 filter 在源上，查询 WHERE 使用维度，均在聚合之前 | [测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L528) |
| UNION | 聚合后的相同 DataFrame UNION 有【静态测试证据】，覆盖 ExprId 去重 | [测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L744) |
| V1/Hive/V2 Catalog | 【已实现】会话目录与 ViewCatalog；V2 多层 namespace 有测试 | [V2 创建](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/datasources/v2/DataSourceV2Strategy.scala#L449)、[测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewV2CatalogSuite.scala#L446) |
| 定义元数据 | 【已实现】schema、列类型/原表达式、原 YAML、源描述、SQLConf、创建时 catalog/namespace | [V2 构造](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/datasources/v2/CreateV2ViewExec.scala#L77) |
| 依赖 | 【已实现】V2 创建时生成 typed DependencyList；表依赖去重，保留多段标识符 | [收集器](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/command/metricViewCommands.scala#L125) |
| 生命周期 | CREATE/REPLACE、DESCRIBE、DROP VIEW、SHOW VIEWS；V2 重命名/属性更新有测试 | [V2 管理测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewV2CatalogSuite.scala#L834) |
| YAML 原文变更 | 可靠实现路径是 CREATE OR REPLACE；`AlterMetricViewCommand` 仅 case class，无独立 runnable YAML ALTER 实现 | [占位声明](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/command/metricViewCommands.scala#L108) |
| SHOW CREATE TABLE | 【已实现的限制】明确拒绝 metric view，不能靠此导出可重建 DDL | [测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewV2CatalogSuite.scala#L949) |
| 查询原始源列 | 【已实现的限制】非公开维度/度量不能直接查询，如 `sum(count)` 引用隐藏源列会失败 | [测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L465) |
| `MEASURE` 使用范围 | 只替换对当前视图度量属性的引用；普通表、维度、`measure(m + 1)` 被拒绝 | [错误测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L781) |
| `MEASURE(DISTINCT ...)` / FILTER | 【已实现的限制】拒绝外层 DISTINCT/FILTER；定义内 COUNT DISTINCT 是另一回事 | [测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L718) |
| SELECT * | 【静态测试证据】失败；不能把 metric view 当普通明细表 | [测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L645) |
| single-pass resolver | 【已实现的限制】明确列为不支持；强制启用存在失败测试 | [测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L135) |
| 模型 join 关系、时间粒度、累计/同比、度量依赖 DAG、预聚合选择、跨引擎执行 | 当前专用模型/编译链未实现这些独立语义能力。SQLSource 能写 JOIN，不等于有关系基数和防重复计数模型 | [V01 模型](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewSerDeV01.scala#L41) |

直接 JOIN 两个未聚合 metric view、任意窗口查询、HAVING、ROLLUP/CUBE/GROUPING SETS 不宜一概宣称支持。`MetricViewReadOperation` 只穿过 Filter/Expand/Project/SubqueryAlias 查找单个占位节点，没有穿过 Join 的逻辑；出现 Expand 分支说明考虑了相应形状，不等于所有 grouping sets 组合经过测试。[匹配器](def/spark/sql/core/src/main/scala/org/apache/spark/sql/catalyst/analysis/ResolveMetricView.scala#L293)。

## 3. 总体架构与源码分层

```mermaid
flowchart TD
  D[CREATE VIEW WITH METRICS + YAML] --> P[SQL Parser: CreateMetricView]
  P --> C{目标 Catalog}
  C --> V1[ResolveSessionCatalog / CreateMetricViewCommand]
  C --> V2[DataSourceV2Strategy / CreateV2MetricViewExec]
  V1 --> A[MetricViewHelper / planWrite / Analyzer]
  V2 --> A
  A --> S[分析 schema 与 metadata]
  S --> STORE[Catalog 保存 YAML + schema + 上下文]
  Q[SELECT ... MEASURE ...] --> LOAD[加载 Catalog 定义]
  STORE --> LOAD
  LOAD --> R[planRead / MetricViewPlaceholder]
  R --> CTX[ViewResolution 解析 source/filter]
  CTX --> RW[ResolveMetricView 展开维度与度量]
  RW --> CK[CheckAnalysis]
  CK --> OPT[Optimizer / EliminateView]
  OPT --> PH[SparkPlanner / SparkPlan]
  PH --> EX[Spark 执行 / 数据源扫描与可选下推]
```

### 3.1 提取文件分层表

| 层 | 当前文件/关键入口 | 职责 | 提取处置【建议】 |
|---|---|---|---|
| YAML wire model | [MetricViewSerDeV01.scala](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewSerDeV01.scala#L22) | v0.1 字段、canonical 转换 | 可迁移到 definition 模块，保留格式兼容测试 |
| 版本分派 | [MetricViewFactory.scala](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewFactory.scala#L22) | 按版本解析/序列化、异常包装 | 可移植，补充错误位置/大小限制 |
| 序列化基础 | [MetricViewSerDeBase.scala](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewSerDeBase.scala#L28)、[JsonUtils.scala](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/JsonUtils.scala#L23) | Jackson YAML/Scala 模块、列 metadata JSON | 保留 wire 逻辑，移除 Spark Metadata 依赖 |
| canonical model | [MetricViewCanonical.scala](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewCanonical.scala#L49) | Source/Column/表达式字符串、属性 | 拆开纯 DTO 与 CatalystSqlParser 来源判定 |
| 定义编译 | [MetricViewPlanner.scala](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/util/MetricViewPlanner.scala#L31) | source/filter/列表达式解析，生成占位计划 | 重写为 AST→绑定→IR；Spark 版保留为 adapter |
| Catalyst 节点 | [metricViewNodes.scala](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/logical/metricViewNodes.scala#L33) | InputColumn/CreateMetricView/Placeholder/Resolved | 留在 Spark adapter，不进入独立核心 |
| 语义重写 | [ResolveMetricView.scala](def/spark/sql/core/src/main/scala/org/apache/spark/sql/catalyst/analysis/ResolveMetricView.scala#L165) | 建模 schema、按 ExprId 替换 Measure、维度投影 | 提取算法规格，改写为符号 ID 和类型化 IR |
| 定义管理 | [metricViewCommands.scala](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/command/metricViewCommands.scala#L38) | 创建、临时对象验证、依赖收集 | 拆成 DefinitionService、MetadataResolver、Repository |
| V2 创建 | [CreateV2MetricViewExec.scala](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/datasources/v2/CreateV2MetricViewExec.scala#L36) | typed View 参数与扩展钩子 | Spark Catalog adapter |
| 公共视图持久化 | [CreateV2ViewExec.scala](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/datasources/v2/CreateV2ViewExec.scala#L43)、[views.scala](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/command/views.scala#L914) | schema alias、properties、上下文、存储操作 | 不直接复制为通用库；以 Repository 协议承接 |
| 读取和上下文 | [SessionCatalog.scala](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/catalog/SessionCatalog.scala#L1158)、[ViewResolution.scala](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/ViewResolution.scala#L81) | 按 YAML 重建，固定创建上下文 | 改造成显式 CompileContext，避免线程本地依赖 |
| 函数与校验 | [Measure.scala](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/expressions/aggregate/Measure.scala#L49)、[CheckAnalysis.scala](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/CheckAnalysis.scala#L677) | 不可执行标记及残留错误 | 独立 SemanticQuery 中直接用 MeasureRef |
| 查询执行 | [QueryExecution.scala](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/QueryExecution.scala#L344) | Spark 优化、物理规划、执行准备 | 只由 Spark adapter 使用；多 OLAP 另建执行层 |

专用 metricview 包共七个 Scala 文件，全部已读。主命令、ResolveMetricView、CreateV2MetricViewExec 以及三个执行套件和 serde 套件也已阅读全文。外围集成依据独立核查补充，关键路径列于第 9 节。

## 4. YAML、SQL 定义的解析、校验与持久化

### 4.1 真正支持的定义格式

```sql
CREATE VIEW sales_metrics
WITH METRICS
LANGUAGE YAML
AS $$
version: "0.1"
source: sales
filter: status = 'paid'
dimensions:
  - name: region_upper
    expr: upper(region)
measures:
  - name: revenue
    expr: sum(amount)
  - name: avg_amount
    expr: avg(amount)
$$;
```

这是 SQL DDL 容器里的 YAML，不是 `LANGUAGE SQL` 的 metric 定义。`source` 的字符串可以是 SQL 查询，这是第二层 SQL；`expr` 和 `filter` 则是 SQL 表达式。需要区分四个入口：DDL SQL、YAML 文档、来源 SQL、表达式 SQL。

当前专用实现接收 YAML 文本，未发现直接按外部 `.yaml` 文件路径加载定义的入口；应用可以自行读取文件再提交 DDL，但那是调用方的工作。`LANGUAGE SQL` 的 metric 定义被解析器明确拒绝，不能把来源允许 SQL 查询理解成支持另一套纯 SQL 指标定义语法。[语言限制与正文提取](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/SparkSqlParser.scala#L904)。

**源码注释有过时示例，不能照抄。** ResolveMetricView 顶部文档写了 `source: {asset: ...}`、`where`、`select` 和 `expression: dimension(...)`；实际 V01 类型和 serde 测试使用 `source: 字符串`、`filter`、`dimensions/measures` 的 `name/expr`。本文以执行代码为准。[过时注释](def/spark/sql/core/src/main/scala/org/apache/spark/sql/catalyst/analysis/ResolveMetricView.scala#L41)、[实际类型](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewSerDeV01.scala#L41)。

### 4.2 解析层次

1. ANTLR 语法提供 createMetricView 分支，AST builder 检查重复 COMMENT/TBLPROPERTIES/LANGUAGE/WITH METRICS，拒绝不支持语言，构造与 V1/V2 无关的 `CreateMetricView`。目标还只是 UnresolvedIdentifier，YAML 作为 originalText 保存。[语法](def/spark/sql/api/src/main/antlr4/org/apache/spark/sql/catalyst/parser/SqlBaseParser.g4#L588)、[builder](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/SparkSqlParser.scala#L883)。
2. `MetricViewFactory.fromYAML` 先只读取 version，再按 handler 反序列化为 MetricViewV01；version handler 只有 `0.1`。Jackson YAML + DefaultScalaModule 完成字段映射，SnakeYAML DumperOptions 控制输出格式。它不是基于 JSON Schema 的完整语义校验器。[Factory](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewFactory.scala#L43)、[mapper](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewSerDeBase.scala#L34)。
3. `toCanonical` 将 dimensions 排在 measures 之前，生成从 0 连续递增的 ordinal；canonical 的 where 对应 wire 格式的 filter。表达式此时仍是字符串。[转换](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewSerDeBase.scala#L155)。
4. `Source.apply` 先尝试 CatalystSqlParser.parseMultipartIdentifier，成功为 AssetSource；否则尝试 parseQuery，成功为 SQLSource；空来源或两者都失败抛验证错误。因此 canonical 层已经不是纯引擎无关模块。[判定](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewCanonical.scala#L92)。
5. `MetricViewPlanner.parseYAML` 将 AssetSource 变成 UnresolvedRelation，将 SQLSource 用 session parser.parsePlan 解析；filter 包装为 Filter。`buildInputColumns` 将每个 expr 用 parseExpression 解析，得到 DimensionInputColumn 或 MeasureInputColumn，并把 metadata JSON 转为 Spark Metadata。[实现](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/util/MetricViewPlanner.scala#L96)。

### 4.3 校验不是单个 YAML validator

校验分布在多层：

- YAML/版本/来源结构校验：MetricViewFactory 与 Source.apply；错误在 Planner 中转成 `INVALID_METRIC_VIEW_YAML`。注意 `parseYAML` 的 try/catch 包围的是 fromYAML，之后 `buildInputColumns` 的 metadata 长度校验不在该 catch 内，不应承诺所有错误有同一 Spark error class。[代码](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/util/MetricViewPlanner.scala#L110)。
- 表达式长度：Column.getColumnMetadata 对 expr 限制为 `1 * 1024`，使用字符串 length，不能描述成严格 1024 UTF-8 字节；source SQL 与 filter 描述属性是截断，不是同样拒绝。[长度检查](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewCanonical.scala#L125)。
- optional reference：planWrite 拒绝 source/filter/维度/度量中的 `x?`，避免创建时未匹配的名称在读者会话重新绑定。[实现](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/util/MetricViewPlanner.scala#L50)。
- 名称、类型、函数、聚合合法性：依赖 Analyzer。创建时构造按全部维度分组的 Aggregate，解析并检查，用结果 schema 确定输出类型。这只是定义编译，不执行聚合，不生成预计算数据。
- 用户列重命名：校验列数，aliasPlan 保留 metric metadata，检查重复输出列名；类型推导使用真实来源 schema。[V1](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/command/metricViewCommands.scala#L58)、[V2](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/datasources/v2/CreateV2ViewExec.scala#L77)。
- 临时对象：执行分析时捕获 IDENTIFIER 内临时变量引用，按 legacy 配置决定拒绝；source/filter 的临时函数禁止，维度/度量的临时函数当前仍可使用。不能概括为整个定义完全不依赖会话。[helper](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/command/metricViewCommands.scala#L177)。
- 循环/深度：替换时检查引用环；读取嵌套视图计入 maxNestedViewDepth。不得把引用环检查和一般度量依赖 DAG 混为一谈。[循环检查](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/command/views.scala#L635)、[读取上下文](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/ViewResolution.scala#L91)。

尚未看到统一的语义模型验证器定义「每个 measure 必须包含聚合」「所有维度不可聚合」「所有 metric 引用形成 DAG」等独立规则；实际可接受性由构造的 Aggregate 与通用 Spark 分析器共同决定。不要把 `MeasureExpression` 的类型名误认为已经完成这类语义证明。

### 4.4 V1 与 V2 的写入差异

| 事项 | V1 / session catalog | 非 session V2 |
|---|---|---|
| 分派 | ResolveSessionCatalog 将 CreateMetricView 改成 CreateMetricViewCommand | 保留 CreateMetricView，由 DataSourceV2Strategy 匹配 |
| YAML 分析时机 | command.run 中 | physical planning strategy 中 |
| schema 和定义 | ViewHelper.prepareTable → CatalogTable(METRIC_VIEW) | V2ViewPreparation.buildViewInfo → View.Builder |
| 正文 | viewText / viewOriginalText 原 YAML | queryText 原 YAML |
| 上下文 | view properties 编码的 catalog/namespace/SQLConf | View typed currentCatalog/currentNamespace/sqlConfigs |
| 列注解 | StructField metadata | columns metadataInJSON |
| 依赖 | 本专用创建路径没有调用 collectTableDependencies 写 typed list | 明确计算并传 Some(DependencyList)，即使为空 |
| 替换 | 先分析和 prepareTable；验证通过后 uncache、drop、create | 构造 View 后 uncache、catalog.createOrReplaceView |
| 原子性 | drop/create 不是自动原子事务 | 取决于具体 ViewCatalog 实现，接口调用本身不证明事务原子性 |

证据：[V1 分派](def/spark/sql/core/src/main/scala/org/apache/spark/sql/catalyst/analysis/ResolveSessionCatalog.scala#L290)、[V1 写入](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/command/metricViewCommands.scala#L70)、[V2 strategy](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/datasources/v2/DataSourceV2Strategy.scala#L449)、[V2 run](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/datasources/v2/CreateV2ViewExec.scala#L148)。

V1 新定义预检查失败会保留旧视图，已有重名列失败测试；这不意味着在 drop 后发生存储故障也能自动恢复。V2 `IF NOT EXISTS` 的 run 短路发生在 buildViewInfo 前，但 YAML 已可能在 strategy 中分析，不能声称存在对象时绝不解析新 YAML。V2 缺少 ViewCatalog 能力时产生 `MISSING_CATALOG_ABILITY.VIEWS`。

描述属性由 `metricView.getProperties` 生成：`metric_view.from.type`、`metric_view.from.name` 或 `metric_view.from.sql`、可选 `metric_view.where`。SQL/where 最大保留 1024 字符，完整重放必须读取原 YAML。合并顺序 `properties ++ metricView.getProperties` 意味着描述字段覆盖同名用户属性。[属性生成](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/metricview/serde/MetricViewCanonical.scala#L172)。

依赖收集器识别 persistent View、DataSourceV2Relation、HiveTableRelation、带 CatalogTable 的 LogicalRelation，遍历子计划和表达式中的 SubqueryExpression，并 distinct。V1 名称规范成 `[spark_catalog, db, table]`；V2 保留任意 namespace 层级。它在普通 persistent View 节点停下，记录直接依赖；但已展开的 metric view 为 ResolvedMetricView，而此函数没有同样的专门停止分支，因此不能无条件宣称所有视图子类都严格保留直接依赖边界。该边界需要额外测试。[收集函数](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/command/metricViewCommands.scala#L125)。

## 5. 读取、查询解析与计划演变

### 5.1 读取上下文

SessionCatalog 发现 METRIC_VIEW 后，从 viewText 读取 YAML，在 View.effectiveSQLConf 下 planRead；expectedSchema 来自持久化 schema，转换为有 ExprId 的 outputMetrics。随后给 source 计划打 Catalog-only 标记，避免外部 supplied relation 代替真实目录对象。[读取](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/catalog/SessionCatalog.scala#L1158)。

Analyzer 的 ResolveRelations 分支调用 ViewResolution.resolveMetricView，在创建时 catalog/namespace 与 captured SQLConf 内解析 child（source 与 filter），并立即 checkAnalysis。维度/度量表达式随后在外层查询分析过程中解析，不能说整个视图所有表达式都在相同隔离上下文中绑定。[Analyzer 分支](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/Analyzer.scala#L1509)、[ViewResolution](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/ViewResolution.scala#L81)。

`legacy.useCurrentConfigsForView` 类配置可切换使用当前 SQLConf，但不会把来源名称解析改为读者当前 namespace。临时同名视图不能遮蔽已持久化来源。创建时上下文是会话当前 catalog/namespace，不应误认为自动等于目标对象所在 namespace。[创建上下文字段](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/datasources/v2/CreateV2ViewExec.scala#L110)、[迁移说明](def/spark/docs/sql-migration-guide.md#L59)。

### 5.2 创建计划：只为 schema，不进行物化

以下为对应源码的真实片段：

```scala
case mvp: MetricViewPlaceholder if mvp.isCreate && mvp.child.resolved =>
  val (dimensions, measures) = buildMetricViewOutput(mvp.inputColumns)
  Aggregate(
    dimensions.map(_.toAttribute).toSeq,
    (dimensions ++ measures).toSeq,
    mvp.child
  )
```

[ResolveMetricView.scala](def/spark/sql/core/src/main/scala/org/apache/spark/sql/catalyst/analysis/ResolveMetricView.scala#L175)。buildMetricViewOutput 把每个原表达式包装为带 metadata 的 Alias。该 Aggregate 使 Analyzer 能推导 `sum(int)` 等聚合的输出类型，也使不合法表达式进入标准分析错误路径。创建用全部维度不意味着以后查询必须按全部维度分组。

### 5.3 查询计划：粒度由消费查询决定

假设上述 sales 表含数据：

| region | amount | status |
|---|---:|---|
| east | 10 | paid |
| EAST | 20 | paid |
| west | 30 | paid |
| east | 99 | pending |

消费查询：

```sql
SELECT region_upper, MEASURE(revenue) AS revenue, MEASURE(avg_amount) AS avg_amount
FROM sales_metrics
WHERE region_upper = 'EAST'
GROUP BY region_upper
ORDER BY revenue DESC
LIMIT 10;
```

按 SQL 语义推导结果为 `EAST, 30, 15`。这是根据源码路径构造的端到端说明实例，**本次没有实际执行**。仓库有等价的源表对照测试，但并非上述同一 fixture。

简化计划演变如下，省略具体 ExprId、类型转换、SubqueryAlias 和优化器生成的辅助节点：

```text
A. 读取定义后、替换前
Limit / Sort
  Aggregate(group=[region_upper#d],
            output=[region_upper#d, Measure(revenue#m1), Measure(avg_amount#m2)])
    Filter(region_upper#d = 'EAST')
      MetricViewPlaceholder(output=[region_upper#d, revenue#m1, avg_amount#m2])
        Filter(status = 'paid')
          Relation(sales)

B. ResolveMetricView 替换维度并移除 Measure
Limit / Sort
  Aggregate(group=[region_upper#d],
            output=[region_upper#d, sum(amount), avg(amount)])
    Filter(region_upper#d = 'EAST')
      ResolvedMetricView(sales_metrics)
        Project(source aliases..., UpCast(upper(region), storedType) AS region_upper#d)
          Filter(status = 'paid')
            Relation(sales)

C. 固定点继续解析、CheckAnalysis、Optimizer
Limit / Sort
  Aggregate(group=[upper(region)], output=[upper(region), sum(amount), avg(amount)])
    Filter(status = 'paid' AND upper(region) = 'EAST')
      Scan(required columns of sales)

D. SparkPlanner / physical preparation
SparkPlan：扫描、过滤、投影、聚合、可能的 exchange、排序/limit
（HashAggregate/SortAggregate/AQE 等具体选择取决于类型、配置、统计与数据源）
```

C 是语义等价的示意形状，不是本次 EXPLAIN 输出；实际优化可能保留 Project、拆分条件、改变聚合或 LIMIT 形状。

读路径实现的关键步骤：

1. `MetricViewReadOperation` 要求 Aggregate 已 resolved，且其下可找到 MetricViewPlaceholder。Placeholder 的 resolved 仅取决于 child；它提供已存储输出属性以便用户查询先完成名称解析。
2. `buildMetricViewColumns` 将 outputMetrics 与 inputColumns **按位置 zip**。这解释了为什么 DDL 重命名后仍可对应原 YAML 列，也意味着列顺序一致是重要隐含契约。
3. 构造维度 Project：维度 Alias 复用 output ExprId，使用 UpCast 到保存的数据类型；源列遇到维度同名时过滤，其他源列加 Alias，帮助 DeduplicateRelations 保持引用身份。
4. 用 ResolvedMetricView 包住 Project，留下语义视图边界标记，方便循环检测等步骤。
5. 以度量 ExprId 建 map，将匹配的 Measure aggregate expression 替换为 YAML 中的原聚合表达式。新增的原表达式在后续固定点分析中绑定到来源。

真实替换代码：

```scala
case AggregateExpression(Measure(a: AttributeReference), _, _, _, _)
  if measuresMap.contains(a.exprId) =>
  measuresMap(a.exprId).expr
```

[重写函数](def/spark/sql/core/src/main/scala/org/apache/spark/sql/catalyst/analysis/ResolveMetricView.scala#L276)。它既不是字符串替换，也不把保存的聚合结果再 SUM 一次；每次查询从来源表达式重新聚合。名称相同但 ExprId 不同的属性不会因纯文本碰巧一致被替换。

源列被内部 Project 暴露，是为了展开后的度量表达式绑定，不是公开可查询 API；用户初次解析只能看见 catalog schema。维度名与来源列名冲突、同名表达式重绑定和多次使用相同视图值得专门回归测试，独立实现宜改用显式 SourceColumnId 与 DimensionId，避免依赖字符串遮蔽规则。

### 5.4 聚合标记必须消失

FunctionRegistry 注册 `measure`；Measure 继承 `UnevaluableAggregateFunc`，自身无执行算法。FunctionResolution 在重写前拒绝外层 DISTINCT/FILTER，避免替换时丢失其语义。CheckAnalysis 对残留 Measure 报 `INVALID_MEASURE_FUNCTION_USAGE`。Optimizer 的 Finish Analysis 阶段调用 EliminateView，后者也把 ResolvedMetricView 替换为 child。

证据：[注册](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/FunctionRegistry.scala#L886)、[修饰限制](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/FunctionResolution.scala#L745)、[残留检查](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/CheckAnalysis.scala#L677)、[消除标记](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/view.scala#L36)、[优化器注册](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/optimizer/Optimizer.scala#L361)。

### 5.5 到底有没有生成 SQL

**Metric View 专用链路没有将整个语义查询 render 成目标 OLAP SQL 的阶段。** 源码文档中 `=> SELECT ...` 是等价语义说明；`Expression.sql` 主要用于打印/错误信息，也不构成完整目标 SQL 编译器。QueryExecution 先 analyzer.executeAndCheck，随后 optimizer.executeAndTrack，再 createSparkPlan/prepareForExecution。[分析](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/QueryExecution.scala#L220)、[优化](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/QueryExecution.scala#L344)、[物理](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/QueryExecution.scala#L368)。

但不能因此写成「Spark 完全不生成 SQL」。Spark 的 JDBC 数据源已有表达式编译、SQL query builder、聚合下推：`JdbcDialects.compileExpression`、`JdbcSQLQueryBuilder.build`、`JDBCScanBuilder.pushAggregation` 会尝试编译表达式并探测远程 schema，不能下推时返回失败，由 Spark 承担相应工作。这是数据源优化基础设施，不是 metric_view 自带多 OLAP 语义编译器；可参考方言规则，不能把局部下推误认为完整编译能力。[方言](def/spark/sql/core/src/main/scala/org/apache/spark/sql/jdbc/JdbcDialects.scala#L705)、[SQL builder](def/spark/sql/core/src/main/scala/org/apache/spark/sql/jdbc/JdbcSQLQueryBuilder.scala#L226)、[聚合下推](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/datasources/v2/jdbc/JDBCScanBuilder.scala#L110)。

## 6. 关键技术选型与取舍

| 现有选型 | 收益 | 独立提取成本 |
|---|---|---|
| Scala case class/sealed trait | 模型清晰，模式匹配自然 | private[sql] 与 Spark 包依赖需解除 |
| Jackson YAML + Scala Module | 可版本化 wire model，可往返 | 仍需语义校验、诊断位置、重复键与输入规模策略 |
| ANTLR + Catalyst SQL parser | 不重造 Spark SQL 语法；表达式能力丰富 | 一旦接受任意 Spark SQL，移植支持面非常大 |
| Catalyst LogicalPlan/Expression | 复用名称解析、聚合规则、类型、优化器 | 与 SessionState、SQLConf、ExprId、Catalog 紧耦合 |
| 分析器固定点规则 | 新表达式可在后续迭代完成绑定 | 规则顺序与“先 resolved 再展开”的隐含契约复杂 |
| 创建时 Aggregate 推 schema | 避免另写聚合返回类型推导 | 独立层须建立函数签名、类型系统与 nullability |
| YAML 原文作为持久化真源 | 可重放，兼容原定义 | schema 漂移和上下文版本需要治理；不可依赖截断属性重放 |
| V1/V2 普通视图接口扩展 | 复用管理命令、Hive 与插件生态 | METRIC_VIEW 类型必须在多层 roundtrip 中保留 |
| Spark 常规物理执行 | 可直接接入 Spark 数据源和调度 | 不是轻量级纯 SQL 服务；下推效果依赖连接器 |

当前 POM 指向 Scala 2.13.18，Catalyst 依赖 jackson-dataformat-yaml，sql/api 依赖 antlr4-runtime；这些是当前源码构建选择，不是独立服务必须遵守的语言限制。[根 POM](def/spark/pom.xml#L177)、[Catalyst POM](def/spark/sql/catalyst/pom.xml#L145)、[API POM](def/spark/sql/api/pom.xml#L77)。

## 7. 独立语义层：具体提取方案【建议，未实现】

### 7.1 两条路径与推荐边界

**路径 A：保留 Spark 的服务封装。** 用外部 API 管理 YAML，内部调用 SparkSession 创建/查询 metric view，数据仍由 Spark 执行。优点是最快复用已有分析语义、Catalog 与测试；缺点是仍依赖 Spark，不满足“输出多个 OLAP 原生 SQL 并直接执行”的最终目标。可作为迁移参考执行器和差分基准。

**路径 B：独立 compiler + backend adapters。** 提取 YAML wire 格式，定义纯类型 AST/IR，核心不导入 SparkSession、Catalyst、CatalogTable、SQLConf、ExprId。Spark 作为一个参考 adapter；其他 OLAP adapter 各自负责 lowering、SQL 输出和执行。这是推荐目标。

不要将 Scala 私有类直接打 jar 宣称已完成分离。最早可独立的是序列化模型；最难的是“解析后的表达式在什么 schema 和上下文里绑定、以何种聚合粒度计算”。

```mermaid
flowchart LR
  Y[YAML v0.1] --> F[Definition Frontend]
  Q[结构化 SemanticQuery / 受限 SQL Frontend] --> B[Binder + Validator]
  F --> B
  M[MetadataResolver + FunctionRegistry] --> B
  B --> I[Typed Semantic IR]
  I --> O[语义优化 / 粒度检查]
  O --> L[Backend Capability + Lowering]
  L --> E[SQL AST + Emitter]
  E --> X[执行 Adapter]
  X --> DB[目标 OLAP]
  I --> SP[Spark 参考 Adapter]
  R[Definition Repository] --> B
```

### 7.2 分离三种模型

1. **DefinitionDoc**：原 YAML、wire version、未绑定表达式、诊断位置。用于导入导出，不把字符串当已校验代码。
2. **BoundModel**：已绑定来源列、确定类型和 nullability 的维度/度量、依赖、固定上下文、函数版本。用于重复编译查询。
3. **QueryIR / RelIR**：用户选择的 dimensions/measures、前置过滤、聚合后过滤、分组粒度、排序分页，展开后成为 Scan/Filter/Project/Aggregate/Sort/Limit。不能用同一个大 JSON 同时表达三者。

示意接口草图（语言无关 Scala 风格，非现有源码）：

```scala
case class CompileContext(
  catalog: String, namespace: Vector[String], timeZone: String,
  caseSensitive: Boolean, ansiMode: Boolean, semanticVersion: String)
case class ObjectId(parts: Vector[String])
case class SymbolId(value: Long)
case class TypedExpr(node: ExprNode, dataType: SemanticType, nullable: Boolean)
sealed trait ExprNode
case class SourceRef(id: SymbolId) extends ExprNode
case class LiteralValue(value: Any) extends ExprNode
case class Call(functionId: String, args: Vector[TypedExpr]) extends ExprNode
case class AggCall(functionId: String, args: Vector[TypedExpr],
                   distinct: Boolean, filter: Option[TypedExpr]) extends ExprNode
case class MeasureRef(id: SymbolId) extends ExprNode

case class BoundDimension(id: SymbolId, name: String, expr: TypedExpr)
case class BoundMeasure(id: SymbolId, name: String, expr: TypedExpr,
                        aggregationClass: AggregationClass)
case class BoundModel(id: ObjectId, revision: String, source: RelIR,
  dimensions: Vector[BoundDimension], measures: Vector[BoundMeasure],
  context: CompileContext, dependencies: Vector[ObjectId])
case class SemanticQuery(model: ObjectId, revision: String,
  dimensions: Vector[SymbolId], measures: Vector[SymbolId],
  where: Option[TypedExpr], having: Option[TypedExpr],
  order: Vector[OrderKey], limit: Option[Long])
```

实际实现应以强类型 Literal/Type 枚举替代 `Any`。IR 中所有引用必须通过符号表解析，不把用户传来的表达式文本直接拼进 SQL。RelationId/ColumnId 必须与 DimensionId/MeasureId 分开命名空间；多段标识符保持数组，只有 emitter 才 quote/join。

类型至少包括 Boolean、整数宽度、Decimal(p,s)、Float/Double、String/collation、Date、带时区语义的 Timestamp、Null；第一版对 Array/Map/Struct 等复杂类型可明确拒绝。聚合类型系统须记录返回类型、空集合行为、null 输入策略、是否 distinct、是否可分解。AVG 不能通过 AVG(partial_avg) 组合，COUNT DISTINCT 不能简单求和，比例不能平均各分组比率。

### 7.3 定义编译步骤

1. 解析 YAML，校验字段与版本；为原始位置建立诊断映射，保留原文与规范化表示。
2. 分类 source。第一阶段支持显式 asset；兼容旧 `source` 字符串时先采用受控 parser，不能用是否包含 SELECT 的正则猜测。SQLSource 标注 `dialect: spark` 或显式限定为可移植子集。
3. 通过 MetadataResolver 获取来源 schema 和稳定对象身份，将未限定名称在显式 CompileContext 里绑定；记录依赖与 schema fingerprint。
4. 解析、绑定 filter/维度/度量；检查未知名称、重复名称、非法聚合嵌套、非聚合源列、类型、函数能力、非确定性与上下文依赖。
5. 形成 BoundModel，计算 revision/hash，事务式保存原文、schema、上下文、依赖和诊断。描述属性可截断，但不能成为唯一执行依据。
6. 读取模型时检测 schema drift：与保存 schema 比较，对安全提升、列删除、类型不兼容采用显式策略。不要把 Spark 的 SchemaUnsupported 误读为已经实现通用 schema evolution。

### 7.4 查询编译步骤

1. 结构化 API 首先接受 `{dimensions, measures, filters, order, limit}`；兼容 SQL frontend 可第二阶段加受限 SELECT + MEASURE，不承诺第一版就兼容整个 Spark SQL。
2. 绑定公开语义字段，仅允许 dimensions 进入 WHERE，measures 进入 aggregate output/HAVING；按类型检查 filter。
3. 取所需维度构造分组粒度，展开度量到源列表达式。用符号 ID 保证同名维度不会意外改变度量绑定。
4. 组合定义 filter 与用户 WHERE，明确两者均在聚合前；HAVING 单独留在聚合后。固定条件与用户值都成为参数化表达式。
5. 形成关系 IR。第一版要求单后端来源，禁止悄悄跨后端 join；将连接器归属作为绑定结果。
6. Capability checker 决定直接编译、等价重写或报不支持。只有已配置的 Spark fallback 才可回退，返回解释信息与数据移动代价；不能静默改变 null、近似精度或时区语义。
7. emitter 产出 SQL+参数+结果 schema+diagnostics。执行适配器负责会话配置、连接、取消、超时、流式结果与类型归一。

### 7.5 Adapter 与持久化接口草图

```scala
trait DefinitionRepository {
  def get(id: ObjectId, revision: Option[String]): ModelSnapshot
  def put(model: ModelSnapshot, expectedRevision: Option[String]): Revision
}
trait MetadataResolver {
  def resolve(id: ObjectId, ctx: CompileContext): ResolvedSource
}
trait DialectAdapter {
  def id: String
  def capabilities: Capabilities
  def lower(plan: RelIR, ctx: CompileContext): Either[Diagnostics, BackendIR]
  def emit(plan: BackendIR): PreparedSql
}
case class PreparedSql(text: String, params: Vector[TypedParameter],
                       resultSchema: ResultSchema, diagnostics: Vector[Diagnostic])
trait ExecutionAdapter {
  def execute(sql: PreparedSql, options: ExecutionOptions): QueryHandle
  def cancel(handle: QueryHandle): Unit
  def fetch(handle: QueryHandle): ResultStream
}
```

Repository 应提供 revision/CAS 与原子更新；当前 V1 drop/create 的失败窗口不应照搬。缓存 key 至少包括模型 revision、schema/function 版本、后端版本与能力、时区/语义配置及 query shape；参数值可独立，权限会影响可见数据时也必须进入授权与缓存设计。凭据由执行层持有，不写入 YAML/SQL explain。

### 7.6 多 OLAP 方言翻译的具体策略

方言适配不能只替换引号或函数名，应分四层：

| 层 | 适配内容 | 不支持时策略 |
|---|---|---|
| 标识符与参数 | 引号转义、multipart、保留字、占位符/绑定方式 | 无参数绑定时用经类型审查的 literal emitter，不拼用户字符串 |
| 标量语义 | 日期截断、时区、字符串比较、CASE、cast、除法 | 等价表达式重写或拒绝 |
| 聚合语义 | SUM/AVG 返回类型、COUNT DISTINCT、FILTER、空输入/NULL | 能力判定；不得把精确 distinct 偷换为近似 |
| 关系语义 | 子查询、CTE、HAVING、排序 NULL 顺序、分页 | 按后端生成嵌套层或拒绝 |

第一批建议选 Spark 参考后端和一个简单 OLAP 目标，第二批再加入另一种明显不同的方言，例如 ClickHouse 与 PostgreSQL 风格后端。这里是工程候选而非对其当前版本能力的外网核实；所有后端需锁定版本，通过实际验证矩阵确认。

例如前面的模型展开后可以输出以下**建议生成形状**，不是仓库实际生成输出：

```sql
SELECT q.region_upper, SUM(q.amount) AS revenue, AVG(q.amount) AS avg_amount
FROM (
  SELECT UPPER(s.region) AS region_upper, s.amount
  FROM sales AS s
  WHERE s.status = :p_status
) AS q
WHERE q.region_upper = :p_region
GROUP BY q.region_upper
ORDER BY revenue DESC
LIMIT 10
```

`:p_status` / `:p_region` 是示意参数，具体驱动可能要求 `?`、`$1` 或 typed placeholders，交由 adapter 输出。保留投影子查询可以避免依赖各引擎对同层 SELECT alias 在 WHERE/GROUP BY 中可见性的不同规则；若证明安全再做内联。源表、字段引号、SUM/AVG 类型、字符串大小写行为也必须由 binder 和 adapter 确定。

SQLSource 不能盲目透传到另一后端：将其解析进受支持关系 IR，或限制同方言执行；超出子集时返回明确诊断。模型的 WHERE、维度、度量即使形式是字符串，也必须走同一表达式 AST 路径。未来加入 join 图时，需要关系基数、主键/唯一键、join path 和 grain；事实表多对多 join 后 SUM 膨胀必须由验证器拒绝或明确预聚合策略，而不是让 SQL emitter 自行猜测。

## 8. 实施阶段、验收标准与验证矩阵【建议】

| 阶段 | 交付物 | 验收标准 |
|---|---|---|
| P0 行为冻结 | 当前 Spark YAML/查询 fixtures、错误契约、元数据快照 | 锁定本 HEAD；区分测试源码证据与实际运行基线 |
| P1 定义模块 | v0.1 serde、纯 DTO、source parser 接口、Repository | 无 Spark 依赖；往返语义一致；明确原文不保证字节相等 |
| P2 绑定与 IR | schema resolver、类型/函数注册表、显式上下文、符号 ID | 名称隔离、错误诊断、类型与聚合规则通过单元/属性测试 |
| P3 单后端 SQL 编译 | 单源+filter+维度+基础度量+排序/limit | 与 Spark 参考结果差分一致；检查真正的 SQL AST，而非字符串模板 |
| P4 第二后端 | capabilities、方言 lowering、结果类型归一 | 同一语义 fixture 在两个后端一致；所有差异都有拒绝/重写规则 |
| P5 服务治理 | revision/CAS、schema drift、缓存、取消、权限接口、观测 | 失败不覆盖旧定义；缓存不跨上下文错误复用；取消与资源回收有效 |
| P6 高阶语义 | measure DAG、时间指标、join/grain、预聚合匹配 | 每一项先定义语义与差分 oracle，再放开语法 |

不建议按“先完整复制 Catalyst，再支持全部 SQL”实施；那会把 Spark 内部兼容面搬进新项目。P2/P3 的受限语义子集必须公开，超出范围尽早报错。

| 验证维度 | 必测样例 | 当前证据/缺口 | 独立层 oracle |
|---|---|---|---|
| YAML | asset/SQL/filter/多列/非法版本/空 source/特殊名称 | serde suite 已有；重复键、极长文档边界未验证 | roundtrip + 诊断快照 |
| 名称与上下文 | 创建后换 namespace、同名临时视图、大小写、时区 | MetricViewSuite 175/200/213 有测试 | 显式上下文绑定结果比较 |
| 聚合 | sum/avg/min/max/count distinct、NULL、空表、decimal/溢出 | 基础已有；NULL/空集/精度矩阵不足 | 固定数据集 + Spark 结果 |
| 粒度 | 全局、单维、多维、派生维度、比率 | 基础已有；复杂比率运行需补 | 手工数学期望 + 差分 |
| 名称冲突 | 原字段和派生维度同名、重命名、相同视图复用 | union/metadata 有测试；同名重绑定需补 | 检查 source symbol lineage |
| 非法查询 | 裸 measure、普通表 measure、measure(dim)、measure(m+1)、DISTINCT/FILTER | 多个明确错误测试 | 不应产生可执行 SQL |
| 查询形状 | HAVING、JOIN、窗口、grouping sets、嵌套指标视图 | 不足以全面承诺 | 支持则语义测试，否则稳定拒绝 |
| Catalog | V1、Hive、V2、多层 namespace、类型 roundtrip | 三类执行 suite 覆盖，未运行 | 独立 repository 与 adapter contract |
| 依赖 | JOIN、子查询、自连接去重、metric→metric 边界 | V2 有前几项；展开后直接依赖需补 | 依赖图快照 |
| DDL 失败 | 无效替换保持旧对象、并发更新、存储失败 | V1 预检查有测试；原子故障矩阵无证明 | CAS/故障注入 |
| 方言 | 引号、NULL 排序、时间、除法、distinct、FILTER、参数 | metricview 没有通用方言测试 | 锁版本多后端差分 |
| 执行 | 超时、取消、流式结果、大结果、连接失效 | 属于新增服务验证 | 驱动集成测试 |
| 优化 | 过滤/投影下推、聚合下推、缓存命中 | 无 metric 专用性能基准证明 | 计划比较 + 性能基线 |

这些是未来执行计划，不代表本次已经运行。性能指标应在固定数据、固定后端版本和明确执行位置下测量；不能仅因逻辑计划减少节点就宣称提速。

## 9. 跨模块集成边界与容易遗漏的实现

以下外围结论由独立核查补充，与主链路一起解释当前实现的完整性：

- **Hive 持久化**：HiveExternalCatalog 将 metric view 编码为 Hive `VIRTUAL_VIEW`，用 VIEW_SUB_TYPE marker 区分；读回时还原 METRIC_VIEW。HiveSessionStateBuilder 同样注入 ResolveMetricView。不能因为 Hive 原生类型没有 METRIC_VIEW 就断言 Hive 不支持。[写入](def/spark/sql/hive/src/main/scala/org/apache/spark/sql/hive/HiveExternalCatalog.scala#L498)、[恢复](def/spark/sql/hive/src/main/scala/org/apache/spark/sql/hive/HiveExternalCatalog.scala#L881)、[规则注入](def/spark/sql/hive/src/main/scala/org/apache/spark/sql/hive/HiveSessionStateBuilder.scala#L138)。
- **V2 读回类型**：V1Table 桥接 typed View 时保留 TableSummary.METRIC_VIEW_TABLE_TYPE，形成 CatalogTableType.METRIC_VIEW，走共同解析器；V2 测试 catalog 使用 RelationCatalog 的 loadRelation。[桥接](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/connector/catalog/V1Table.scala#L198)、[查询测试链路说明](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewV2CatalogSuite.scala#L734)。
- **schema mode**：CatalogTable 对 metric view 避开普通 SQL view 的 schema binding 路径，CreateV2MetricViewExec 固定 SchemaUnsupported；这不是“无 schema”，而是“不支持普通视图那组 schema mode”。[CatalogTable](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/catalog/interface.scala#L713)、[V2 hook](def/spark/sql/core/src/main/scala/org/apache/spark/sql/execution/datasources/v2/CreateV2MetricViewExec.scala#L55)。
- **单次解析器限制**：ExplicitlyUnsupportedResolverFeature 列出 MetricViewPlaceholder/ResolvedMetricView，ResolverGuard 把 measure 列为 unsupported。[列表](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/resolver/ExplicitlyUnsupportedResolverFeature.scala#L52)、[guard](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/resolver/ResolverGuard.scala#L1199)。
- **会话分析器注入**：基础 SessionStateBuilder 在扩展规则中添加 ResolveMetricView，表明它并非仅靠 metricview 包自动生效。[注入](def/spark/sql/core/src/main/scala/org/apache/spark/sql/internal/BaseSessionStateBuilder.scala#L243)。
- **Catalog-only 解析**：SuppliedRelationRegistry.markCatalogOnly 给定义来源的 UnresolvedRelation 添加 CATALOG_TARGET_TAG；这是来源不能被外部提供关系覆盖的机制，不是额外存储层。
- **SQL 元信息解析**：ParseSqlResult 将 ResolvedMetricView 当引用边界，不展开底层表；SqlStatementCodes 把 CREATE METRIC VIEW 分类为 code -37。此元信息路径不能代替 MetricViewHelper 的依赖收集器，两者边界规则并不完全一样。
- **optional reference**：OptionalReferencesSuite 同时覆盖 SQL source/filter/dimension/measure 中 `missing?`，错误为 `OPTIONAL_REFERENCE_NOT_SUPPORTED.IN_DDL`。
- **协议展示**：Thrift SparkOperation 将 METRIC_VIEW table type 映射为 VIEW，客户端展示的类型与内部 enum 不一定完全一致。

外围源码定位补充：[SuppliedRelationRegistry.markCatalogOnly](def/spark/sql/catalyst/src/main/scala/org/apache/spark/sql/catalyst/analysis/SuppliedRelationRegistry.scala#L65)、[ParseSqlResult 引用边界](def/spark/sql/core/src/main/scala/org/apache/spark/sql/catalyst/parser/ParseSqlResult.scala#L869)、[SqlStatementCodes 分类](def/spark/sql/core/src/main/scala/org/apache/spark/sql/catalyst/parser/SqlStatementCodes.scala#L124)、[OptionalReferencesSuite](def/spark/sql/core/src/test/scala/org/apache/spark/sql/OptionalReferencesSuite.scala#L94)、[ParseSqlAnalyzeSuite 来源隔离测试](def/spark/sql/core/src/test/scala/org/apache/spark/sql/catalyst/expressions/ParseSqlAnalyzeSuite.scala#L2609)、[Thrift SparkOperation](def/spark/sql/hive-thriftserver/src/main/scala/org/apache/spark/sql/hive/thriftserver/SparkOperation.scala#L129)。

## 10. 测试源码证据的准确解读

### 10.1 MetricViewSuite / SimpleMetricViewSuite

抽象 MetricViewSuite 由 SimpleMetricViewSuite + SharedSparkSession 执行，fixture 有 8 行 region/product/count/price。以原始表 SQL 为对照，验证来源两种形式、定义 filter、查询 WHERE、维度分组、多个聚合、排序/limit、CASE、表达式、COUNT DISTINCT、UNION 复用。额外覆盖来源 namespace、captured SQLConf、临时视图遮蔽、临时函数政策、变量 IDENTIFIER、循环替换、深度和非法 Measure 用法。

重要定位：[fixture](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L38)、[来源](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L154)、[上下文](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L175)、[临时函数差异](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L241)、[替换保护](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L351)、[循环](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L374)、[COUNT DISTINCT](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala#L701)。

### 10.2 HiveMetricViewSuite

文件非常小：`class HiveMetricViewSuite extends MetricViewSuite with TestHiveSingleton`，并标注 SlowHiveTest。它继承同一批行为测试，不是另一套独立指标算法。配合 HiveExternalCatalog marker 读写，证明作者为 Hive 环境建立了测试路径；本次未启动 metastore 或验证跨进程持久性。[suite](def/spark/sql/hive/src/test/scala/org/apache/spark/sql/hive/execution/HiveMetricViewSuite.scala#L24)。

### 10.3 MetricViewV2CatalogSuite

使用自定义内存 MetricViewRecordingCatalog，继承 InMemoryTableCatalog 并实现 RelationCatalog。create/replace 保存 typed View 到 ConcurrentHashMap，方便断言实际传给 Catalog 的字段。测试不是外部生产 Catalog 的验收。

覆盖原 YAML、METRIC_VIEW 类型、typed dependencies、SQLConf/current catalog/namespace、列 metadata 与列名/comment 重命名保留、replace/no-op、跨类型碰撞、非 ViewCatalog 拒绝、多层 namespace、JOIN/subquery/self-join 依赖、查询执行、DESCRIBE/DROP/SHOW、RENAME/SET TBLPROPERTIES。

需以断言为准，而非只看测试标题：测试标题仍描述 EXPECT_VIEW_NOT_TABLE，但实际预检查断言是 `TABLE_OR_VIEW_ALREADY_EXISTS`；DROP TABLE 实际为 `WRONG_COMMAND_FOR_OBJECT_TYPE`。现有注释也有遗留实现描述，例如说构造后覆盖 table type，当前实现实际通过 View.Builder.withTableType。[碰撞断言](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewV2CatalogSuite.scala#L363)、[DROP 断言](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewV2CatalogSuite.scala#L902)、[测试 catalog](def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewV2CatalogSuite.scala#L1095)。

### 10.4 MetricViewFactorySuite

测试 YAML parse/serialize、asset/SQL source、filter、多维多度量、非法版本、malformed YAML、往返一致、ordinal、metadata、空来源和特殊字符。复杂表达式测试仅比较保留下来的字符串，不能单凭它证明该表达式在 Analyzer/执行器/目标 OLAP 可运行。[完整 suite](def/spark/sql/catalyst/src/test/scala/org/apache/spark/sql/metricview/serde/MetricViewFactorySuite.scala#L25)。

## 11. 最终边界与优先决策

**可以直接依赖的实现事实**：YAML v0.1 定义、Spark SQL DDL、来源和表达式解析、schema 分析、V1/V2 存储、MEASURE 的 Catalyst 重写、普通 Spark 物理执行，以及相应测试源码。

**需要新增的独立能力**：纯定义/绑定模块、显式语义上下文、跨引擎类型与函数语义、关系 IR、backend capability 与 SQL emitter、直接 OLAP 执行、版本化定义库、原子更新与结果一致性验证。

**优先做出的产品决策**：是把 Spark 暴露为统一执行服务，还是要求所有查询直接在目标 OLAP 执行；是否接受第一版只覆盖可移植 SQL 子集；是否允许同一模型跨后端连接；哪些聚合精度、时区、NULL、schema 漂移规则属于契约。前两项直接决定能否复用现有 Analyzer，后两项决定独立语义层的复杂度上限。

建议先将当前 Spark 实现作为语义参考，把一个单源、维度过滤、动态粒度聚合的闭环迁移到独立 IR 与一个目标 OLAP，再扩充第二方言。不要把“存在 YAML canonical DTO”“支持 V2 Catalog”“JDBC 会下推 SQL”三件事实合并成“已具备通用多 OLAP 语义层”。
