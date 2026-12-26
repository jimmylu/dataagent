# Rust 代码阅读指引 · 从指标定义到版本化 Doris 服务

本文以 [046 远程 API](../../specs/046-remote-api-tls/spec.md) 的 `ca11b6f` 为基线，包含 [047 容器交付](../../specs/047-oci-compose/spec.md)，并按 052—063 的代码补入后加入的两个 crate。第一次读代码可以先跑第 1 节，再按下表选择路径。维护指标语义读第 3—5 节，排查线上请求读第 6 节，提交改动前看第 7—8 节。命令从仓库根目录运行。

这个 Rust 后端把 Spark metric view 0.1 结构的 YAML 定义、请求内的表结构清单（catalog）和 PostgreSQL 风格的消费查询，编译成 DataFusion 类型化逻辑计划。这里的“消费查询”指业务调用者对已定义指标发出的 `SELECT`。定义中的来源 SQL 负责从物理表组织明细，两者使用不同的名称作用域和语法子集。

**编译成功、生成 SQL、获准执行是三个独立的判断。** `metric compile` 和 `POST /v1/compile` 只规划，返回输出列合同和调试计划。目录保存调用同一编译器，持久化到 PostgreSQL。发布预检会访问 Doris 元数据。独立查询与受管版本查询都由 `BoundReader` 检查内置许可和部署事实。当前只交付 Doris，M5 按用户需求重评。

| 阅读目标 | 从这里开始 | 对照样例或测试 |
|---|---|---|
| 一条 `MEASURE` 怎样变成聚合 | [编译入口](../../crates/metric-compiler/src/lib.rs) → [规划器](../../crates/metric-compiler/src/planner.rs) | [简单求和](../../crates/metric-cli/tests/fixtures/request.json) |
| 为什么可以前向引用，为什么没有重复求和 | [派生度量解析](../../crates/metric-compiler/src/definition/derived.rs) → `Aggregates::project` | [派生毛利率](../../crates/metric-cli/tests/fixtures/derived_measures.json) |
| 为什么滚动和期末的过滤位置不同 | [模式绑定](../../crates/metric-compiler/src/query/analysis.rs) → [分析规划模块](../../crates/metric-compiler/src/planner) | [分析组合测试](../../crates/metric-compiler/tests/analysis.rs) |
| 为什么能生成 SQL 却不能查 | [能力评估](../../crates/metric-compiler/src/backend/mod.rs) → [执行策略](../../crates/metric-doris/src/policy.rs) | [许可与拒绝测试](../../crates/metric-doris/src/tests.rs) |
| 请求超时后为什么仍占名额 | [HTTP 查询](../../crates/metric-api/src/query.rs) → [任务登记](../../crates/metric-api/src/query/registry.rs) → [会话控制](../../crates/metric-doris/src/control.rs) | [HTTP 生命周期](../../crates/metric-cli/tests/query/http.rs) |
| 发布后到底查询哪一版 | [发布事务](../../crates/metric-catalog/src/store/managed/publish.rs) → [准入快照](../../crates/metric-catalog/src/store/managed/query.rs) → [受管执行](../../crates/metric-api/src/catalog/managed.rs) | [库存发布和回滚](../../crates/metric-cli/tests/catalog/managed.rs) |
| 已撤销发布为何仍不能退役 | [目录语句](../../crates/metric-catalog/src/ddl.rs) → [退役检查](../../crates/metric-catalog/src/store/lifecycle.rs) | [退役、留档和升级](../../crates/metric-cli/tests/catalog/governance/lifecycle.rs) |

## 1. 先跑通一个指标

使用 [仓库固定的工具链](../../rust-toolchain.toml)。下面三个编译样例都无需 Doris、令牌或实际表数据。

```bash
cargo build --workspace --locked --all-features
target/debug/metric-server
```

在另一终端从仓库根目录运行客户端，后续编译命令沿用这个地址。

```bash
export METRIC_CATALOG_ADDR=127.0.0.1:8080
target/debug/metric compile --request crates/metric-cli/tests/fixtures/request.json
```

打开请求文件。`catalog` 声明 `sales.amount` 是可空的 `int64`，YAML 将 `SUM(amount)` 命名为 `revenue`。消费查询通过模型公开的度量取值。

```sql
SELECT MEASURE(revenue) AS total FROM sales_metrics
```

先看 `output_schema`。它只有一列 `total`，类型 `int64`，`nullable` 为 `true`。再从下往上读 `logical_plan.text`。下面是这个版本实际输出的三个节点。

```text
Projection: CAST(METRIC_AGG_0 AS Int64) AS total
  Aggregate: groupBy=[[]], aggr=[[sum(CAST(?table?.amount AS Decimal256(76, 0))) AS METRIC_AGG_0]]
    TableScan: ?table?
```

1. **没读数据，为什么有 `TableScan`？** 节点描述将来要读什么。[`SchemaOnlySource`](../../crates/metric-compiler/src/source.rs) 实现 `TableProvider`，只提供 schema。真正调用 `scan()` 会增加计数并报错。`?table?` 来自直接表的 `read_table`。在[零扫描测试](../../crates/metric-compiler/tests/semantic_compile.rs)搜索 `production_compile_describes_plan_without_scanning`。
2. **中间为什么有 `Decimal256`？** [`checked_sum`](../../crates/metric-compiler/src/lib.rs) 先扩宽再累加，最后转回目标类型，在转换时检查范围，避免整数累加静默回绕。空集或全 NULL 时 `SUM` 仍可返回 NULL。
3. **谁保证 `total` 的声明可信？** `planner::output_columns` 将实际计划的列数、顺序、名字、类型和可空性与绑定预期逐项核对。调用者读取 `output_schema`，排错时再看计划文本。文本会随 DataFusion 或规划规则变化。

## 2. 十一个 crate 如何分工

实线指向普通 Rust 依赖。虚线表示两个进程间的 HTTP 调用。CLI 和 SDK 一起编入 `metric`，服务端另行构建。

```mermaid
flowchart LR
    CLI["metric-cli<br/>人和 Agent 使用的 metric"] --> CLIENT["metric-client<br/>Rust SDK"]
    CLIENT -. HTTP/HTTPS .-> SERVER["metric-server<br/>进程与配置"]
    CLIENT --> TLS["metric-tls<br/>身份与对端信任库"]
    SERVER --> TLS
    SERVER --> API["metric-api<br/>HTTP 与任务管理"]
    SERVER --> CATALOG["metric-catalog<br/>目录、发布与持久任务"]
    SERVER --> DORIS["metric-doris<br/>许可、连接与结果"]
    SERVER --> HOST["metric-db-host<br/>主机名与出站地址策略"]
    SERVER --> PROVIDERS["metric-providers<br/>外部目录适配器"]
    DORIS --> HOST
    CATALOG --> HOST
    API --> CATALOG
    API --> INTEROP["metric-interop<br/>语义互操作评估"]
    PROVIDERS --> CATALOG
    PROVIDERS --> HOST
    PROVIDERS --> TLS
    CATALOG --> COMPILER["metric-compiler<br/>语义、规划与 SQL 生成"]
    INTEROP --> COMPILER
    API --> DORIS
    API --> COMPILER
    DORIS --> COMPILER
```

| 模块 | 负责的决定 | 读代码时要留意的边界 |
|---|---|---|
| [`metric-server`](../../crates/metric-server/src/main.rs) | 配置、监听地址、路由装配与信号 | 保留绑定序列化顺序，变更会影响历史发布的指纹核验 |
| [`metric-tls`](../../crates/metric-tls/src/lib.rs) | PEM 解析、对端 CA、TLS 版本和加密提供者 | 共享传输配置，不接触业务令牌、数据库和语义模型 |
| [`metric-db-host`](../../crates/metric-db-host/src/lib.rs) | 主机名规范化、IPv4 策略与启动解析 | `Host` 表示配置身份，`Address` 只包含已核准的 IP。客户端与编译器均无需依赖它 |
| [`metric-client`](../../crates/metric-client/src/lib.rs) | HTTP、鉴权、请求和响应上限、错误分类 | SDK 不解析命令行，编译不携带查询或目录令牌 |
| [`metric-cli`](../../crates/metric-cli/src/main.rs) | 命令、输入、JSON 输出与退出码 | 只调用 SDK，无服务端实现和数据库驱动 |
| [`metric-api`](../../crates/metric-api/src/lib.rs) | 媒体类型、正文限制、鉴权、状态码、并发和取消 | 编译与查询有独立的工作名额。`/readyz` 只声明 `compile` |
| [`metric-compiler`](../../crates/metric-compiler/src/lib.rs) | 定义与查询绑定、类型化计划、能力评估、参数化 SQL | Doris 方言规则在这里，MySQL 客户端仅为该 crate 的测试依赖 |
| [`metric-doris`](../../crates/metric-doris/src/lib.rs) | 执行许可、连接、会话核验、预算和结果编码 | 复用编译器的计划与 SQL，持有数据库连接和执行状态 |
| [`metric-catalog`](../../crates/metric-catalog/src/lib.rs) | 工作区身份、不可变快照、血缘、变更判定、发布和任务事务 | 只依赖编译器与 PostgreSQL 等基础库。通过回调接收预检能力，执行时返回 `Ticket` |
| [`metric-providers`](../../crates/metric-providers/src/lib.rs) | Gravitino 与 Unity Catalog 的只读适配器 | 只发 `GET`；凭据、TLS 信任根和允许的主机来自部署配置，不写回外部系统 |
| [`metric-interop`](../../crates/metric-interop/src/lib.rs) | 外部语义文档的解析、规则判定和草稿 | 无状态，不访问目录或后端；差分参考结果由测试读取 |

SQL 生成放在编译器中，可以直接使用计划的类型、聚合与血缘信息，离线测试也能检查改写。代价是编译器了解 Doris 方言与 DataFusion 节点形状。升级 DataFusion 时，绑定、计划遍历、SQL 生成和许可比较都要回归。当前没有通用多引擎执行器或自动本地补偿。

[`crates/test-support`](../../crates/test-support) 是跨 crate 共用的测试代码与数据。`def/` 是参考源码，`validation/` 保存历史探针。产品范围见 [PROJECT.md](../PROJECT.md)，设计演进见 [M6 架构复盘](../plans/2026-12-15-m6-architecture-review/README.md)与[路线图](../plans/2026-12-13-semantic-compile-roadmap.md)。

## 3. 沿一次编译读源码

**绑定**把 SQL 和 YAML 中的名字解析到可见字段，检查类型、粒度和作用域，并生成规划需要的表达式。定义绑定回答“模型公开了什么”，消费查询绑定回答“本次如何使用它”。

```mermaid
flowchart TD
    IN["CLI Inputs::load / HTTP compile_json"] --> REQ["CompileRequest"]
    REQ --> C["compile"]
    C --> V["validate_model → definition::bind"]
    MODEL["Rust ModelInput<br/>无需消费查询"] --> V
    V --> VALID["ValidatedModel"]
    VALID --> BUILD["ValidatedModel::compile → planner::build"]
    SQL["消费 SQL"] --> BUILD
    BUILD --> SOURCE["source_frame → 带 schema 的来源"]
    SOURCE --> BIND["query::bind → BoundQuery + Analysis"]
    BIND --> PLAN["按分析模式规划 → output_columns"]
    PLAN --> CQ["CompiledQuery"]
    CQ --> RESP["response → 输出合同与调试文本"]
    CQ --> BACKEND["assess_backend / emit_doris"]
```

### 3.1 输入和错误定位

从 [CLI 的 `Inputs::load`](../../crates/metric-cli/src/input.rs) 跟到 SDK 的 `Client::compile`，再看 [HTTP 的 `compile_json`](../../crates/metric-api/src/lib.rs)。完整 JSON 原样发送，由服务端调用 `CompileRequest::from_json`。CLI 还可用 `--name`、`--metric-view`、`--catalog`、`--query` 组装请求，再检查序列化大小。

| 检查 | 源码入口 | 常见误区 |
|---|---|---|
| JSON 请求不超过 256 KiB，结构体输入须为对象 | [`contract.rs`](../../crates/metric-compiler/src/contract.rs) 的 `Object`、`object`、`objects` | 直接用 Serde 反序列化会绕过根对象包装，详见[对象校验说明](serde-object-only.md) |
| 定义体不超过 64 KiB，YAML 按事件读取 | [`metric_view.rs`](../../crates/metric-compiler/src/metric_view.rs) | 未知键、重复键、别名在定义结构阶段处理 |
| 单个 SQL 字段不超过 16 KiB，表达式深度上限 64 | [`sql.rs`](../../crates/metric-compiler/src/sql.rs) | 长左结合表达式很少触发解析器递归，仍需词法预检与 AST 深度复核 |
| 度量引用展开预算为 4,096 个节点 | [`definition/derived.rs`](../../crates/metric-compiler/src/definition/derived.rs) 的 `ExpansionBudget` | 短文本也可能通过反复引用展开为巨大表达式 |

编译失败先看 `error.code`、`error.stage`、`error.path`。例如未选中的度量引用不存在的列，也会在 `definition` 阶段报 `UNKNOWN_FIELD`。路径可定位到 `/metric_view/definition/measures/4/expr`。`message` 用于解释，内部错误会脱敏。查询接口另有 `query_id` 和错误分类，排查时先确认入口。

### 3.2 模型校验与查询编译的生命周期

在 `metric-compiler/src/lib.rs` 连续读 `ModelInput`、`validate_model`、`ValidatedModel::compile` 和 `compile`。以下片段沿用第一个例子，假设 `request` 已解析，外围函数返回 `Result`。

```rust
let model = metric_compiler::validate_model((&request).into())?;
let first = model.compile(&request.query)?;
let second = model.compile("SELECT MEASURE(revenue) AS revenue_sum FROM sales_metrics")?;
```

`ModelInput<'model>` 借用方言、语义配置、定义与 catalog。`ValidatedModel` 持有绑定后的定义并借用 catalog，字段私有。它不保存查询文本、连接、会话或 provider。每次 `compile` 重新构造规划上下文和来源。若要单独修改查询字段，可像 [`validated_model_reuse`](../../crates/metric-compiler/tests/model.rs) 那样从各字段显式构造 `ModelInput`，避免借用整个请求。

`compile(&request)` 是单次调用的便捷入口。`compile_with_source` 适用于同一 catalog 表的一个或多个引用，`compile_with_sources` 按 `catalog.tables` 索引注入多个 provider。测试可注入 `MemTable` 后执行实际计划，规划器会先检查 provider 的 schema。

### 3.3 按名字的可见范围读绑定器

| 输入 | 可以引用什么 | 源码入口 |
|---|---|---|
| 模型 `source` | catalog 表或受限来源 SQL。子查询和非递归 CTE 暴露各自投影，UNION 按位置对齐 | [`definition::bind_table`](../../crates/metric-compiler/src/definition.rs)、[`sql_source::bind`](../../crates/metric-compiler/src/sql_source.rs) |
| 模型 `filter`、维度、聚合参数 | 来源输出列、受支持的行表达式和谓词 | `sql::Scope`、[`sql/row.rs`](../../crates/metric-compiler/src/sql/row.rs) |
| 派生度量 | 基础聚合和同模型度量，允许前向引用，拒绝环 | `derived.rs`、[`scalar.rs`](../../crates/metric-compiler/src/definition/scalar.rs)、[`composite.rs`](../../crates/metric-compiler/src/definition/composite.rs) |
| 消费查询 | 模型公开的维度与度量。`WHERE` 过滤明细，`HAVING` 可按聚合后的度量过滤，`ORDER BY` 引用输出名 | [`query::bind`](../../crates/metric-compiler/src/query.rs)、[`ranking.rs`](../../crates/metric-compiler/src/query/ranking.rs) |

`definition::bind` 先检查方言与语义配置，再处理定义体、来源、相关 catalog 表、过滤器、维度和度量。所有定义都要通过校验。`query::bind` 限制消费 SQL 为单条受支持的 `SELECT`，允许仅选公开维度并显式分组。来源 SQL 支持的 JOIN、CTE 和 UNION 不能直接搬到消费 SQL。

调试列名问题时，追踪 `fold` 和 `Scope`。外部未加引号的标识符按 PG 规则折叠，双引号保留大小写。规划器内部的 `METRIC_DIM_0`、`METRIC_AGG_0` 通过 `exact_column` 精确引用，避免被再次折叠。

`sql::ScalarType` 覆盖 `utf8`、`int64`、`boolean`、`decimal(p,s)`、`date` 和 `timestamp`。Decimal 精度最高 38 位。日期表示日历日，时间点按 UTC 微秒表示。某个类型能进入 catalog，并不保证所有聚合都接受它。例如，跟读 `MIN` 和 `MAX` 时要看 `AggregateSignature::bind` 对数值类型的限制。

### 3.4 聚合复用与数值类型

```bash
target/debug/metric compile --request crates/metric-cli/tests/fixtures/derived_measures.json
```

这个请求按 `category` 输出利润与毛利率。`margin` 引用 `profit` 和 `revenue`，`profit` 又引用 `revenue` 和 `cost`。读计划时先找 `Aggregate`，再看外层 `Projection`。

- `Aggregates::project` 遍历表达式，`register` 用 `HashMap<Expr, String>` 在当前聚合上下文中复用相同表达式。本例只有金额和成本两个 `SUM`。多个投影仍可能重复计算聚合后的表达式。
- 实测 `profit` 为 `decimal(23,3)`，`margin` 为 `decimal(38,2)`。从 `definition::bind_aggregate` 看基础类型，再看 [Decimal 比例](../../crates/metric-compiler/src/definition/composite/decimal_ratio.rs)和外层 `ROUND`。修改精度时也要验证空集、全 NULL、舍入与溢出。
- 行级整数除零报错，聚合后比率的零分母返回 NULL。前者从 [`CheckedOp`](../../crates/metric-compiler/src/sql/row/arithmetic.rs) 读起，后者从 `definition/composite.rs` 读起。把除法移到聚合前会改变计算含义。

## 4. 高级分析先找粒度，再找过滤位置

`MeasureMode` 表示单个输出的计算方式。[`Analysis::bind`](../../crates/metric-compiler/src/query/analysis.rs) 检查所有输出能否组成同一种查询模式。`planner::build` 对枚举做穷尽匹配，再按分支检查类型、日期范围、来源等条件。

| `Analysis` | 规划位置 | 读计划时应验证的问题 |
|---|---|---|
| `Aggregate` | [`project`](../../crates/metric-compiler/src/planner.rs) | 模型过滤和消费 `WHERE` 是否先于聚合，`HAVING` 是否在聚合之后 |
| `Ranked` | [`Ranking::window`](../../crates/metric-compiler/src/planner.rs) | 排名是否基于聚合结果，Top N 是否按名次保留并列 |
| `Compare` | [`period.rs`](../../crates/metric-compiler/src/planner/period.rs) | 当前、上期、去年同期如何按日或月对齐，是否只读需要的分支 |
| `ToDate` | [`to_date.rs`](../../crates/metric-compiler/src/planner/to_date.rs) | 是否从月初或年初读取，再限制展示日期，派生比例是否重算 |
| `Rolling` | [`rolling.rs`](../../crates/metric-compiler/src/planner/rolling.rs) | 同时选择 7 日与 30 日时是否保留最长历史，去重人数是否按整个窗口算 |
| `Fixed` | [`fixed.rs`](../../crates/metric-compiler/src/planner/fixed.rs) | 明细粒度与固定粒度是否从同一批过滤后的行分别聚合 |
| `Closing` | [`closing.rs`](../../crates/metric-compiler/src/planner/closing.rs) | 末日按哪些键选出，同一末日的多条明细是否全被保留 |

模型 `filter` 先应用到来源。普通、排名、固定粒度与期末共用消费 `WHERE` 的明细过滤。同期、累计、滚动各自处理历史读取范围和展示范围。把所有 `WHERE` 提到同一处会提前裁掉窗口历史。时间转换、分桶和日期边界分别看 [`temporal.rs`](../../crates/metric-compiler/src/sql/temporal.rs)、[`grain.rs`](../../crates/metric-compiler/src/sql/grain.rs) 和 [`calendar.rs`](../../crates/metric-compiler/src/planner/calendar.rs)。

### 跟读期末库存

```bash
target/debug/metric compile --request crates/metric-doris/src/models/inventory_snapshots.json
```

这个请求按区域输出期末件数和余额。对着[库存模型](../../crates/metric-doris/src/models/inventory_snapshots.json)从叶节点往上读。

```text
TableScan
  → 只保留 approved = 1 的快照
  → 限定 snapshot_day 在 [2024-02-28, 2024-03-03)
  → 按 region、warehouse 分区计算 MAX(snapshot_day)
  → 保留 snapshot_day = CLOSING_DAY 的所有行
  → 按 region 汇总 quantity、amount
  → 投影并排序
```

为什么要保留分区键？设仓库 11 在区域 A 首日有 10 件，次日在 B 有两笔共 4 件。按区域查询时 A 为 10、B 为 4。全局查询只按仓库取末日，结果为 4。把两个区域的期末值相加会得到错误的 14。[跨区分片测试](../../crates/metric-compiler/tests/parity/edges.rs) 用不同分片大小和合并顺序验证了这两种键。

继续读 `closing::select`、`calendar::is_snapshot_day` 和 `planner::direct_sum`。原始日期或时间戳转业务日期后可以重复截到日。先截到月再截到日，已经无法找回真实快照日。普通度量和期末度量也不能混选。看 [037a 验收](../../specs/037a-analysis-regression/evidence.md) 可对照四个新增边界用例和实际 Doris 结果。

**调试练习**　在请求副本的消费 `WHERE` 中加上 `approved = 1 AND`，保持 YAML 不变。CLI 编译退出码为 2，返回 `UNKNOWN_FIELD`、`query_bind` 和 `/query`。对照上面的计划，模型过滤器确实用到了 `approved`，但该列没有作为公开维度暴露。这个错误在消费查询的作用域检查中就能定位，无需连接 Doris。

## 5. 从逻辑计划到 Doris 结果

遇到“编译成功，查询失败”时，先确认失败在哪一步。离线 Rust 调用方可以直接调用 `CompiledQuery::assess_backend` 或 `emit_doris`。真实查询从已绑定的 `BoundReader` 进入，先检查许可，再生成指向物理表的 SQL。

| 阶段 | 阅读入口 | 要检查的内容 |
|---|---|---|
| 绑定数据源 | [`models.rs`](../../crates/metric-doris/src/models.rs)、[`LocalReader::bind`](../../crates/metric-doris/src/policy.rs) | 模型、内置许可、物理表、明细粒度与列保真声明 |
| 核对请求 | [`BoundReader::prepare`](../../crates/metric-doris/src/policy.rs) | 唯一表、表名、有序列、重新编译的完整逻辑计划和输出合同 |
| 追踪来源 | [`requirements::collect`](../../crates/metric-compiler/src/backend/requirements.rs)、[表达式分类](../../crates/metric-compiler/src/backend/requirements/expression.rs) | 计划节点对应的操作、输入列、输出及阶段。血缘不明会阻止发射 |
| 评估能力 | [`assess_backend`](../../crates/metric-compiler/src/backend/mod.rs)、[`doris::assess`](../../crates/metric-compiler/src/backend/doris.rs) | `CapabilityReport` 区分已知数据损失、证据缺失与候选实现 |
| 生成候选 | [`emitter.rs`](../../crates/metric-compiler/src/backend/emitter.rs)、[表达式渲染](../../crates/metric-compiler/src/backend/emitter/expression.rs) | `DorisCandidate` 带参数化 SQL、有序类型化参数、输出 schema 和报告。通用结论可保持 `Unverified` |
| 会话与执行 | [`LocalReader::run`](../../crates/metric-doris/src/lib.rs)、`BoundReader::verify` | 配置并核对会话、构建与实际表结构，再 prepare 并绑定参数执行 |
| 校验与编码 | [`numeric.rs`](../../crates/metric-doris/src/numeric.rs)、[`text.rs`](../../crates/metric-doris/src/text.rs) | 核对协议、行值及行数和字节预算。成功响应包含 `query_id`、`schema`、`rows`，数值按字符串传输，空值为 JSON `null` |

### 来源身份和扫描次数

看 [`SourceBindings`](../../crates/metric-compiler/src/lib.rs) 时区分三件事。catalog 索引用于追溯原表和列，逻辑名用于 SQL 与部署映射，`TableSource` 实例用于核对本次计划中的扫描。

- `Direct` 保存一个来源。固定粒度可以扫描两次，同期比较可以有多个分支，仍引用同一来源。
- `Sql` 按表引用顺序记录来源。CTE 复用、JOIN、UNION 都要检查扫描与绑定是否对应，遍历结束还需确认没有剩余绑定。
- `Arc::ptr_eq` 只证明同一次编译中的实例身份。若新增优化步骤会重建 `TableSource`，先复核这一假设。跨请求的执行许可比较使用完整逻辑计划与输出合同。

### 许可清单和运行时事实

部署侧由 [`binding::reader`](../../crates/metric-server/src/binding.rs) 读取 `METRIC_DORIS_CONFIG`，从 [`secret::read`](../../crates/metric-server/src/secret.rs) 取得服务端密码，经 `LocalReader::at` 和 `LocalReader::bind` 创建 `BoundReader`。当前[清单](../../crates/metric-doris/src/models/permits.rs)包含 11 个模型、52 个计划，按定义变体分组复用模型校验。空清单、重复 ID、重复逻辑计划或非法定义会导致绑定失败。

计划 ID 只用于清单维护。固定许可下，把库存起始日从 `2024-02-28` 改为 `2024-02-27` 仍能离线编译，却会在执行前返回 `UNVERIFIED_COMBINATION`。可在 [`approved_model_contracts`](../../crates/metric-doris/src/tests.rs) 查看这个反例和[独立冻结的参数及字段预期](../../crates/metric-doris/src/models/expected.txt)。若部署方未提供必要的保真事实，查 `MISSING_SOURCE_FACT`。已知丢失明细粒度或必需列信息时，查 `DATA_LOSS`。

[047b](../../specs/047b-dynamic-sql-policy/spec.md) 允许单独为受管临时 SQL 开启动态许可。沿 [`Session::admit`](../../crates/metric-catalog/src/store/managed/query.rs) 的 `Ticket.dynamic_sql` 跟到 [`BoundReader::prepare_with`](../../crates/metric-doris/src/policy.rs)。未命中固定计划时，`supports_dynamic` 检查单表扫描、聚合、操作阶段和保真证据。`emit_doris_for_table` 对直接分组键按绑定位置识别可补全的非空标记。原始协议和逐行值都要检查。

即使复用连接，每次执行也会重新配置会话并核验部署事实。`DorisCandidate::validate_result` 仅对已识别的输出位置恢复协议缺失的非空标记，同时检查实际行值。意外 NULL、类型不符、溢出或预算超限都会让整次查询失败。不要把 `ColumnMismatch` 统一处理成可空列。

## 6. HTTP 并发、超时与取消

从 [独立服务入口](../../crates/metric-server/src/main.rs) 的 `main` 跟到 `routes`。启动时 `metric_api::app()` 运行离线探针。`--enable-query` 合并独立查询路由，要求配置好的 reader 和 `METRIC_QUERY_TOKEN`。另一条路径是 `--enable-catalog`，可叠加 `--enable-managed`。两种查询模式互斥。`/readyz` 在所有模式下只报告编译能力。示例见 [Doris 指南的查询 API](../guides/doris.md#doris-查询-http-api)。

请求未进入 handler 时，先看 SDK 的 `Client::new`、`Client::https` 与服务端 [`tls::configure` 和 `tls::serve`](../../crates/metric-server/src/tls.rs)。明文路径限制在回环。远程路径先在连接层完成双向 TLS，再将同一个 Axum Router 交给 Hyper。证书授权覆盖新增路由。请求进入查询或目录后，仍须按 Bearer 身份校验权限。两层的失败用例见[握手专项](../../scripts/check_tls.py)。

排查数据库连接时，先核对 `routes` 选择的 `Resolver`。默认只允许回环字面量，`--allow-private-databases` 只扩展出站范围。`Directory::configured` 和 `binding::bind` 共用这个解析器。驱动收到唯一核准的 IPv4，重连和取消沿用它，避免控制连接因 DNS 变化而连到其他 FE。

容器启动从 [Compose](../../deploy/compose.yaml) 的七个文件路径读起。[`secret::config`](../../crates/metric-server/src/secret.rs) 读取目录与受管 JSON，`secret::read` 处理单行密码，`metric-tls` 解析证书与私钥。所有配置在监听前装配。用[容器专项](../../scripts/check_compose.py)跟踪一次发布在重建后如何恢复，重点看 `check_runtime`、`publish`、`query` 和 `test_lifecycle`。

排查 `BINDING_MISMATCH` 时，看 `binding::managed` 序列化的 `Source`。指纹保留规范化的主机名，省略默认地址以兼容旧发布。密码和解析出的动态 IP 不参与指纹。这样轮换密码不影响历史发布，但同名服务重启后可能指向不同数据库，部署方要核对实际数据源。对照 `reader_identity` 的旧字节测试与 `managed_inventory` 的重启测试。

### 6.1 独立查询

| 路由 | 工作名额 | 谁负责释放 |
|---|---|---|
| `POST /v1/compile` | `Semaphore` 容量 4，满载返回 `COMPILER_BUSY` | `spawn_blocking` 闭包持有许可直到工作结束 |
| `POST /v1/query/local/{id}` | `Registry` 容量 2，登记时依次检查阻断、重复 ID、满载 | 工作线程调用 `Registry::finish` |
| `DELETE /v1/query/local/{id}` | 查找已登记 UUID，向已有任务发送取消信号 | 取消时保留原任务名额，直到完成清理 |

排查取消问题时按时间顺序读三处代码。

1. [`Service::submit`](../../crates/metric-api/src/query.rs) 读取正文后登记任务。`Disconnect` 在请求被丢弃时通过 `Drop` 发出取消信号。HTTP 超时返回时，阻塞工作可能仍在进行。
2. [`Control::run`](../../crates/metric-doris/src/control.rs) 借助作用域线程监视完成和取消。取消前核对连接 ID、用户与会话归属，避免误取消其他连接。
3. [`Registry::finish`](../../crates/metric-api/src/query/registry.rs) 移除任务。工作线程异常或 `CancelUnconfirmed` 优先触发阻断，后续登记被拒。普通取消完成后才可复用名额。

两个入口都在收齐正文后占用工作名额。256 KiB 是单请求上限，工作并发数无法约束所有慢连接接收正文时的总内存。扩大服务范围前应单独测量这部分负载。

### 6.2 受管库存查询的版本来自哪里

打开 [库存场景](../../crates/metric-cli/tests/catalog/managed.rs)，从 `managed_inventory` 依次跟到下面五步。可与[开发集成手册](../integration.md)对照。测试用完整库存夹具，手册另用三行简化明细。

1. **请求归属。** [`model.rs`](../../crates/metric-client/src/model.rs) 将目录命令发给指定服务。[`catalog::handle`](../../crates/metric-api/src/catalog.rs) 从唯一 Bearer 头取得 `Session`。工作区、主体和可用来源来自服务端配置。正文接收前占用 8 个普通名额之一，取消和状态各有独立的 2 个名额。
2. **保存定义。** [`Session::ddl`](../../crates/metric-catalog/src/ddl.rs) 把受限 CREATE 解析为 `Draft`，与 `model create` 汇入 [`write_with`](../../crates/metric-catalog/src/store.rs)。先核对主体与幂等键，再在阻塞任务中生成 [Snapshot](../../crates/metric-catalog/src/snapshot.rs)。保存 YAML、来源合同、登记 SQL 和输出列。读取时 `restore` 校验摘要和身份，再按快照重编译。表结构来自已保存的来源版本，访问权取当前配置。
3. **评估影响。** [`Session::check`](../../crates/metric-catalog/src/store/graph.rs) 在只读一致快照中取最新保存版本，调用 [`Snapshot::compare`](../../crates/metric-catalog/src/change.rs)。`verify_links` 验证上游指定版本的输出与下游列合同，`consumers` 反查未退役的下游。`upstream` 只声明合同，不复制数据。检查报告无法覆盖未登记的外部报表。
4. **决定发布。** [`Session::publish`](../../crates/metric-catalog/src/store/managed/publish.rs) 以当前发布为比较基线。API 注入 `BoundReader::preflight`，先核准全部登记查询再验证物理元数据。预检期间不持有工作区写锁。`commit_publication` 在锁内复核退役、版本集合和当前发布，写入绑定指纹与新发布。幂等重试使用原键，发布竞争失败要重读基线。
5. **固定执行。** [`Session::admit`](../../crates/metric-catalog/src/store/managed/query.rs) 在一致快照中解析发布号、核对撤销和绑定、写入准入记录并返回 `Ticket`。[`Managed::submit`](../../crates/metric-api/src/catalog/managed.rs) 先调用 `begin_execution`，再按固定绑定执行登记查询。终态写入成功后才返回结果。回滚创建发布 3 时，已经按发布 2 准入的任务继续用版本 2。发布号固定口径，Doris 行数据仍可能变化。

| 遇到的号码 | 在哪里核对 | 改动影响 |
|---|---|---|
| 目录库格式 2、4 或 5 | `Directory::check`、`check_managed` | 制约可用的表、路由和升级脚本 |
| 快照 `format` 与 `compiler` | `snapshot.rs` | 制约旧定义的可重建性，升级须演练旧库恢复 |
| `revision` 与来源 `version` | `revisions`、`source_versions` | 指定定义与逻辑表合同 |
| `publication` 与 `binding_version` | `publications`、`bindings` | 指定发布时选中的定义和物理读取配置 |
| `query_id` | `admissions`、`completions`、`query_state` | 标识一次执行，用于取消、状态和审计关联 |

### 6.3 取消、撤销、退役和停机

- **取消与撤销。** [`governance.rs`](../../crates/metric-catalog/src/store/managed/governance.rs) 的 `transition` 用工作区事务锁串行裁决派发、取消、撤销和完成。查看 [`governance.sql`](../../crates/metric-catalog/governance.sql) 的 `query_state` 可以还原状态来源。取消已受理时不能把随后到达的成功结果交给调用方。终态丢失或取消未确认会阻断准入，重启后用 `Lease::pending_review` 核对待查任务。
- **退役。** [`retire`](../../crates/metric-catalog/src/store/lifecycle.rs) 先排他锁住工作区准入，再取写锁。准入路径在开启一致性事务前取得对应共享锁，随独立数据库连接释放。未来若引入连接池，须重新验证会话锁的释放时点。当前发布未撤销、未退役模型的任一保存版本依赖目标或仍有未决任务，都会阻止退役。历史读取保留，列表和变更报告排除已退役模型。
- **停机。** Unix 注册 SIGINT 和 SIGTERM，交由 Axum 等待已接收的 HTTP 请求。`sigterm_drains_request` 在收到 `100 Continue` 后发送信号，再补齐正文检查完整响应。断连后的工作可能独立于 HTTP 请求存在，停机前仍需查看活动数，异常退出按[运维手册](../operations.md)核查后端。

## 7. 用设计原则审查改动

| 原则 | 现有实现 | 评审时追问 |
|---|---|---|
| 单一职责和依赖方向 | CLI 组装环境，API 协调请求，目录管理事务，编译器决定语义，Doris 核查运行事实 | 新规则放到 HTTP 后，CLI 会不会得到另一种答案？ |
| 版本和权限分别复核 | 快照不可变，重放、上游读取和执行仍核对当前权限 | 同名跨工作区、撤权重试、旧绑定和并发回滚能否绕过检查？ |
| 故障可恢复 | 变更与成功审计同事务，终态不明时阻断新请求 | 请求断开、事件写入失败或进程中断后，哪个持久记录能说明实际结果？ |
| 用类型表达合法状态 | `ValidatedModel` 字段私有，`Analysis` 和 `SourceBindings` 用枚举区分模式 | 新增分支后，哪些组合必须显式拒绝？穷尽匹配能否提醒遗漏？ |
| 先确定粒度和阶段 | 行表达式、聚合、聚合后表达式、窗口分别处理 | 把过滤提前或把聚合复用到另一分支，会不会改变分母、历史范围或去重集合？ |
| 独立核验输出合同 | 输出列对照实际计划，数据库结果再对照候选 schema | 类型、精度、可空性、行序和错误路径都验证了吗？ |
| 权限最小化，证据不足时拒绝 | 离线编译零扫描，执行另查许可和部署事实 | 只改变日期常量、丢失明细粒度或缺少列保真依据时会怎样？ |
| 所有权与资源寿命一致 | 借用 catalog，`Arc` 共享来源，短时持锁，工作线程负责清理 | 是否跨 `await` 持锁？请求提前结束后资源仍由谁持有？ |
| 用独立预期验证语义 | 手算、DataFusion、自动生成的 Doris SQL、CLI 和 HTTP 逐层核对 | 生产生成器出错时，测试预期会不会跟着一起错？ |
| 先测量再优化 | [Release 编译基线](../../specs/037f-compile-baseline/evidence.md) 分测 CLI 启动与常驻 HTTP | 测的是绑定、计划、编码还是网络？是否核对结果，是否区分噪声与回归？ |

工程约束见 [workspace 清单](../../Cargo.toml)与 [Rust 约定](../engineering/rust.md)。公共库保留可分类的 `Result`，二进制入口再映射退出码。workspace 禁止 `unsafe`，Clippy 拒绝 `unwrap` 和 `expect`。[编译器依赖](../../crates/metric-compiler/Cargo.toml)固定 DataFusion 55.2.0，升级时一起检查 Arrow 类型、sqlparser AST、逻辑计划形状与数据库差分。

## 8. 改一个能力时，从哪里开始

| 变更目标 | 先检查的模块 | 最容易漏掉的验证 |
|---|---|---|
| 新增行函数或类型 | `sql.rs`、`sql/row.rs`、`definition.rs` | NULL 推导、字面量精度、错误阶段、后端表达式分类与值编码 |
| 新增派生度量运算 | `definition/derived.rs`、`scalar.rs`、`composite.rs`、`Aggregates` | 前向引用、环、展开上限、聚合复用、零分母 |
| 扩展来源 SQL | `sql_source.rs`、`planner::source_frame`、`backend/requirements.rs` | 列歧义、CTE 多次引用、UNION 对齐、绑定顺序和参数顺序 |
| 新增分析模式 | `query.rs`、`query/analysis.rs`、`planner/` | 与既有模式的非法组合、交换投影顺序、读取范围和展示范围 |
| 新增 Doris 计划 | `backend/`、`models/permits.rs`、`policy.rs` | 自动 SQL 差分、独立参数预期、越界拒绝、实际部署事实和双入口 |
| 调整服务资源限制 | `metric-api/src/lib.rs`、`query.rs`、`registry.rs`、`metric-doris/src/control.rs` | 断连、取消与完成竞争、超时后名额、异常阻断和恢复 |
| 修改版本和治理逻辑 | `snapshot.rs`、`store/`、`metric-api/src/catalog/` | 格式升级、原键重试、权限、事务锁顺序、撤销竞争和历史重建 |

开始改行为前，按 [SDD 流程](../engineering/sdd.md) 找到 `specs/<切片>/spec.md` 和 `plan.md`，把验收 ID 映射到真实测试，先建立能复现问题的失败用例。涉及计算或下推时按[语义验收约定](../engineering/semantic-tests.md)列出输入、手算值和错误预期。测试要执行编译器生成的计划及 SQL。

### 按故障现象找回归测试

| 现象 | 优先打开的测试 | 先核对什么 |
|---|---|---|
| 错误输入被接受，或 CLI 和 HTTP 响应不同 | [JSON 形状](../../crates/metric-compiler/tests/contract.rs)、[HTTP 合同](../../crates/metric-api/tests/compile.rs)、[双入口编译](../../crates/metric-cli/tests/compile.rs) | 输入字节、媒体类型、错误阶段和路径 |
| 更换来源或改投影后列依赖出错 | [来源绑定](../../crates/metric-compiler/tests/sql_source.rs)、[能力报告](../../crates/metric-compiler/tests/backend_capabilities.rs)、[错位拒绝](../../crates/metric-compiler/src/backend/tests.rs) | catalog 索引、列位置、别名与重复引用 |
| DataFusion 算对了，Doris 结果不同 | [SQL 发射](../../crates/metric-compiler/tests/doris_sql_emitter.rs)、[执行差分](../../crates/metric-compiler/tests/doris_execution_parity.rs)、[公共对照逻辑](../../crates/test-support/oracle.rs) | 先比 SQL 和参数顺序，再比协议字段、实际值、行序和错误 |
| 离线候选通过，真实入口失败 | [业务双入口](../../crates/metric-cli/tests/query/business.rs)、[查询生命周期](../../crates/metric-cli/tests/query/http.rs) | 许可、会话、权限、传输编码和取消时序 |

### 日常离线验证

第一组测试覆盖模型复用、日粒度、期末 SQL 和分析边界。第二组检查许可清单、扫描血缘和取消名额。

```bash
cargo test --workspace --locked --all-features --test model --test analysis \
  --test doris_execution_parity -- validated_model_reuse closing_day_grain \
  closing_sum_candidates analysis_edge_cases
cargo test --workspace --locked --all-features --lib -- \
  approved_model_contracts rejects_scan_drift cancellation_keeps_slot
python3 scripts/check.py
```

[`scripts/check.py`](../../scripts/check.py) 依次运行 Python 测试、规格映射检查、格式、Clippy、Rust 测试、文档构建，以及独立进程、双向 TLS 和 SQL 控制台三个进程检查。详细日志在 `.artifacts/check.log`。规格映射检查只确认文件和名称等结构。判断一项验收是否真的执行，要看测试输出和对应切片的 `evidence.md`。

### 需要真实 Doris 时

下面的命令需要本机 Docker 和已准备好的 `apache/doris:all-in-one-4.1.3` 镜像，会启动临时容器。按需串行运行，常规门禁默认跳过这些测试。

```bash
cargo test --workspace --locked --all-features \
  --test doris_execution_parity -- --ignored --nocapture
cargo test --workspace --locked --all-features --test query -- \
  --ignored --test-threads=1 --nocapture
cargo test --workspace --locked --all-features --lib -- \
  --ignored --test-threads=1 --nocapture
```

还需验收受管服务时，在非 root 账户下准备 PostgreSQL 客户端、`initdb`、`pg_ctl`、`pg_dump` 和 `pg_restore`。运行 `cargo test --workspace --locked --all-features --test catalog -- --include-ignored --test-threads=1`。测试使用临时集群，`METRIC_TEST_BIN` 可指向解包后的绝对路径。完整命令见[贡献指南](../../CONTRIBUTING.md)。

读结果时分开看差分用例、执行许可和双入口验证。[037a](../../specs/037a-analysis-regression/evidence.md) 记录了 111 个差分用例，其中含 14 个预期错误，51 例原始协议缺少非空标记。[037c](../../specs/037c-explicit-permits/evidence.md) 记录了 52 个许可计划，其中 49 个业务计划和 3 个 `items` 计划分别验证。差分用例不会自动进入执行许可。以上都是固定构建上的历史验收结果，切换版本或部署环境后需要重新验证。

排查历史口径时先找请求 ID 对应的发布号、定义版本和绑定号，再按当时的快照及当前授权重建。`ValidatedModel` 只在进程内复用，调试计划文本、`Arc` 身份和许可 ID 都不适合作为持久化版本依据。
