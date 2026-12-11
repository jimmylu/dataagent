# 独立 Metric View 语义层技术方案

- 状态：Draft v0.1，供产品与技术评审；尚未实现或压测。
- 日期：2026-12-11。
- 依据：[Spark Metric View 源码研究](../../metric_view_research.md)，源码基线 `b512b4eb2279426bdafae932a4aeaeb6c4daada3`。
- 目标：独立管理指标语义，并将同一语义查询编译为不同 OLAP 的 SQL，直接交由对应后端执行。
- 本文中“首版 / V1”指拟建设产品首版，不是 Spark V1 Catalog。

## 1. 决策摘要与设计假设

采用**独立语义编译核心＋版本化定义库＋后端适配器**。核心不依赖 SparkSession、Catalyst、ExprId 或 Spark Catalog。Spark 作为迁移行为参考，不作为生产查询必经执行器。首版交付完整的“定义—校验—发布—编译—执行—解释—回滚”闭环。

| 决策 | 本方案选择 | 原因与代价 |
|---|---|---|
| 产品定位 | 嵌入式编译 SDK＋服务化管理与执行 | SDK 可独立编译；服务承担版本、权限、连接与生命周期 |
| 部署形态 | 模块化单体，API 与执行 worker 可独立部署 | 先明确模块边界，避免一开始拆成大量微服务 |
| 查询入口 | 结构化 Query API 优先；受限 SQL 入口随后加入 | 对能力边界、粒度与过滤阶段给出明确契约 |
| 定义入口 | YAML 文件/文本与 JSON API；提供 Spark 0.1 导入器 | 同一模型经统一定义编译器处理 |
| 执行位置 | 一个查询在一个后端执行 | 语义层不搬运明细做分布式聚合 |
| 后端候选 | ClickHouse、StarRocks；锁定版本后验收 | 用两个真实 OLAP 验证独立性，而非只做方言接口 |
| 语义兼容 | 明确可移植子集；不支持即诊断 | 不以隐式降级掩盖精度、NULL、时区差异 |
| 性能策略 | 先缓存编译产物，首版不缓存业务结果 | 避免先承担数据新鲜度、权限与结果失效复杂度 |

以下为**设计假设，不是已确认业务需求**：主要用户为数据开发、指标负责人和应用开发；试点有两个业务团队；模型来自已经治理的宽表或数据库视图；首版无需跨后端 JOIN；业务规模与资源按第 13 节基准；没有要求兼容现有 BI 的 JDBC/ODBC 协议。若假设变化，先调整相应范围与验收指标，不将其隐藏为实现细节。

## 2. 业务目标与使用场景

### 2.1 要解决的问题

同一指标被重复写入报表与应用 SQL 后，容易出现口径、过滤条件、聚合粒度和除零行为不同；迁移数据库时又需逐条改写函数、类型和参数。现有 Spark 实现已经证明定义与查询可以分离，但它依赖 Spark 分析器和执行计划，并非可直接提取的通用 SQL 服务。

产品让指标负责人定义一次可审查的语义，消费者选择维度、指标与过滤条件。执行 SQL、依赖与版本必须可追溯，后端差异必须由经过验证的适配规则处理。

### 2.2 用户与价值

| 用户 | 核心任务 | 交付价值 |
|---|---|---|
| 指标负责人 | 定义收入、订单量、客单价及统计约束；发布与回滚 | 一致口径、变更可审查、历史可追踪 |
| 数据开发 | 绑定物理来源、校验字段、处理 schema 变化 | 可定位错误，减少重复 SQL 和迁移改写 |
| 应用/分析开发 | 选择维度与度量，查看 SQL/结果，集成 API | 按业务字段查询，不必理解每个后端差异 |
| 平台运维 | 限流、取消、排障、隔离连接与容量 | 执行资源可控，问题可追溯到模型和后端查询 |

典型场景：同一“已支付收入”按日期、地区、渠道组合聚合；模型映射到 ClickHouse 或 StarRocks 时保持业务查询不变；升级指标定义后，新请求使用新 revision，已有查询继续使用固定版本；发布失败时旧定义仍可查询。

### 2.3 业务成功指标（试点目标）

| 指标 | 目标 | 度量方法 |
|---|---|---|
| 纳管口径 | ≥30 个生产候选指标，来自 ≥2 个团队 | 指标负责人签字确认定义与对照结果；不是仅创建记录 |
| 新增查询交付效率 | 20 个预选分析任务的开发中位耗时降低 ≥50% | 与相同任务手写 SQL 的工时基线比较；包含调试时间 |
| 跨后端复用 | 已声明可移植的试点 Query API 请求 100% 无需业务侧修改 | 只允许修改 binding/target，不允许修改指标表达式 |
| 新指标交付 | 使用已支持函数、已有来源的指标，P90 ≤1 个工作日 | 从完整需求和来源就绪到验收发布；不含数据治理等待 |
| 口径一致性 | 金额/计数黄金用例 100% 精确一致 | 以业务定义和人工期望为主，Spark 作为辅助对照 |

这些是试点目标，不是上线前已取得的收益。先采集基线，再验收改善幅度。

## 3. 能力模型与产品边界

### 3.1 能力地图

```text
语义定义                    语义编译                     后端适配与执行
├─来源与物理绑定             ├─名称/类型/函数绑定           ├─能力及版本探测
├─维度/时间维度              ├─度量依赖与粒度校验           ├─语义 lowering
├─基础/派生度量              ├─过滤阶段划分                ├─参数化 SQL 生成
├─固定过滤及语义配置          ├─关系 IR 与安全优化           ├─连接/提交/取消/结果
└─校验/版本/发布/回滚         └─解释/依赖/诊断               └─类型归一与故障处理

横向能力：身份及授权、模型可见性、审计、可观测性、配额、兼容性测试
```

### 3.2 需求、优先级与验收对应

P0 是首版上线门槛；P1 是后续版本；P2 是探索项。每个 P0 都必须在第 14 节找到可执行的测试。

| ID | 能力 | 首版承诺 | 优先级/验收 |
|---|---|---|---|
| DEF-01 | 定义输入 | YAML/JSON、CLI 文件上传、位置化错误、导出 | P0 / A1 |
| DEF-02 | 来源绑定 | 单 logical source 映射各后端 table/view；字段映射显式 | P0 / A2 |
| DEF-03 | 维度 | 字段、算术、CASE、受支持标量函数；日期/UTC时间桶 | P0 / A3 |
| DEF-04 | 基础度量 | SUM、COUNT、MIN、MAX、AVG、精确 COUNT DISTINCT | P0 / A3 |
| DEF-05 | 派生度量 | 对已定义度量进行算术组合、SAFE_DIVIDE；DAG检测 | P0 / A4 |
| DEF-06 | 生命周期 | draft/revision/validate/publish/rollback；乐观并发控制 | P0 / A5 |
| QRY-01 | 结构化查询 | dimensions、measures、where、having、order、limit | P0 / A6 |
| QRY-02 | 解释 | revision、类型、依赖、IR、SQL、参数类型、拒绝原因 | P0 / A7 |
| QRY-03 | SQL 查询入口 | 受限 SELECT＋MEASURE；不允许任意原始表 SQL | P1，单独语法规范后验收 |
| ADP-01 | 双后端 | 两个已锁版本后端均通过完整 P0 能力矩阵 | P0 / A8 |
| RUN-01 | 执行管理 | 异步提交、流式读取、deadline、取消、资源释放 | P0 / A9 |
| GOV-01 | 授权及审计 | workspace/model/source权限；平台身份接入 | P0 / A10 |
| OPS-01 | 运行保障 | 分段时延、错误、队列、连接、revision追踪 | P0 / A11 |
| EXT-01 | 更多语义 | 本地时区/DST、同比环比、累计、半可加指标 | P1 |
| EXT-02 | 关系模型 | 同引擎受控 JOIN、基数/grain、防重复计数 | P1，不能只加JOIN语法 |
| EXT-03 | 加速与生态 | 预聚合匹配、结果缓存、BI协议、可视化建模 | P2 |

### 3.3 首版做什么、不做什么

**做**：指标定义、类型/聚合语义验证、版本发布、模型查询、SQL生成、单后端执行、可解释诊断和必要运维接口。提供 API、CLI、示例与可导出的审查材料；完整 Web 建模器不是首版交付条件。

**不做**：ETL/数据同步、数据库存储引擎、数据质量修复、跨引擎联邦查询、明细数据本地聚合、自动物化调度、完整 Spark SQL 兼容、任意脚本/UDF执行、自然语言问数、全功能 BI、整套 IAM 平台。

首版不接受任意 `source.sql` 执行。Spark 0.1 的 SQLSource 导入时保留原文并提示迁移为后端受治理 view；不能把 Spark SQL 原样发送到另一引擎。来源 view 可在数据库内包含 JOIN，但该 JOIN 的业务粒度正确性属于来源契约，不等于平台已经验证关系基数。

首版不提供自定义行级权限 DSL。存在按用户/租户隔离数据的业务必须由后端强制执行可验证的身份策略，或使用隔离的数据源凭据；仅有模型权限不能满足行级隔离。如果试点必须由语义层承担行级隔离，应提升为 P0 并另行设计，不能直接上线共享账号方案。

## 4. 领域模型与语义契约

| 对象 | 定义/不变量 |
|---|---|
| Workspace | 模型、连接与授权的隔离边界；所有对象访问带 workspace |
| Model | 稳定业务标识；与某个具体数据库表名分离 |
| Revision | 不可变定义快照；引用定义、函数语义版本和绑定版本 |
| Binding | 将逻辑字段映射为单个后端来源的物理字段；有独立版本 |
| Dimension | 行级表达式，不含聚合、不引用度量 |
| BaseMeasure | 对来源行聚合的表达式；每个函数按签名验证 |
| DerivedMeasure | 仅引用度量结果、常量和允许的聚合后标量运算 |
| Grain | 本次查询维度表达式的集合；决定聚合结果的一行含义 |
| CompileContext | 时区、标识符策略、类型规则、函数版本、target能力等显式上下文 |
| QuerySnapshot | revision＋binding＋授权范围＋已绑定请求＋编译器/adapter版本 |

### 4.1 关键语义决策

- **绑定顺序**：基础度量表达式只能绑定来源字段；派生度量引用独立的 measure namespace；源字段与维度同名也不会改写度量含义。内部使用 SourceColumnId、DimensionId、MeasureId，不以显示名替换字符串。
- **动态粒度**：查询选择的维度决定 GROUP BY；不选择维度时全局聚合。只选择维度时做 DISTINCT 等价分组；禁止把 measure 当明细列读取。
- **过滤顺序**：来源固定 filter 与用户 WHERE 在聚合前；HAVING 在计算派生度量后。首版 HAVING 只引用度量结果，维度限制放 WHERE。
- **派生度量**：`客单价 = 收入 / 订单数` 先在目标粒度聚合，再计算比率，禁止平均各明细/分组的比率。DAG 按拓扑顺序展开，禁止环和聚合套聚合。
- **NULL/空集**：SUM/AVG/MIN/MAX 对无有效值结果为 NULL；COUNT为0；COUNT DISTINCT忽略NULL。需要返回0的业务显式COALESCE，不由适配器自行补0。
- **精度**：金额推荐 Decimal，首版精度上限38；乘除和SUM返回类型由签名推导并检查目标可表示性。溢出报错；不能降为Double。浮点聚合仅按声明容差验证。
- **除零**：SAFE_DIVIDE返回NULL；普通除法采用明确类型规则并对0报错。若目标无法可靠实现所选规则，编译拒绝。
- **时间**：首版Timestamp采用UTC instant、精度微秒；Date为无时区日历日期。时间范围为左闭右开，周一为一周开始。不能把无时区本地字符串猜成UTC；不具备来源时区信息的字段绑定失败。
- **标识符与排序**：公共名称使用精确匹配，创建时额外拒绝大小写折叠后重复；物理名保持多段结构。显式指定NULL排序；无ORDER时结果无顺序保证。有LIMIT而无ORDER可执行，但解释输出标记结果选择不稳定。
- **确定性**：首版不支持RAND、NOW、会话临时函数等隐式上下文函数；时间边界由请求显式传入。

## 5. 定义与查询示例

以下为新产品设计格式，不是现有Spark格式。表达式限定为已注册函数子集。

```yaml
version: "1.0"
name: sales
source: sales_orders
context:
  timezone: UTC
filter: "status = 'paid'"
dimensions:
  - name: region
    expr: region
  - name: order_day
    expr: DATE_BUCKET('day', paid_at)
measures:
  - name: revenue
    kind: aggregate
    expr: SUM(amount)
  - name: orders
    kind: aggregate
    expr: COUNT_DISTINCT(order_id)
  - name: average_order_value
    kind: derived
    expr: SAFE_DIVIDE(MEASURE(revenue), MEASURE(orders))
```

Binding 单独保存：`sales_orders` 在 target A 绑定一个 ClickHouse table/view，在 target B 绑定一个 StarRocks table/view，并逐字段记录物理名和逻辑类型。Binding 变更生成新版本并重新验证模型；不允许只改连接配置便静默换表。连接密钥只保留 SecretRef。

```json
{
  "model": "sales",
  "revision": "published",
  "target": "analytics_ch",
  "dimensions": ["region"],
  "measures": ["revenue", "average_order_value"],
  "where": {"field": "order_day", "op": "gte", "value": "2026-12-01"},
  "having": {"field": "revenue", "op": "gt", "value": "1000.00"},
  "order": [{"field": "revenue", "direction": "desc", "nulls": "last"}],
  "limit": 100
}
```

请求JSON中的数值按字段类型解析，Decimal采用十进制字符串。提交时将 `published` 解析为不可变 revision；执行期间不会跟随发布指针变化。

对应关系计划：

```text
Scan(binding)
  -> Filter(模型固定条件 AND 用户维度条件)
  -> Project(来源所需字段、维度表达式)
  -> Aggregate(group=region, sums/count-distinct)
  -> Project(派生度量=SAFE_DIVIDE(收入,订单数))
  -> Filter(HAVING收入>阈值)
  -> Sort/Limit
  -> 目标SQL与参数
```

为验证“先聚合再派生”，黄金数据至少包含：同一订单多行、不同金额、NULL金额、未支付记录、零有效记录及多地区。订单数按照业务去重键计算；不能默认事实表一行就是一笔订单。

## 6. 模块划分与依赖方向

```mermaid
flowchart TD
  CLI[CLI / YAML / JSON] --> API[管理与查询 API]
  API --> DEF[Definition Service]
  DEF --> REPO[(版本与发布库)]
  DEF --> COMP[Semantic Compiler]
  API --> QUERY[Query Service]
  QUERY --> REPO
  QUERY --> COMP
  META[Metadata Resolver] --> COMP
  FUNC[函数与类型语义] --> COMP
  COMP --> IR[Typed Semantic / Relational IR]
  IR --> ADAPTER[Capability Check + Dialect Lowering]
  ADAPTER --> SQL[Prepared SQL + Result Schema]
  SQL --> WORKER[Execution Worker]
  WORKER --> CH[ClickHouse]
  WORKER --> SR[StarRocks]
  AUTH[身份 / 授权 / 配额] --> API
  AUTH --> WORKER
```

| 模块 | 负责 | 对外契约/依赖约束 |
|---|---|---|
| semantic-model | Definition、BoundModel、TypedExpr、RelIR、Diagnostic | 纯Java模型；无数据库、HTTP、Spark依赖 |
| definition-frontend | YAML/JSON解析、版本转换、位置映射 | 输入文本→DefinitionDoc；不访问数据库 |
| expression-frontend | 受限表达式解析、Calcite AST转换 | 不让Calcite类型泄漏到公共SDK |
| semantic-compiler | 绑定、类型、DAG、粒度、IR生成 | 显式MetadataSnapshot/FunctionRegistry输入 |
| semantic-functions | 函数签名、精度、NULL、确定性定义 | 函数ID有版本；后端实现另置 |
| dialect-spi | 能力、lowering、SQL AST/emitter协议 | 不连接数据库、不持有凭据 |
| adapter-clickhouse / starrocks | 方言规则、元数据、执行各子模块 | 编译与执行子接口分离，便于独立测试 |
| definition-service | 校验、发布、revision、回滚、依赖 | Repository接口；原子发布 |
| query-service | 授权、快照、编译、状态、配额 | 不做业务聚合 |
| execution-worker | 调用后端、取消、流式返回、清理 | 必须携带target、deadline、query ID |
| testkit | 黄金数据、差分、adapter契约、故障注入 | 不能仅以生成SQL字符串相等作为正确性依据 |

依赖方向为 API/service→core/SPI←adapter。SDK可在无Spark、无服务进程、无数据库连接的环境中，使用调用方提供的元数据快照完成编译。

## 7. 技术选型与备选方案

### 7.1 核心路线比较

| 路线 | 适合情况 | 局限 | 决策 |
|---|---|---|---|
| Spark服务封装 | 现有Spark运行环境，接受统一由Spark执行 | 无法满足轻量独立核心；原生后端SQL不是主路径 | 用于行为参考，不作目标架构 |
| Java＋Calcite辅助＋自有IR | 长期维护类型/语义、多后端扩展 | 需要建设语义绑定及adapter；Calcite升级要隔离 | 推荐 |
| Python＋SQL转译库 | 快速验证转译、原型和数据工具 | 单纯转译不能替代指标粒度、DAG、类型契约；还需自建核心 | 可做对照原型，不作首版生产主线 |

推荐不是因为解析库能自动完成语义层，而是可以复用SQL解析基础，同时保留指标语义的控制权。Calcite提供SQL解析、关系代数构建和可扩展规划规则；其能力并不保证任意Spark SQL或任意后端语义一致。[Calcite关系代数](https://calcite.apache.org/docs/algebra.html)、[SqlParser](https://calcite.apache.org/javadocAggregate/org/apache/calcite/sql/parser/SqlParser.html)。

### 7.2 具体选择

| 领域 | 选择 | 首版使用边界 |
|---|---|---|
| 语言/运行时 | Java 21基线，Maven多模块 | 无Spark运行时依赖；Java records/sealed接口表达模型 |
| SQL基础 | Apache Calcite，实施前锁版本 | 表达式解析、自定义operator table；语义规则与IR自有 |
| 关系优化 | 自有确定性小规则集 | 列裁剪、同阶段过滤合并、公共聚合复用；不做完整CBO |
| SQL输出 | 目标SQL AST＋adapter emitter；参考Calcite SqlDialect | 不直接依赖默认方言输出保证业务语义 |
| YAML | Jackson YAML＋显式schema校验 | 拒绝未知字段、重复键、过深结构；保存位置映射 |
| 服务 | Spring Boot REST，实施时锁定兼容版本 | 管理API与异步查询协议，OpenAPI契约 |
| 元数据存储 | PostgreSQL | revision不可变；发布指针CAS；事务outbox |
| 本地编译缓存 | Caffeine | 有界缓存；全版本key；无结果缓存 |
| 任务与状态 | PostgreSQL任务表＋租约，worker拉取 | 首版不引入Kafka；租约不等于后端查询恰好执行一次 |
| ClickHouse执行 | HTTP接口＋类型化查询参数 | 独立query ID，流式响应与终止标记；参数协议封装在adapter |
| StarRocks执行 | MySQL兼容驱动＋服务端prepared statement验证 | 明确驱动配置、参数类型、取消行为，不能只测客户端插值 |
| 测试/观测 | JUnit、容器化后端、JMH、OpenTelemetry/Prometheus | 编译微基准与服务压测分开；端到端测试锁后端版本 |

Calcite的SqlDialect可作为输出基础，不作为完整兼容性证明。[SqlDialect API](https://calcite.apache.org/javadocAggregate/org/apache/calcite/sql/SqlDialect.html)。ClickHouse提供HTTP查询和参数机制；StarRocks文档描述prepared statements及`?`参数。协议与驱动组合仍须实际验收。[ClickHouse HTTP](https://clickhouse.com/docs/concepts/features/connect-to-clickhouse/protocols/http)、[ClickHouse参数语法](https://clickhouse.com/docs/reference/syntax)、[StarRocks prepared statements](https://docs.starrocks.io/docs/sql-reference/sql-statements/prepared_statement/)。

具体库、驱动及数据库patch版本在阶段M0登记到compatibility manifest，并经过依赖、许可证与集成检查；本方案不以“采用最新版”代替可重复构建。复制Apache Spark代码需保留对应许可证和NOTICE要求，不能只移走包名。

## 8. 关键实现方案

### 8.1 定义编译与Spark格式迁移

定义编译分六步：语法/schema→来源schema绑定→表达式绑定→类型与聚合检查→派生DAG→生成BoundModel及兼容报告。定义解析成功不等于可以发布；所有目标binding必须具备有效的语义编译结果。

Spark v0.1 importer复用格式映射思想，不能直接复制其Catalyst依赖。资产来源映射为logical source；Spark函数逐项匹配语义注册表；SQLSource、临时函数、复杂类型等不支持项形成带位置的诊断。导入结果为draft，不直接发布。对未知字段或不支持函数禁止静默丢弃。

### 8.2 自有IR与函数注册表

```text
DefinitionDoc：原文、字段位置、未绑定表达式、版本
BoundModel：稳定字段ID、类型、度量DAG、来源绑定、语义配置
SemanticQuery：维度/度量选择、where/having、排序与limit
RelIR：Scan → Filter → Project → Aggregate → Project → Filter → Sort → Limit
BackendIR：已完成能力判定和等价改写的目标计划
PreparedSql：SQL文本＋类型化参数＋结果schema＋诊断＋版本指纹
```

每个函数定义参数类型、返回类型推导、NULL/空集规则、确定性、聚合属性、可分解性及实现版本。AVG只能按SUM/COUNT重构；COUNT DISTINCT不可将分片计数直接相加。首版不做跨节点部分聚合，但必须保留这些元数据，防止后续优化引入错误。

Calcite AST在frontend边界转换为自有AST。查询只接受已绑定符号，不把任意表达式字符串透传给emitter。SQL AST负责括号、别名作用域、引号、参数槽位；后端改写须返回所依据的语义规则ID。

### 8.3 方言兼容与类型归一

Capability结果为 `NATIVE / REWRITE / UNSUPPORTED`，维度包括后端及版本、函数、输入类型、上下文和关系形状。某个函数“存在同名实现”不构成NATIVE证明。

| 差异 | 处理 |
|---|---|
| 空集SUM/AVG、NULL聚合 | 按逻辑规则选函数或生成条件表达式；黄金数据检查 |
| 整数除法、Decimal精度 | 显式cast并推导结果；目标表示不了则拒绝 |
| 精确distinct与近似distinct | 使用明确精确实现；首版不自动近似 |
| 参数与标识符 | 值绑定参数；字段只能来自已授权binding并逐段quote |
| GROUP BY/WHERE别名可见性 | 使用分层子查询隔离作用域，证明安全后再内联 |
| 时间桶、周起点、时区 | 固定UTC与周一规则，记录目标设置；不跟随连接默认值 |
| 字符串排序/比较 | 首版可移植合同限制已验证字符与二进制比较子集；不承诺全Unicode排序一致 |
| SUM溢出、特殊浮点值 | 明确报错或unsupported；不能截断/回绕/无提示转型 |

结果规范化只能进行预先验证的无损编码转换，不得用归一化掩盖错误的NULL或数值。输出Decimal和超出JSON安全整数范围的整数为字符串，并附schema；Timestamp为UTC ISO8601。非有限浮点值首版拒绝输出并给出诊断。

首版Decimal规则必须成为函数注册表中的可测试数据，而不只写成“遵循数据库行为”：

| 运算 | 逻辑返回规则 |
|---|---|
| SUM(Decimal(p,s)) | Decimal(38,s)，溢出失败 |
| Decimal加减 | scale=max(s1,s2)；precision=max(p1-s1,p2-s2)+scale+1 |
| Decimal乘法 | scale=s1+s2；precision=p1+p2+1；precision>38则要求显式业务类型约束，禁止自动降精度 |
| Decimal AVG/除法 | 显式resultScale，缺省6；输出Decimal(38,resultScale)，舍入HALF_UP；发布时核查业务是否接受 |
| SAFE_DIVIDE | 与除法同类型规则，分母0或NULL返回NULL |

任何规则超出后端已验证实现能力都返回UNSUPPORTED_CAPABILITY。适配器不能靠先降成浮点再round实现精确Decimal规则。若M0证明候选后端无法满足精确AVG/除法契约，需要调整适配方案或经业务评审修改统一契约，不能私自让两个后端使用不同规则。

### 8.4 版本与发布一致性

核心表：`models`、`model_revisions`、`source_bindings`、`validation_runs`、`publication_events`、`query_jobs`、`audit_events`。所有主键/唯一键及查询条件带workspace边界。

- revision不可变；编辑产生新revision。发布以`expectedPublishedRevision`进行CAS，在同一事务写发布指针和outbox。
- validation记录definition hash、binding revision、schema fingerprint、compiler/function/adapter版本和目标版本。发布发现指纹已变化必须重验。
- 回滚只是发布指针指向旧revision；旧revision的binding仍需有效。后端删除字段不会因回滚定义自动恢复。
- 查询提交固定QuerySnapshot。发布与执行并发时不混用新定义、旧binding。
- 编译缓存按完整版本身份寻址；新发布无需等待全局缓存删除才正确。未显式给revision的请求必须读取权威发布指针，首版不缓存该指针。
- schema drift：编译缓存命中仍需遵守元数据新鲜度策略；验证快照默认最多60秒，执行失败触发刷新和诊断。首版不能在任意并发DDL下保证先验发现所有变化；关键来源需有治理契约及字段变更通知。

### 8.5 执行、取消与不确定状态

执行Adapter分别实现metadata、submit、status、cancel、stream及cleanup。不要把JDBC `executeQuery`封装成一个无法取消的黑盒。

```text
ACCEPTED -> QUEUED -> RUNNING -> SUCCEEDED
                      |          
                      +-> FAILED / TIMED_OUT
                      +-> CANCEL_REQUESTED -> CANCELLED
                      +-> UNKNOWN -> 对账后终态
```

`UNKNOWN`表示连接/worker故障后无法确认后端是否仍在执行。任务租约到期先依据backend query ID对账；无法证明未提交或已终止时，不自动再次提交。即使SELECT是只读，重复执行也会产生额外资源消耗和不同时间快照。

使用控制通道取消，不依赖正在读取结果的连接。StarRocks有KILL QUERY命令；实际权限、目标标识及驱动取消语义均纳入集成测试。[StarRocks KILL](https://docs.starrocks.io/docs/sql-reference/sql-statements/cluster-management/nodes_processes/KILL/)。

超时设置包括排队预算、编译预算、后端执行预算、结果传输预算，共享总deadline。取消请求被接受不等于后端已停止；只有确认终止才置CANCELLED。取消失败继续清理与告警，不伪报成功。

结果采用header/schema、row batches、terminal summary/error的流式协议。已经传输部分行后出错时必须发送terminal error，客户端不得将部分结果当成功；若连接已断无法发送terminal error，客户端按不完整结果处理并查询任务状态。HTTP 200本身不是查询成功。首版不提供完整结果落盘和跨断线续传；数据流断连触发取消，查询状态与诊断仍可查询。

异步任务与实时结果流采用明确的握手：调用方取得queryId后建立stream；worker分配前可排队，但只在stream已连接后向后端提交。API通过任务记录中的owner/lease将流转发到对应worker，内部通道使用背压；等待订阅默认最多30秒，超过总deadline则终止，避免无人消费的任务无限占用资源。连接丢失或owner变更不自动重放已发送行。租约带fencing token，状态更新校验owner；后端无法接受fencing时仍需query ID对账，不把租约当作数据库执行锁。

ClickHouse官方文档明确指出HTTP断连不会自动停止查询，且HTTP 200后仍可能出现执行错误，因此该adapter必须实现显式取消和完整响应校验。[HTTP接口与响应限制](https://clickhouse.com/docs/concepts/features/connect-to-clickhouse/protocols/http)。

## 9. 关键流程

### 9.1 定义发布

```mermaid
sequenceDiagram
  participant U as 指标开发
  participant D as Definition Service
  participant M as Metadata Resolver
  participant C as Compiler
  participant R as Repository
  U->>D: 提交YAML/JSON draft
  D->>M: 获取各target来源schema和能力快照
  M-->>D: binding/schema/version
  D->>C: 验证定义、类型、DAG和target兼容性
  C-->>D: BoundModel / diagnostics
  D->>R: 保存不可变revision及validation
  U->>D: publish(expectedRevision)
  D->>D: 校验权限及validation指纹
  D->>R: 事务CAS发布指针＋事件
  R-->>U: published revision
```

校验失败返回结构化错误，旧发布版本保持可用；并发发布者只有一个CAS成功，另一方收到409并重新审查差异。

### 9.2 查询编译与执行

```mermaid
sequenceDiagram
  participant U as 调用方
  participant Q as Query Service
  participant R as Repository
  participant C as Compiler
  participant W as Worker
  participant B as OLAP
  U->>Q: query(model, revision, target, fields, filters)
  Q->>Q: 身份、授权、配额及请求校验
  Q->>R: 解析published并固定QuerySnapshot
  Q->>C: 绑定、类型、粒度、DAG与方言编译
  C-->>Q: PreparedSql / diagnostics
  Q->>R: 保存任务与快照
  Q-->>U: queryId
  W->>R: 获取任务租约并重新校验执行授权
  W->>B: 按deadline提交参数化SQL
  B-->>W: schema与结果流
  W-->>U: batch + terminal summary/error
  W->>R: 终态、后端queryId及耗时
```

排队期间授权被撤销的任务不能执行；运行中授权撤销按平台策略发取消，不能声称已传输数据可收回。compile-only接口同样检查模型、来源及SQL可见权限。

### 9.3 元数据变化

来源事件或定时刷新发现fingerprint变化→计算对绑定字段的影响→不相关新增字段可更新验证记录；字段删除、类型收窄、时间语义改变使对应target不可执行→返回SCHEMA_DRIFT→修改binding/definition并重新发布。不要自动用同名新字段替换旧字段身份。

## 10. API、错误与扩展契约

| API | 行为 |
|---|---|
| `POST /v1/workspaces/{w}/models/{m}/revisions` | 创建draft revision；支持YAML文本或JSON |
| `POST .../revisions/{r}/validate` | 校验指定targets，返回诊断与兼容矩阵 |
| `POST .../models/{m}/publish` | expected revision CAS，支持发布旧revision实现回滚 |
| `GET .../models/{m}/revisions/{r}` | 原定义、schema、依赖、validation、版本 |
| `POST .../compile` | 返回SQL、参数类型、结果schema、解释；不执行 |
| `POST .../queries` | 202＋queryId；支持workspace内幂等key |
| `GET .../queries/{id}` | 状态、版本快照、分段耗时、错误 |
| `GET .../queries/{id}/stream` | 单消费者结果流，明确不可断点续传 |
| `POST .../queries/{id}/cancel` | 幂等取消请求；状态明确是否已确认 |

同一幂等key携带不同payload返回409；相同payload返回原queryId；首版有效期24小时。不允许该key绕过权限复核。

Diagnostic包含`code/phase/message/path/span/modelRevision/target/ruleId/retryable`。规范错误至少有：INVALID_DEFINITION、UNKNOWN_FIELD、TYPE_MISMATCH、AGGREGATION_VIOLATION、CYCLIC_MEASURE、UNSUPPORTED_CAPABILITY、SCHEMA_DRIFT、REVISION_CONFLICT、ACCESS_DENIED、QUOTA_EXCEEDED、BACKEND_FAILURE、DEADLINE_EXCEEDED、EXECUTION_UNKNOWN。不要把所有错误归为SQL语法错误。

SPI最小接口：

```text
DefinitionRepository.loadSnapshot / publishCAS
MetadataProvider.describe(binding, context)
SemanticCompiler.compile(definition, metadata, query, context)
DialectAdapter.capabilities / lower / emit
ExecutionAdapter.submit / status / cancel / stream / cleanup
```

解释输出按权限分层：普通消费者看到业务字段、版本、错误；开发者可看SQL与绑定；运维可看后端query ID。日志不写凭据和完整敏感参数。

## 11. 运行与隔离策略

- 接入现有身份系统；查询身份、workspace和授权范围由可信认证上下文产生，不能仅信请求JSON。
- 来源白名单、只读数据库账号、参数化值、禁止查询DSL携带原始SQL。compile-only返回的SQL可由用户外部执行，该执行路径不在服务配额和审计控制范围内。
- 队列和连接池按target/workspace设界；默认每workspace并发20、排队100、单target并发上限50，最终按后端容量校准。
- 默认超时30秒，可配置最高5分钟；默认结果上限10万行或64MiB，先到者停止并返回RESULT_LIMIT_EXCEEDED，不静默截断。明确指定LIMIT产生的正常结果除外。
- 编译输入上限：单定义1MiB、表达式深度64、每模型200维度/200度量、派生依赖深度16、单查询20维度/50度量。越界返回稳定错误。
- 每查询追踪parse/bind/plan/emit/queue/backend/stream耗时、编译cache hit、SQL hash、revision与query ID；指标标签不包含无限增长queryId，queryId进入trace/log。
- 初始使用2个API实例和2个worker；执行任务持久化与租约分配。worker重启进入查询对账，不将丢失的流式响应当成功。

## 12. 从Spark研究到实现的迁移策略

| 研究资产 | 处理方式 |
|---|---|
| YAML v0.1与canonical字段 | 兼容导入与往返测试；独立新格式不冒充原格式 |
| MetricViewPlanner的解析分层 | 保留“定义→表达式→关系计划”的流程；重写实现 |
| ResolveMetricView的度量展开 | 保留按引用身份展开与查询粒度；改用独立符号ID |
| 创建时Aggregate推schema | 替换为显式类型/函数推导与目标schema验证 |
| Catalog上下文、定义原文、schema | 迁移为Revision、Binding、CompileContext |
| Measure非法用法与临时对象测试 | 作为拒绝行为回归样例，标明新产品差异 |
| V1/V2/Hive命令 | 不进入独立核心；只有后续Spark adapter需要 |
| JDBC方言和下推实现 | 参考局部规则，不能当完整跨OLAP编译器 |

Spark行为不是唯一真理：对已识别的历史限制、上下文偶然行为，不追求逐项复刻。兼容报告必须列“兼容 / 明确变更 / 不支持”，特别是临时函数、SQLSource、大小写、Decimal和源/维度同名。业务期望高于未经验证的执行器偶然输出。

## 13. 关键量化目标与测量口径

所有数值是**待基准验证的设计目标**。未压测前不能对外承诺SLA，也不将后端扫描耗时算成语义编译器性能。

### 13.1 基准与负载

- 资源：单API/编译实例4 vCPU、8GiB内存；单worker同配置；PostgreSQL独立4 vCPU/8GiB；同网络区域。固定JVM、库、驱动及后端版本。
- 模型库：1,000个published模型、合计10,000个revision；典型模型20维度/30度量，复杂模型100/100、DAG深度8。
- 典型查询：5维度、10度量、5谓词；复杂查询：20维度、50度量、20谓词。负载比例80%/20%。
- 编译测试使用固定本地schema快照，单独测试metadata冷读取；warm为元数据及绑定缓存命中，cold为单模型缓存未命中但JVM已预热，不把JVM启动混入cold。
- 每轮预热5分钟、测量30分钟，重复3轮；记录p50/p95/p99、错误率、CPU、RSS、GC，不能只报最优一轮。

### 13.2 工程指标

| 指标 | 目标 | 口径/限制 |
|---|---|---|
| warm编译时延 | p95≤50ms，p99≤150ms | 从绑定请求到PreparedSql，不含网络、授权查询、排队与后端 |
| cold模型编译 | p95≤300ms | 固定本地metadata，含模型绑定，不含远程schema获取 |
| compile API吞吐 | 单实例100 req/s，错误率<0.1% | 按上述混合负载；同时满足对应时延，超限4xx单独统计 |
| 发布校验 | 典型模型双target p95≤2s | 两后端metadata调用分别≤200ms且健康；不执行扫描 |
| 服务附加耗时 | 小结果请求p95≤100ms | 计算服务各阶段实际耗时之和，不能相减两个p95 |
| 后端SQL执行退化 | 黄金性能集至少90%查询≤人工基线1.2倍；无查询>2倍 | 相同数据、资源、缓存状态；≥30条查询各运行5次取中位数；大于2倍阻断或缩小支持面 |
| 查询并发 | 2 workers合计100个RUNNING查询 | 后端具备容量时；不承诺对应后端总延迟 |
| 取消 | 请求接受p95≤200ms；健康后端确认停止p95≤5s | 对两个target分别测量；失联时转不确定状态，不计为成功取消 |
| 结果处理 | 每stream缓存≤8MiB；1万行/约1MiB附加处理p95≤100ms | 不含后端、网络与慢消费者；有背压和全局内存限制 |
| 服务可用性 | GA候选月度99.9% | 合法且依赖健康的管理/编译请求成功比例；另报包含依赖失败的总体成功率 |
| 恢复 | 元数据RPO≤5分钟、RTO≤30分钟 | 依赖备份/WAL策略与实测演练；流式结果不保证恢复 |
| 发布一致性 | 成功响应后新提交查询100%取得新指针 | 同一主库权威读取；固定旧revision请求不受影响 |

“后端执行1.2倍”是优化质量门槛，不是任意用户SQL的保证。SQL可以编译但无法满足基准的能力，应优化后再宣称支持，或在能力合同中明确限制。

## 14. 验收标准与测试体系

### 14.1 功能门槛

| 编号 | 可执行验收 |
|---|---|
| A1 | ≥100个定义用例：正常、非法版本/字段、重复键、深度超限；错误含字段位置；Spark导入不静默丢字段 |
| A2 | 两个target的字段映射、大小写、多段名称、时间类型逐项校验；改binding必须生成新版本 |
| A3 | ≥300个语义case在两个后端各执行，覆盖NULL、空表、Decimal、精确去重、时间边界；所有P0 case通过 |
| A4 | 比率在单维、多维、全局粒度正确；三层DAG、环、非法非聚合引用、零分母都有明确结果/错误 |
| A5 | 100组并发发布冲突只有一个CAS成功；发布/回滚并发查询不出现混合快照；故障注入不破坏旧定义 |
| A6 | WHERE与HAVING严格分阶段；维度-only、全局聚合、排序NULL、LIMIT、非公开字段访问均有测试 |
| A7 | 任一成功查询可从revision+binding+compiler版本重现相同语义计划；explain标明不支持原因而非只返回堆栈 |
| A8 | 双后端能力矩阵无未验证P0单元；每个REWRITE规则有正例/反例与结果差分 |
| A9 | 排队取消、执行取消、超时、断连、worker重启各≥20次注入；无伪成功和无限连接泄漏 |
| A10 | workspace/model/source越权全部拒绝；撤权后排队任务不执行；注入字符串不改变SQL结构 |
| A11 | 第13节负载测试通过；查询能关联服务trace与后端query ID；24小时稳态无持续内存/连接增长 |

### 14.2 结果一致性判定

整数、Decimal、字符串、NULL和UTC时间结果精确比较；浮点使用`abs(actual-expected) ≤ 1e-9 + 1e-6 × abs(expected)`作为初始容差，业务可收紧。结果无ORDER时按多重集合比较，保留重复行；有ORDER时验证完整顺序，排序键相等且未提供tie-breaker的部分不要求固定顺序。

黄金数据以人工可计算的小集合为主，再叠加随机生成/性质测试至少10,000组seed。重要性质包括：模型过滤与等价显式过滤一致；增加维度后不能直接汇总非可加指标；派生比率等于目标粒度分子分母计算；引用改名不改变绑定身份。SQL文本快照只辅助定位，不替代执行对照。

### 14.3 上线门槛

全部P0验收通过；两个目标版本与驱动组合登记；试点业务指标签字；性能与恢复演练有报告；未解决的错误结果、越权、发布丢失、伪成功问题为零。代码覆盖率可用于发现盲区，但不以覆盖率高替代语义case通过。

## 15. 实施计划与阶段退出条件

按3名后端/编译工程师、1名测试工程师，另有指标负责人和运维兼职支持，暂估12—16周；这是规划假设，不是已承诺排期。M0结束后依据技术验证调整。

| 阶段 | 参考周期 | 交付与退出条件 |
|---|---|---|
| M0 语义冻结与选型验证 | 1—2周 | 锁定目标版本；50个关键case；验证Calcite表达式桥接、Decimal/NULL、两后端参数和取消。任一失败则调整支持面/适配策略 |
| M1 定义与核心 | 2—3周 | Definition/BoundModel/IR、基础函数、DAG、导入器；无Spark依赖；A1/A4核心通过 |
| M2 双后端编译 | 3—4周 | 两adapter、SQL AST、差分testkit；A2/A3/A6/A8通过 |
| M3 管理与执行 | 3—4周 | 发布CAS、任务/流式/取消、权限/观测；A5/A7/A9/A10通过 |
| M4 试点与加固 | 2—3周 | 业务30指标、性能/故障/恢复报告；A11与上线门槛通过 |

每阶段产物包括代码、API/格式规范、兼容矩阵、测试报告和已知限制。SQL查询入口、可视化建模和跨源关系能力不得挤占P0正确性验证预算。

## 16. 风险、开放决策与变更触发点

| 风险/尚待确认 | 当前处理 | 何时必须决策 |
|---|---|---|
| 真实后端不是ClickHouse/StarRocks | adapter边界通用，当前作为验证候选 | M0锁版本前确认，改变测试矩阵不必改变核心 |
| 任意SQLSource是刚需 | 首版迁移为后端view | M0范围冻结；若不接受，增加关系SQL前端和来源校验项目 |
| 多事实JOIN/跨引擎是首要场景 | 本方案不覆盖其正确性/数据移动 | 排期前确认；需要独立grain/联邦执行方案 |
| 行级隔离需要平台实现 | 当前依赖可验证的后端隔离 | 试点数据接入前；不能用模型ACL代替 |
| Unicode/时区/金融精度超出子集 | 绑定/能力检查拒绝 | M0黄金用例冻结时决定扩大还是限制 |
| Calcite与后端升级改变语义 | 版本manifest＋adapter契约＋差分回归 | 每次依赖升级前 |
| 后端DDL与查询竞态 | schema快照、变更事件、错误诊断 | 需强一致DDL合同的业务接入前 |
| 服务指标超预算 | 先定位parse/bind/emit、数据库指针读、流式处理 | M0微基准与M4压测；不得靠剔除慢case达标 |

## 17. 评审结论应回答的问题

本轮评审应确认：业务是否接受单后端与受限语义子集；首批后端及版本；试点指标及金额/时间契约；是否必须内建行级权限；业务规模是否匹配基准；是否将SQL入口或Web建模提升为首版要求。

在这些决定前，核心模型、编译分层、双adapter合同与测试基线均可继续细化。批准本技术方案意味着批准边界与实施方向，不意味着上述目标已经达成，也不意味着自动批准生产部署或数据访问。
