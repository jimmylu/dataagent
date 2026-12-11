# Rust Metric View 语义层技术方案

- 状态：Draft v0.2；设计方案，尚未实现、编译或压测。
- 日期：2026-12-11。
- 技术基座：DataFusion＋Arrow＋Axum；核心以Rust实现，不依赖Spark运行时。
- 前置资料：[Spark源码研究](../../metric_view_research.md)、[原Java技术方案](2026-12-11-semantic-layer-design.md)。
- Spark行为基线：本地源码HEAD `b512b4eb2279426bdafae932a4aeaeb6c4daada3`。
- 强制要求：metric_view产品能力不得低于该Spark实现。此要求覆盖定义、查询、上下文、生命周期与错误行为，不能仅以支持几个聚合函数认定对齐。
- v0.2调整：运行时统一PostgreSQL风格语法；后端确定为Apache Doris、Apache Druid和PrestoDB；Spark保留为能力参照与离线迁移来源，不再要求其原始SQL文本在线兼容。

## 1. 核心决策与相对原方案的变更

推荐“**独立语义模型＋DataFusion编译/执行内核＋后端SQL适配＋Axum服务**”。Arrow负责类型与列式批次，不负责定义业务语义；Axum负责API与流式服务，不参与SQL规划。

本方案不是把Java库名替换成Rust crate。为满足Spark能力下限，需要取消原方案中的若干首版限制：

| 项目 | 原方案 | Rust方案上线要求 |
|---|---|---|
| SQL消费入口 | P1受限SQL | P0，PostgreSQL风格SELECT＋MEASURE，覆盖Spark基线的指标查询能力 |
| SQLSource | 要求转成后端view | P0，直接解析和编译SQL来源，支持基线JOIN、子查询、表达式 |
| 表达式能力 | 预先限制为少量函数 | 建立Spark能力到PG表达式/类型/查询形状的等价映射；基线缺口必须补齐，不能缩小合同规避 |
| 执行位置 | 仅远端SQL | 远端完整执行优先；显式允许时由DataFusion承担同一数据源剩余计算 |
| 时间/精度 | 统一UTC、Decimal固定规则 | 统一metric_pg@1语义合同；保留创建/消费上下文能力，迁移时显式登记语义差异 |
| 临时函数 | 全部禁止 | 区分source/filter与dimension/measure，满足Spark已有上下文行为 |
| 构建依赖 | Java/Calcite | Rust workspace、DataFusion bridge、Arrow、SQL AST emitter |
| 量化门槛 | 原双后端有限子集通过 | Spark兼容矩阵无未实现必需项，再验收Doris、Druid、Presto三个执行路径 |

**能力下限与后端可移植性是两个不同合同**：Spark基线中的有效指标计算能力，在转换为PG语法后必须具备Rust原生执行路径；某一OLAP只接收部分语义时，可以选择经验证的DataFusion执行路径。若用户要求`remote_only`且该后端无法表达，则明确返回该执行策略不可满足，而不是声称metric_view本身不支持。

不能承诺“任意Spark程序在DataFusion里天然可运行”。PG风格前端省去了在线Spark语法兼容层，但类型、函数、时区、除零及UDF仍须明确语义；历史Spark文本由迁移工具转换并生成差异报告。上线前须形成版本化覆盖清单；发现有效基线案例在所有Rust路径均无法执行，即阻断“能力不低于Spark”的验收。以Spark远程执行兜底可以辅助迁移，但不计入Rust原生对齐成绩。

### 1.1 PG语法能省掉什么，不能省掉什么

**可以减少Spark语法转换成本，DataFusion已有可选的PostgreSQL解析方言，但默认是Generic。** 官方配置提供`datafusion.sql_parser.dialect = PostgreSQL`；底层sqlparser提供`PostgreSqlDialect`。本方案让查询SQL、SQLSource、filter、维度expr、度量expr统一走同一个锁版本的PG parser配置。[DataFusion配置](https://datafusion.apache.org/user-guide/configs.html)、[PostgreSqlDialect](https://docs.rs/sqlparser/latest/sqlparser/dialect/struct.PostgreSqlDialect.html)。

```text
input_dialect = postgresql
semantic_profile = metric_pg@1
datafusion.sql_parser.dialect = PostgreSQL
```

这些是配置合同示意，实施时使用锁定DataFusion版本的SessionConfig/SQL parser设置。单独解析YAML表达式时也要显式使用同一方言；仅配置SessionContext不足以覆盖自行调用的parser。

| 层次 | DataFusion可复用 | 本项目仍需承担 |
|---|---|---|
| PG词法/语法 | PostgreSqlDialect及SQL→AST基础 | 锁版本覆盖测试、位置映射、缺失构造诊断 |
| 名称/类型/函数 | DataFusion planner及函数实现 | metric_pg类型、函数、隐式cast及PG差异的规则 |
| 指标语义 | 通用Aggregate/Project/Filter计划 | MEASURE展开、动态粒度、隐藏源字段、上下文、定义校验 |
| 定义DDL | 普通SQL token/字面量处理 | WITH METRICS / LANGUAGE YAML是本产品扩展，非标准PG能力 |
| 目标SQL | unparser/方言输出基础 | Doris、Druid、Presto各自lowering、参数与执行协议 |
| PG协议/生态 | 此选型不提供保证 | 本期不承诺PG wire、pg_catalog、PL/pgSQL或全部PG扩展 |

因此运行链路简化为：**PG parser→metric语义展开→DataFusion计划→三个后端适配**。移除在线Spark方言归一化、双语法入口与全量Spark parser维护；仍保留离线Spark导入和能力测试。维护成本减少多少须用R0实际迁移样本衡量，不预估百分比。

M0 PG覆盖集至少包括双引号与大小写、`::`/CAST、CASE、日期与interval、聚合FILTER、精确DISTINCT、CTE、JOIN/子查询、窗口、HAVING、参数和表达式优先级。每项分别记录“解析成功/计划成功/结果正确”，不能只统计parser通过率。无公开PG SQL表达方式的已确认Spark指标能力，必须通过等价改写或产品函数补齐。

## 2. 业务目标与产品范围

### 2.1 业务目标

1. 保留metric_view建模与查询能力，统一PG语法；历史Spark定义经显式迁移，而非承诺原文本直接运行。
2. 统一指标口径、粒度、过滤与版本，支持同一模型在不同OLAP上运行。
3. 向应用提供Rust SDK、SQL入口、结构化Query API与Arrow结果流。
4. 让每次查询可解释：使用哪个定义、绑定、函数版本、执行位置和SQL。
5. 在受控资源预算内补足后端能力，避免将数据库差异暴露成业务口径差异。

试点目标：至少2个团队、30个指标；选取20项分析任务，将开发中位工时降低50%；既有Spark指标能力有PG表达；语法/类型改变有迁移报告，不静默改变业务口径；三个后端在数据等价且满足能力前提时结果一致。以上均为待验证目标。

### 2.2 做什么与不做什么

做：YAML/SQL入口、来源解析、维度/度量、动态聚合粒度、定义校验与管理、SQL编译、Rust本地计算、远端执行、类型规范、权限接入、取消与可观测性。

不做：完整Spark分布式运行时、ETL调度、跨引擎联邦JOIN、数据仓库存储、自动预聚合调度、完整BI、任意不可信代码在线执行。**SQLSource内部的同后端JOIN属于P0；不能用“不做联邦JOIN”作为删除这项能力的理由。**

语义关系建模（主外键、基数、自动防fan-out）、累计/同比、预聚合匹配属于增强能力，不是当前Spark专用metricview模型已提供的能力。业务可以在SQLSource中写JOIN，平台须执行其既有SQL语义，但不能自动保证作者定义的业务粒度正确。

## 3. Spark能力基线与逐项对齐

### 3.1 基线依据

四个主测试套件作为首批行为来源，连同实际解析、规划、Catalog代码形成清单：

- [MetricViewFactorySuite](../../def/spark/sql/catalyst/src/test/scala/org/apache/spark/sql/metricview/serde/MetricViewFactorySuite.scala)：格式、往返、ordinal和metadata。
- [MetricViewSuite](../../def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewSuite.scala)：来源、表达式、查询和上下文行为。
- [MetricViewV2CatalogSuite](../../def/spark/sql/core/src/test/scala/org/apache/spark/sql/execution/MetricViewV2CatalogSuite.scala)：元数据、依赖、多层namespace与生命周期。
- [HiveMetricViewSuite](../../def/spark/sql/hive/src/test/scala/org/apache/spark/sql/hive/execution/HiveMetricViewSuite.scala)：同一指标语义在Hive环境的覆盖。

现有测试不是完整规格。要补充函数/类型组合、成功查询形状、失败条件及上下文盘点，不能把缺少测试的功能自动判为不存在。研究中HAVING、grouping sets、窗口、直接JOIN多个未聚合metric view的边界尚未充分验证，必须运行对照确认后登记，不能先一律排除。

### 3.2 强制能力矩阵

| ID | Spark能力/边界 | Rust实现 | 验收证据 |
|---|---|---|---|
| S01 | YAML 0.1、source/filter/dimensions/measures | 版本化wire model与保留原文的CanonicalModel | 保留0.1结构；Spark表达式迁移后验证语义往返 |
| S02 | CREATE VIEW WITH METRICS LANGUAGE YAML | token级扩展DDL parser；列名、comment、properties、IF NOT EXISTS/REPLACE | 有效DDL与非法组合逐项对照 |
| S03 | asset与SQLSource | 独立标识符解析及PostgreSqlDialect；SQL计划进入DataFusion | asset、JOIN、子查询、CTE与基线SQL样例 |
| S04 | CASE、标量函数、列算术维度 | TypedExpr＋函数兼容注册表 | 结果、类型、NULL及名称绑定对照 |
| S05 | SUM/AVG/MIN/MAX/COUNT DISTINCT及聚合表达式组合 | 聚合注册表＋表达式树展开；支持多个聚合构成单个measure | 不限于单个AggCall；复杂比例补测试 |
| S06 | MEASURE引用与查询粒度 | SemanticAggregate按scope内MeasureId展开 | 全局、单维、多维与维度-only |
| S07 | filter＋WHERE、ORDER/LIMIT | 分阶段关系计划，保持别名和排序作用域 | 与源表等价SQL对照 |
| S08 | UNION复用、查询别名 | 每关系实例独立RelationInstanceId，稳定field映射 | 重复模型、自UNION不混淆引用 |
| S09 | 列重命名/metadata/schema | 定义ordinal与公开名称分离，保存完整schema及注解 | 改名仍绑定原表达式；重复名拒绝 |
| S10 | 创建时catalog/namespace/SQLConf | 两层CompileContext；保留上下文能力，SQLConf映射为显式PG合同配置 | USE变化、大小写、ANSI、时区回归 |
| S11 | 临时对象及函数规则 | 持久来源不受临时对象遮蔽；维度/度量允许已注册会话函数 | source/filter拒绝临时函数，查询侧行为一致 |
| S12 | CREATE/REPLACE/DROP/DESCRIBE/SHOW及V2属性/重命名 | 独立MetricCatalog服务，DDL映射同一服务接口 | 元数据完整性、类型冲突与依赖 |
| S13 | 深度限制、循环、可选引用限制 | 依赖图、展开预算、上下文检查 | 自引用、循环替换、missing?用例 |
| S14 | MEASURE误用报错 | 语义绑定阶段专用校验 | 普通表、维度、复合参数、外层DISTINCT/FILTER拒绝 |
| S15 | 创建验证不扫描数据 | 元数据provider＋schema/类型检查 | 无scan事件；失败不发布 |
| S16 | V1/V2/Hive存储的业务能力 | 本地持久目录完整承接；Spark/Hive目录桥接按接入需求实现 | 不丢YAML、类型、schema、依赖及上下文 |
| S17 | schema变化与数据类型行为 | 保存expected schema并按Spark基线验证安全转换与错误 | 列删除、类型变化、维度转换、measure类型逐项验证 |

S16区分“业务能力对等”和“JVM插件二进制兼容”：Rust不会实现Java ViewCatalog ABI。若要求直接读写既有Hive Metastore或外部V2 Catalog，必须补协议/服务桥接并通过持久化roundtrip测试，不能将PostgreSQL目录冒充已接入这些系统。协议桥接不承担查询计算。

### 3.3 UDF兼容的诚实边界

维度/度量对会话函数的调用能力必须保留；平台可注册Rust ScalarUDF/AggregateUDF，记录签名、版本及执行实现。JVM/Python函数二进制不会因名称相同而在Rust运行。若现有模型引用此类函数，必须提供语义等价的Rust实现或经批准的隔离函数执行服务；没有实现前，该模型迁移不能验收。函数服务执行会改变成本与安全边界，须单独测试，不能默认开启。

## 4. 技术栈与职责

| 层 | 选择 | 设计边界 |
|---|---|---|
| 语言 | Rust stable，edition/MSRV在M0锁定 | 不猜测最新版本；CI与rust-toolchain.toml一致 |
| 编译/本地执行 | DataFusion | SQL转逻辑计划、表达式/类型、优化、物理执行；不直接定义metric业务规则 |
| 列式模型 | arrow-array、arrow-schema、arrow-buffer、arrow-ipc | 统一Schema/RecordBatch与传输；按DataFusion依赖版本对齐 |
| SQL parser | DataFusion使用的sqlparser版本＋PostgreSqlDialect | 不单独拉另一最新版产生AST类型分裂；显式设置PostgreSQL模式；不是完整PostgreSQL执行器 |
| SQL输出 | datafusion-sql unparser＋后端SQL AST改写 | unparser是复用基础；不是语义正确性保证 |
| HTTP服务 | axum、tower、tower-http、tokio | State/extractor/认证/限流/追踪；CPU规划不能阻塞I/O线程 |
| YAML | yaml-rust2事件解析＋自有位置化节点→serde模型 | 检查重复键/未知字段/深度/alias；保留位置与原文 |
| JSON/schema | serde、serde_json、schemars、JSON Schema验证器 | 使用带tag的类型；wire与内部IR分离 |
| 控制面持久化 | sqlx(PostgreSQL)、migrations | revision、CAS、outbox、任务租约；不存DataFusion私有plan作为真源 |
| 缓存 | moka | 有界、带版本完整key的模型/编译缓存；初版不做结果缓存 |
| Apache Doris | sqlx MySQL或mysql_async，M0择一锁定 | MySQL协议参数绑定、schema、连接/query标识及独立取消通道验证 |
| Apache Druid | reqwest＋rustls，SQL HTTP API | typed parameters、sqlQueryId、SQL context、行流解码、显式取消 |
| Presto（PrestoDB） | reqwest＋rustls，Statement HTTP API | POST提交、nextUri逐页读取、X-Presto-*会话头、取消及错误检测 |
| 异步/资源 | futures、tokio-util CancellationToken、Semaphore | 字节预算＋任务配额；取消token不等于后端已取消 |
| 错误/诊断 | thiserror、miette；binary层anyhow | 稳定业务错误code、源码span、可重试标记 |
| CLI/API | clap、utoipa | CLI读取YAML文件；REST与SQL入口共用服务 |
| 观测/测试 | tracing、OpenTelemetry、metrics；proptest、insta、criterion、testcontainers | 黄金结果＋属性测试＋差分；快照不是结果正确性的替代 |

`serde_yaml`当前官方Rust文档标为deprecated，不选作新项目默认。yaml-rust2提供带Marker的事件接口，重复键策略与位置化定义转换仍需本项目实现。[serde_yaml](https://docs.rs/serde_yaml/latest/serde_yaml/)、[MarkedEventReceiver](https://docs.rs/yaml-rust2/latest/yaml_rust2/parser/trait.MarkedEventReceiver.html)。

核查时docs.rs展示DataFusion 56.0.0；这只是文档观测，不是本文已锁定的构建组合。M0统一锁定DataFusion、Arrow、sqlparser及相关crate，`Cargo.lock`纳入版本管理；`cargo tree -d`检查重复Arrow依赖。禁止跨不兼容Arrow版本传RecordBatch。

## 5. 架构：自有语义层与DataFusion边界

```mermaid
flowchart TD
  IN[YAML / SQL DDL / SQL Query / JSON Query] --> FRONT[PG前端 / Metric DDL扩展 / 位置化AST]
  FRONT --> SEM[Metric语义绑定与改写]
  CAT[版本目录 / Schema快照 / 双上下文] --> SEM
  SEM --> BRIDGE[DataFusion Bridge]
  BRIDGE --> PLAN[DataFusion LogicalPlan / Expr]
  PLAN --> CHECK[语义与后端能力验证]
  CHECK --> REMOTE[全远端 Lowering / Unparser / SQL AST]
  CHECK --> LOCAL[显式允许的混合或本地执行]
  REMOTE --> OLAP[Apache Doris / Apache Druid / Presto]
  LOCAL --> SCAN[同后端数据扫描 TableProvider]
  SCAN --> DF[DataFusion PhysicalPlan]
  OLAP --> ARROW[Arrow RecordBatch流]
  DF --> ARROW
  ARROW --> AXUM[Axum HTTP Stream / Rust SDK]
```

采用“两层IR”，不重复实现整个关系优化器：

- **持久业务层**：DefinitionDoc、CanonicalMetricModel、MetricQuery、MetricId/FieldId、CompileContext、函数合同、QuerySnapshot。自有稳定版本，不包含DataFusion私有序列化。
- **编译关系层**：DataFusion Expr/LogicalPlan为主要关系IR；指标专用节点在语义展开后必须消失。DataFusion升级集中在bridge中处理。

不把所有DataFusion结构包装成一套同构自有RelIR，那会增加同步和优化成本。SDK稳定API暴露自有请求、诊断、编译结果与版本；Arrow批次属于显式版本化数据接口。

### 5.1 Workspace划分

```text
crates/
  metric-model/             # 定义、ID、上下文、错误合同
  metric-definition/        # YAML/JSON、0.1兼容、schema、span
  metric-sql/               # PG SQL前端、Metric DDL扩展、AST规范化
  metric-compiler/          # 引用绑定、聚合语义、DAG、目录依赖
  metric-datafusion/        # DF Expr/Plan桥接、规则、函数与本地执行
  metric-functions/         # metric_pg函数合同、Spark能力映射
  metric-catalog/           # Catalog trait、revision、CAS、依赖
  metric-catalog-postgres/  # SQLx实现、迁移、outbox
  metric-backend/           # Backend trait、capability、execution policy
  metric-doris/            # MySQL协议、方言、metadata、cancel、Arrow builder
  metric-druid/            # SQL HTTP、精确context、parameters、Arrow builder
  metric-presto/           # Statement HTTP、nextUri、会话、Arrow builder
  metric-import-spark/     # 离线语法迁移与差异报告，不在正常查询热路径
  metric-query/             # 快照、任务、执行位置、预算、状态
  metric-api/               # Axum router、认证、流协议、OpenAPI
  metric-cli/               # 文件导入、validate、explain、query
  metric-testkit/           # Spark runner、fixtures、三后端差分
```

core不依赖axum/sqlx。postgres crate不参与业务表达式求值。后端动态选择使用`Arc<dyn Backend + Send + Sync>`；表达式遍历和Arrow批处理不在每行引入trait object调用。

## 6. 定义格式、版本与上下文

### 6.1 YAML结构兼容，SQL与表达式统一PG语法

```sql
CREATE VIEW sales_metrics
WITH METRICS
LANGUAGE YAML
AS $$
version: "0.1"
source: |
  SELECT o.region, o.amount, o.order_id, c.segment
  FROM sales_orders o
  JOIN customers c ON o.customer_id = c.customer_id
filter: amount > 0
dimensions:
  - name: region
    expr: upper(region)
  - name: segment
    expr: segment
measures:
  - name: revenue
    expr: sum(amount)
  - name: orders
    expr: count(distinct order_id)
  - name: average_order_value
    expr: sum(amount) / count(distinct order_id)
$$;
```

该例说明支持SQLSource、同后端JOIN和组合聚合；示例尚未执行，复杂比例属于需新增验证的基线盘点项。不得把全部measure限制成一个SUM或强制用户拆成新DSL。

CanonicalModel包含version、原文、source、filter、按ordinal排列的维度/度量、公开列名与注解、properties、expected schema、创建上下文。业务绑定在独立的target binding revision中映射逻辑关系到物理关系。

保留YAML 0.1字段结构，但格式版本不决定表达式方言。导入API/模型元数据必须携带expression_dialect与semantic_profile；原始Spark文档标为spark并经离线迁移，创建PG模型标为postgresql和metric_pg@1。不能把同一0.1原文静默按不同方言解释。新格式可增加derived measure引用。

### 6.2 一个运行时语义合同，保留迁移审计

正常查询统一使用`input_dialect=postgresql`和`semantic_profile=metric_pg@1`。不再要求在线运行时维护完整spark_compat分支；Spark专有语法只在导入工具与测试oracle中出现。

metric_pg明确规定名称折叠/双引号、Decimal精度与舍入、整数除法、NULL、除零、Timestamp与时区、函数签名。PG风格语法不是对PostgreSQL全部行为的承诺：不限精度NUMERIC、collation、JSON/数组运算、隐式cast、函数重载及错误行为均须逐项声明和测试。DataFusion或目标后端默认不同的地方，要补规则或返回诊断，不能静默使用目标默认。

Spark能力下限仍成立：每种指标能力都要有PG表达与原生执行路径，但不再要求Spark原SQL逐字兼容。迁移中如除法类型不同，插入显式CAST或等价函数并记录差异；无法保持业务结果时标为未完成迁移，不把“更换语法”当作口径变化的授权。通用SQL语义用PostgreSQL测试实例辅助验证，MEASURE与目录扩展用项目oracle，指标能力用Spark对照。

上下文分开保存：`DefinitionContext`决定source/filter的catalog、namespace与语义配置；`ConsumptionContext`决定消费查询及允许的会话函数。保留Spark体现的上下文隔离能力，但SQLConf转换为显式产品配置，不复制Spark私有配置全集。缓存key包含两种上下文和函数版本。

## 7. 定义解析、校验与持久化全流程

1. **SQL DDL解析**：按token解析CREATE VIEW及扩展子句；保留注释、code literal和span。不能通过正则替换WITH METRICS将其伪装成普通view。
2. **YAML解析**：读取version，按版本映射；检查重复键、字段、表达式长度与资源界限；错误映射原始YAML行列。SQL字符串内部报错位置再映射到DDL正文。
3. **来源分类**：分别尝试完整multipart identifier与query解析；不能用是否含SELECT猜测。SQLSource解析为关系AST，收集来源和子查询依赖。
4. **来源绑定**：在创建上下文获得真实schema；catalog-only解析不被调用方临时关系替换。所有来源必须处于允许的单后端执行域。
5. **表达式验证**：解析维度/度量/filter；用schema-only provider建立源计划，按全部维度构造验证聚合，复用DF类型推导并执行metric_pg语义规则。
6. **保持表达式树能力**：measure可以含多个聚合与算术；dimension不能含非法聚合。实际允许范围以Spark基线验证为准，不仅凭名称分类。
7. **上下文与依赖检查**：临时函数、变量、optional reference、深度、循环、列数/改名和对象类型冲突。
8. **输出与存储**：原文＋规范模型＋schema＋注解＋上下文＋依赖＋兼容矩阵写不可变revision；发布CAS更新指针。验证时不得扫描业务数据。

采用schema-only TableProvider：schema可读，但执行scan返回明确内部错误以便测试发现意外扫描。DataFusion的TableProvider支持schema、scan与pushdown能力报告；它不是metric view展开器。[TableProvider](https://docs.rs/datafusion/latest/datafusion/catalog/trait.TableProvider.html)。

Spark的替换错误类别与本服务内部错误分别记录：`code`为稳定业务code，`compat_condition`保留Spark条件名；不要求模仿JVM堆栈或所有错误文案。

## 8. MEASURE与查询编译：避免普通函数解析陷阱

### 8.1 为什么不能只注册一个UDF

把MEASURE注册为普通标量UDF，会丢掉聚合上下文；把它当可执行聚合而不展开，会将“指标定义”错误地当输入数据做二次聚合；普通TableProvider暴露虚拟measure列也不能解决查询粒度问题。

推荐在普通DataFusion规划完成前做**语义预绑定与AST展开**，配合专用逻辑节点保存来源边界。不要假设添加一个AnalyzerRule就能修复早于分析规则发生的列名/函数解析失败。

### 8.2 推荐编译次序

```text
Query SQL / JSON
  -> PostgreSQL AST（保留MEASURE、限定名、span、查询scope）
  -> catalog查找，识别MetricRelation
  -> 绑定公开维度/度量，校验MEASURE形状和修饰符
  -> 为每个关系实例分配RelationInstanceId
  -> 展开source SQL、filter、维度和聚合表达式
  -> 生成带隐藏内部别名的普通关系AST/DF逻辑子计划
  -> DataFusion名称解析、类型检查与metric_pg规则
  -> 确认无MetricRef/MEASURE残留
  -> 受控优化、后端能力验证、执行路径选择
```

每一层scope有独立的SourceFieldId、DimensionId和MeasureId映射。用户解析只能看到公共schema；展开后内部源列仅供度量表达式绑定，不能让`SELECT source_hidden_column`绕过模型暴露面。

全局查询中`MEASURE`展开为聚合表达式后自然形成Aggregate；选择多个维度时按查询GROUP BY决定粒度。基线中的自动分组能力可以由结构化API或编译器展开为显式GROUP BY；不将Spark GROUP BY ALL文本兼容作为PG入口的前提。别名与分组作用域按metric_pg合同处理，不能依赖目标默认行为。

对WHERE/HAVING/ORDER BY中使用的公开字段先按查询阶段绑定，再决定必要的中间投影。特别是ORDER BY/HAVING引用未出现在最终SELECT中的指标时，先生成内部输出列，再裁剪。

### 8.3 DataFusion扩展点

可用`UserDefinedLogicalNodeCore`表达`MetricRelation`、`SemanticAggregate`和边界信息；按版本实现inputs、expressions、schema及重建方法。它们必须在普通执行前lower成标准节点。兼容检查作为自有预验证＋DataFusion分析规则协作；对不能安全下推的节点明确阻止下推。

本地执行阶段原则上无需metric专用物理算子；若逻辑节点仍残留则报编译缺陷。远端完整SQL可通过自有executor执行，或实现RemoteQueryExec及相应ExtensionPlanner以纳入DF执行管线。[逻辑与物理扩展](https://datafusion.apache.org/library-user-guide/extending-operators.html)、[UserDefinedLogicalNodeCore](https://docs.rs/datafusion/latest/datafusion/logical_expr/trait.UserDefinedLogicalNodeCore.html)。

### 8.4 一个端到端查询

```sql
SELECT region, MEASURE(revenue) AS revenue
FROM sales_metrics
WHERE segment = 'enterprise'
GROUP BY region
HAVING MEASURE(revenue) > 1000
ORDER BY revenue DESC
LIMIT 20;
```

```text
来源JOIN与source过滤
  -> 维度投影upper(region)、segment；内部源列保留
  -> 查询WHERE segment='enterprise'
  -> Aggregate(group=upper(region), sum(amount))
  -> HAVING sum(amount)>1000
  -> Sort / Limit / final Project
```

这是目标设计示例；HAVING在所研究Spark分支的支持形状需要M0实际验证。即便Spark某个组合不支持，Rust可作为增强支持，但不能据此声称原分支已覆盖该案例。

## 9. 三种执行路径与多方言编译

### 9.1 执行策略是API合同

| 策略 | 行为 | 适用 |
|---|---|---|
| `remote_only` | 整个计划编译为单后端SQL | 生产默认，成本与数据位置明确 |
| `allow_local` | 经预算批准，远端scan/部分计算＋DataFusion剩余算子 | 原生兼容兜底、后端缺少函数 |
| `local_reference` | DataFusion处理受控Arrow/Parquet fixtures | 测试与SDK；不是生产性能承诺 |

默认策略可以按workspace配置。Rust原生能力验收必须明确所需策略，且不依赖Spark执行。若本地算法不符合声明的metric_pg合同，allow_local也不能解决；必须补函数/规则；Spark迁移差异单独审核。

不做跨后端数据联邦：SQLSource涉及的表若映射不同执行域，返回可定位的绑定错误；此为新增多后端绑定约束。对于Spark已支持的单执行域多表查询，必须具备有效执行路径。需接入外部存储的Spark资产应有相应provider或迁移绑定，未接入不能计为已完成迁移。

### 9.2 远端SQL生成

DataFusion LogicalPlan→能力检查→方言lowering→unparser/目标AST→参数槽位和结果schema。DataFusion有SQL unparser模块，但其支持节点、函数输出及方言覆盖需锁版本验证。[unparser](https://docs.rs/datafusion-sql/latest/datafusion_sql/unparser/index.html)。

对不能反解析的扩展节点，先lower或由adapter专门生成；不能直接调用Display/to_string充当安全目标SQL。类型转换、NULL排序、时间桶、精确distinct、聚合FILTER、字符串语义、ANSI除零、Decimal与溢出都进入能力矩阵。

SQLSource也进入同一关系编译链；不把原始source.sql拼进另一方言。值参数绑定，标识符来自已解析绑定并逐段quote。参数化模板和具体参数分离，不能用参数文本替换SQL片段。

### 9.3 混合执行的正确性

TableProvider的filter pushdown只有在语义等价时返回Exact；Inexact必须保留本地过滤；不能处理则Unsupported。LIMIT不可跨本地过滤或聚合过早下推。聚合下推须区分完整与partial：AVG需要SUM/COUNT，COUNT DISTINCT不能简单合并计数。

为避免变成未经规划的分布式系统，首版优先选择“整个查询远端”或“单后端一次读取必要数据后本地完整剩余计算”；复杂碎片化多远端请求计划后续再开放。读取量、内存和spill预算写入explain与QuerySnapshot，超过预算失败，不能无界拉取数据。

本地初始预算建议：单查询内存512MiB、spill 2GiB、远端读取1GiB；worker总体预算低于进程可用内存。DataFusion内存管理、spill支持需对实际算子验证；不能只设置一个全局参数就宣称所有操作受控。

混合执行还必须说明读取一致性：多个TableProvider分别扫描不同表，不自动共享同一数据库快照。优先把SQLSource整体作为一次远端查询读取，再本地完成metric聚合；确需多表分别扫描时，只有后端连接器能提供所需一致性合同才允许该计划。后端不支持共享快照而业务要求单查询快照时，选择全远端或拒绝该执行策略，不能将拼接出来的不同时刻数据称为等价结果。Explain记录一致性模式、扫描次数与数据移动预算。

### 9.4 三个后端的适配方案

本文Presto明确指**PrestoDB（prestodb/presto）**；不将Trino的协议、SQL行为或Rust客户端直接视为等价实现。版本与connector组合在R0冻结。

| 后端 | 提交/取数 | 参数策略 | 取消与终态 |
|---|---|---|---|
| Apache Doris | FE MySQL协议，异步驱动逐行/批读取 | 优先验证二进制prepared statement，参数与SQL分离 | 独立控制连接执行所选版本支持的KILL QUERY流程；记录准确连接/query身份 |
| Apache Druid | POST `/druid/v2/sql`，推荐arrayLines并携带header/type信息 | `?`槽位＋JSON `parameters:[{type,value}]` | 指定`context.sqlQueryId`；DELETE `/druid/v2/sql/{sqlQueryId}`；取消响应不等于数据已完整返回 |
| PrestoDB | POST `/v1/statement`，持续GET响应中的`nextUri`读取页 | adapter管理PREPARE/EXECUTE或协议prepared状态；不能假设HTTP有通用JSON bind参数 | 对当前`nextUri`发DELETE取消；逐页检查error、data与后续URI，直到无nextUri且无error |

Doris明确提供MySQL连接协议；这不能自动证明所有MySQL驱动功能或prepared statement行为都兼容，需验证所选驱动、版本与负载。[Doris MySQL连接](https://doris.apache.org/docs/3.x/db-connect/database-connect)。

Druid官方SQL API支持类型化parameters、sqlQueryId和取消接口。[Druid SQL API](https://druid.apache.org/docs/latest/api-reference/sql-api/)。Presto官方协议规定POST提交、nextUri分页与DELETE取消；本次官网页面无法直接获取，已核对PrestoDB仓库内官方文档源码。[PrestoDB client protocol](https://github.com/prestodb/presto/blob/master/presto-docs/src/main/sphinx/develop/client-protocol.rst)。

Presto参数的最终传递方式在R0通过协议实验锁定；若EXECUTE USING必须携带字面量，只能由TypedValue→SQL AST literal emitter生成并转义，禁止字符串替换。Presto会话状态头、catalog/schema与prepared状态按query隔离；分页URI可能经过代理或不同节点，按部署配置验证允许的端点，不盲目向任意返回地址携带认证信息。空data但仍有nextUri不能当查询结束，也不能重新POST导致重复执行。

`PreparedQuery`应拆分为SQL AST/参数、结果schema以及`BackendRequest`：`DorisPrepared`、`DruidSqlRequest`、`PrestoStatementRequest`。后端查询context和会话设置属于快照及缓存key，不能塞进通用SQL字符串后丢失。

### 9.5 三后端语义差异与数据前提

| 差异 | 设计要求 |
|---|---|
| Doris类型、Decimal与时间函数 | 按具体版本验证精度/scale、溢出、日期与NULL；不能套用另一MySQL兼容引擎规则 |
| Druid精确COUNT DISTINCT | 设置并验证`useApproximateCountDistinct=false`；多个精确distinct等形状另验，不能默认近似 |
| Druid TopN | 要求精确结果时设置并验证`useApproximateTopN=false`，不让查询优化暗中改变精度 |
| Druid Decimal | 官方DECIMAL映射DOUBLE、使用浮点计算，不作为精确Decimal原生后端 |
| Druid时间 | 原生时间按毫秒处理；不能声称能从已经截断的数据恢复微秒 |
| Druid rollup/草图 | 记录摄入grain、rollup与草图类型；预聚合后丢失明细不能用本地计算恢复 |
| Druid多值维度/JOIN/子查询 | 区分ARRAY与历史多值字符串语义，按实际计划验证基数、行展开及支持形状 |
| Presto connector | capability不仅绑定Presto版本，还绑定connector、catalog、类型映射及会话设置 |
| 三者NULL、除法、排序、函数 | 按metric_pg合同逐项lower，禁止按函数同名认定等价 |

Druid默认查询context可使用近似distinct及TopN，须显式控制。[Druid SQL query context](https://druid.apache.org/docs/latest/querying/sql-query-context/)。其类型文档明确DECIMAL采用浮点计算、时间为毫秒。[Druid SQL types](https://druid.apache.org/docs/latest/querying/sql-data-types/)。

**DataFusion本地补偿只能补计算能力，不能补回信息。** 精确金额模型绑定Druid时，建议保留整数最小货币单位或可无损解析的原始十进制字符串，在远端不做有损算术，读取后由Arrow Decimal/DataFusion计算；固定scale、整数范围和溢出须验证。若仅存DOUBLE，不能通过CAST声称恢复原始金额；若rollup已丢失order_id，也不能重新做精确订单去重。

因此Binding新增`source_grain`、`rollup`、`numeric_encoding/scale`、`timestamp_resolution`、`multi_value_semantics`等数据前提。能力状态除NATIVE/REWRITE/LOCAL外，区分`DATA_LOSS`与`UNSUPPORTED_OPERATOR`。DATA_LOSS必须修改摄入/绑定或保留原始数据，不能自动allow_local掩盖。

“metric_view能力不低于Spark”继续作为产品门槛，但不承诺任何Druid数据集都与原始明细等价。三个后端必须分别验证：原生可执行集合、可由Rust精确补偿的集合、因数据已损失而不可满足的集合。对不可满足的绑定明确拒绝，不计入已完成业务迁移。

## 10. Arrow类型与流式结果

Arrow承担Schema、RecordBatch、Decimal/时间/嵌套值表示与IPC。它允许共享内存中的零拷贝访问，不意味着HTTP解码、数据库协议转换、压缩、TLS和JSON输出全程零拷贝。[Arrow列式格式](https://arrow.apache.org/docs/format/Columnar.html)。

- Doris MySQL结果逐列读取进入Arrow builder，Decimal按精确值构造，禁止经过f64。
- Druid SQL HTTP行流依据header/types解码，保留LONG/DOUBLE与毫秒时间语义；不能把DOUBLE标注成精确Decimal。
- Presto按每页columns/typeSignature解码data；Decimal以精确文本处理，JSON数字解码不得先降为f64。三者都不能因内部统一Arrow而被称为原生Arrow传输。
- Arrow时间单位/时区、Decimal precision/scale、dictionary encoding和nullability都校验；拥有同一个Arrow类型不等于运算语义一致。
- 业务Decimal结果应由profile确定，不沿用原Java方案统一Decimal(38,6)规则。
- 批次按字节和行数双重上限切分；`RecordBatch`复制尽可能共享数组buffer；小slice可能持有大buffer，仍需按实际持有内存计费。

HTTP支持NDJSON业务格式和Arrow IPC流。Arrow流结束本身不证明业务成功，查询状态接口记录最终结果，客户端必须检查终态；需要单连接成功确认时采用项目定义的带schema/batch/terminal封装协议，而不是向标准Arrow IPC任意追加私有JSON。Arrow Flight可后续通过tonic/arrow-flight提供，不作为Axum REST首版必需项。

有界channel不仅限制批次数，还要限制总字节。慢消费者导致背压；断连触发CancellationToken并调用后端cancel。本地query stream drop、I/O任务停止、远端查询停止三者分别确认，不能混为一个动作。

## 11. Rust接口、并发与错误设计

以下为边界草图，省略业务类型定义，不是可直接编译的实现代码：

```rust
use std::{future::Future, pin::Pin, sync::Arc};
use arrow_array::RecordBatch;
use arrow_schema::SchemaRef;
use futures::Stream;

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
type BatchStream = Pin<Box<dyn Stream<Item = Result<RecordBatch, QueryError>> + Send>>;

pub trait Backend: Send + Sync {
    fn capabilities(&self) -> &CapabilitySet;
    fn compile(&self, plan: &BoundQuery) -> Result<PreparedQuery, CompileError>;
    fn execute<'a>(&'a self, query: PreparedQuery, ctx: ExecutionContext)
        -> BoxFuture<'a, Result<QueryHandle, QueryError>>;
    fn cancel<'a>(&'a self, id: &'a BackendQueryId)
        -> BoxFuture<'a, Result<CancelOutcome, QueryError>>;
}

pub struct QueryHandle {
    pub schema: SchemaRef,
    pub batches: BatchStream,
    pub control: Arc<dyn QueryControl>,
}
```

采用object-safe BoxFuture用于动态backend集合，避免把含原生async方法的trait直接当dyn使用。热路径用枚举/泛型，边界使用trait object；不追求把所有类型泛型化。

`AppState`共享连接池、目录、backend registry和编译缓存；每请求创建隔离的上下文。不能将带可变临时函数/表的单个SessionContext共享给所有workspace。不可变catalog快照用Arc共享，不持锁跨await。

CPU密集的解析/规划使用受Semaphore约束的专用线程池或spawn_blocking；spawn_blocking启动后不能靠abort可靠停止，需表达式深度/规模限制和协作deadline。DataFusion执行按选定版本运行模型接入Tokio并设置资源隔离，避免API线程被CPU任务长期占用。

crate错误使用thiserror；CompileError含phase/span/profile/target/compat_condition；API映射稳定code，隐藏内部凭据。binary入口可用anyhow。生产路径不使用unwrap/expect处理用户输入；所有跨任务错误需Send＋Sync。

## 12. Catalog、发布与查询生命周期

保留原方案revision、binding、validation、publication、query_job、audit、outbox表。新增`semantic_profile`、`function_registry_version`、`consumer_context_fingerprint`、`execution_policy`、`engine_version`、`schema_fingerprint`。

定义原文与规范结构是持久真源；DataFusion计划缓存可失效重编译，不把其私有protobuf/Serde当永久兼容格式。

- 发布事务CAS更新指针；失败保留旧对象；回滚不能自动恢复后端已删除字段。
- 查询提交固定definition/binding/profile/function版本。查询侧临时函数注册变更影响新请求，不改变已固定查询。
- 兼容层保留目录对象类型、列注解、SQL描述属性和完整YAML。描述属性截断不能用于重建定义。
- schema drift触发重新验证；目标DDL竞态与读取快照的新鲜度明确记录。不能无依据承诺永不发生运行期schema错误。
- 双上下文和授权范围进入缓存key；未知配置不得静默忽略，应标明支持、等价映射或兼容缺口。

```mermaid
sequenceDiagram
  participant U as 调用方
  participant A as Axum
  participant C as 目录与编译服务
  participant W as Worker
  participant B as 后端或DataFusion
  U->>A: SQL/Query API
  A->>C: 授权并固定revision与上下文
  C->>C: metric展开、DF计划、能力与预算检查
  C-->>A: 执行计划与queryId
  A-->>U: queryId
  U->>A: 订阅结果流
  W->>C: 领取租约并复核权限
  A->>W: 建立有背压的结果通道
  W->>B: 提交执行
  B-->>W: RecordBatch/远端响应
  W-->>A: 批次与终态
  A-->>U: 数据＋成功或错误合同
```

任务状态：QUEUED→RUNNING→SUCCEEDED/FAILED；取消经CANCEL_REQUESTED确认后CANCELLED；进程故障可能进入UNKNOWN。租约含fencing token，但外部数据库未必接受fencing，需query ID对账。无法证明未提交或已终止时，不自动重提。

Doris独立控制连接取消、Druid按sqlQueryId取消、Presto按最新nextUri取消都在M0验证。HTTP断开不等于后端停止；部分结果已发送也不能将任务标成功。待订阅任务最多等待30秒且受总deadline控制，未订阅不提交远端查询。

## 13. 服务API与产品能力

Axum提供以下P0接口；SQL DDL与REST最终调用同一目录服务，避免两套语义：

| 接口 | 行为 |
|---|---|
| `POST /v1/.../definitions` | YAML/JSON或DDL输入，创建draft |
| `POST /v1/.../validate` | schema、上下文、metric_pg合同、Spark能力映射、各target验证 |
| `POST /v1/.../publish` | revision CAS发布/回滚 |
| `POST /v1/.../sql` | DDL、SELECT/MEASURE、SHOW/DESCRIBE等兼容命令 |
| `POST /v1/.../compile` | SQL或结构化query→SQL/DF计划、位置、预算、diagnostics |
| `POST /v1/.../queries` | 创建查询与幂等key |
| `GET /v1/.../queries/{id}/stream` | Arrow IPC或NDJSON流 |
| `GET /v1/.../queries/{id}` | 权威状态、版本、执行位置、后端ID |
| `POST /v1/.../queries/{id}/cancel` | 幂等请求取消，不提前声称已取消 |

SQL入口不是任意数据库管理代理。允许的DDL是语义目录命令，SELECT来源按授权绑定；不开放DROP物理表、任意外部URL或DataFusion隐式外部文件扫描。SQLSource来源多表逐个授权，展开后的真实依赖也必须验证。

功能模型沿用定义、语义编译、执行与治理四部分。新增“Spark指标能力覆盖”看板，按case/function/type/context显示缺口；不能只显示一个无依据的总体兼容百分比。

## 14. 验收：能力不低于Spark如何被证明

### 14.1 对照程序与证据

M0构建`compatibility-manifest`：每项记录Spark原用例、迁移后的PG SQL/YAML、配置映射、输入schema/data、语法及语义差异、预期结果/错误、Rust路径、后端能力与负责人。Spark测试runner锁HEAD和配置；Rust测试runner不调用Spark计算结果。

**Spark作为oracle运行一次或持续差分，不等于Rust生产依赖Spark。** 原生兼容报告分别列结果值、类型、NULL、顺序、错误条件、metadata和上下文；不能只比较打印字符串。

| 门槛 | 目标 |
|---|---|
| 核心能力S01—S17 | 全部有验证结果；必需项无UNIMPLEMENTED |
| Spark既有metric suite | 转换为PG表达后的能力用例100%通过；语义差异显式审核，环境专属用例明确映射 |
| 额外盘点 | 来源SQL、函数/类型/配置、HAVING/窗口/grouping sets等逐项验证并补测试 |
| Rust原生路径 | 所有确认有效的必需基线案例至少有一条Rust执行路径成功；拒绝不算通过 |
| 三后端 | Doris、Druid、Presto各自锁版本，验证remote/local/数据前提矩阵；不把local补偿冒充远端覆盖 |
| 错误行为 | MEASURE误用、临时对象、类型、深度/循环、DDL冲突均定位准确 |
| 稳定性 | 发布并发、schema漂移、取消、断流、worker故障无伪成功 |

目标初始规模：复用全部已识别metric相关测试，补充≥500个语义case及≥10,000组性质测试seed。case数量只是覆盖投入，不替代逐能力通过。

v0.2新增强制验证组：

- PG前端：同一表达式放在query、SQLSource、filter、dimension.expr、measure.expr时采用一致的解析配置；单独记录parser/planner/执行三层覆盖。
- Doris：prepared参数类型、Decimal精度、fetch中断、连接池复用与取消目标身份。
- Druid：精确distinct/TopN配置、JSON类型参数、毫秒时间、多值列与JOIN；Decimal DOUBLE误绑定及rollup丢失字段必须拒绝；保留精确原值的local路径必须通过精确结果对照。
- PrestoDB：初始空页、多个nextUri、会话头传播、类型签名、分页中error、取消竞态；针对锁定connector而非仅Presto版本出报告。
- 三后端同结果测试使用业务等价的数据与编码；不能将Druid DOUBLE与另两个后端Decimal的差异用浮点容差抹平。

### 14.2 结果与语义对照

计数/整数/Decimal/NULL精确比较，Timestamp先按语义检查再比较instant/日历值。浮点聚合容差由函数合同指定，不允许容差掩盖NULL、溢出或Decimal退化。无ORDER按多重集合比较；有ORDER验证排序，未提供tie-breaker的并列项不强制固定内部顺序。

额外测试包括：同名源字段与维度、关系别名、多次引用同一视图、measure中多聚合比率、精确distinct、空输入、过滤全部行、大小写、非UTC会话、ANSI开关、临时函数版本变化、SQLSource子查询中的依赖。

### 14.3 工程验证

`cargo fmt --check`、锁依赖的build/test、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`，以及真实支持feature组合测试；禁止仅通过互斥feature无法构建的“all-features”命令假装验证，存在互斥组合时使用显式CI矩阵。`cargo deny`/安全审计检查依赖。Criterion只测编译热路径，服务与后端压测分开。

## 15. 量化目标与资源口径

以下是设计目标，不能依据Rust语言宣称已经优于Java方案。

基准：编译/API单实例4 vCPU/8GiB；worker单实例8 vCPU/16GiB；1,000模型、10,000revision；典型查询5维10度量，复杂查询20维50度量与SQLSource多表；80%/20%混合。锁定后端、crate、数据集及资源；预热5分钟，测30分钟，重复3轮。

| 指标 | 初始目标 | 测量边界 |
|---|---|---|
| warm编译 | p95≤50ms，p99≤150ms | metadata/模型缓存命中，不要求结果SQL缓存命中；不含远端I/O |
| cold绑定/编译 | p95≤500ms | metadata快照已获取，含SQLSource解析和类型绑定 |
| compile API | 单实例100 req/s，服务错误率<0.1% | 满足同一负载的时延目标；计入目录/授权开销 |
| 远端完整执行开销 | 小结果服务附加p95≤100ms | 按请求分段测量，不相减两个p95 |
| SQL质量 | ≥90%黄金性能查询≤手工SQL1.2倍，无查询>2倍 | 每后端独立测；相同结果、数据与缓存条件 |
| Arrow流缓冲 | 单stream≤8MiB受控排队预算 | 另计正在解码批次及实际保留buffer；有worker总内存预算 |
| 取消 | 接受p95≤200ms；健康目标确认停止p95≤5s | local/remote分别测；UNKNOWN不计成功 |
| 内存稳定性 | 24小时稳态无持续增长，超预算有明确失败 | 覆盖slice持有、慢消费者、SQLSource大JOIN与spill清理 |
| 发布一致性 | 成功发布后新请求100%取得权威新指针 | 固定旧revision请求继续旧快照 |
| 兼容性 | 确认的Spark必需基线100%原生通过 | 不用性能理由删除正确性case |

本地补偿没有沿用“远端100并发”的容量承诺：512MiB/查询的预算意味着8GiB可用执行内存最多约16个此类查询，还须预留进程、Arrow及连接开销。按内存/CPU加权调度，不能只设请求计数Semaphore。

## 16. 实施阶段、风险与退出条件

| 阶段 | 交付 | 退出条件 |
|---|---|---|
| R0 基线与可行性 | Spark runner、manifest、依赖锁定、DF扩展与unparser小验证 | 先验证SQLSource JOIN、组合measure、作用域、时区/Decimal和UDF上下文；明确所有兼容缺口 |
| R1 定义与目录 | 0.1格式、DDL、revision、schema-only验证、上下文 | S01/S02/S09—S13/S15核心通过 |
| R2 原生语义 | MEASURE展开、DF兼容函数/规则、Arrow本地结果 | S03—S08、S14/S17通过，不依赖Spark执行 |
| R3 三后端 | SQL lowering、metadata、参数、远端与local路径 | 三后端矩阵、执行预算、结果差分通过 |
| R4 服务与治理 | Axum、任务/流式/取消、权限、目录桥接 | 故障注入、发布并发、越权及协议验证通过 |
| R5 试点与性能 | 业务指标迁移、压测/恢复报告 | 全部基线原生通过，业务验收及量化门槛满足 |

不沿用原Java方案12—16周作为确定排期。增加SQLSource、SQL消费、PG语义合同和本地执行后，工作量明显扩大。R0建议2—3周，产出缺口数量与实现难度后再估R1—R5；需要编译器/查询引擎、Rust异步服务、OLAP与测试能力，不能只按REST服务工作量估算。

主要风险：DataFusion的PG解析覆盖不等于PG执行语义；函数覆盖不足；JVM/Python UDF迁移；Druid精度/rollup不可逆损失；优化改写改变错误行为；unparser无法覆盖SQLSource形状；Arrow类型转换损失精度；本地兜底的数据读取成本；目标目录协议尚未接入。每项必须有验证case、可实施补齐路径与负责人，不能用“UNSUPPORTED”关闭基线差距。

若R0发现必须支持的函数/数据源依赖无法在可接受成本内原生实现，应明确报告“当前设计尚不能证明满足能力下限”，调整投入或技术路线；不得改写为“完整兼容已实现”。

## 17. 实测反馈：本轮尚未通过三后端一致性验收

[验证报告](2026-12-11-semantic-layer-validation.md)及[可复现工件](../../validation/README.md)已经建立。DataFusion Python发布包55.0.0的34个探针中，28个结果符合人工预期、4个负向用例按预期拒绝、2个正向缺口；未编译本地57.0.0-dev源码。

实测约束纳入后续实现：

- PG parser不保证JSONB支持；本次JSONB在规划阶段拒绝，无界NUMERIC在collect阶段溢出。定义校验必须明确类型界限。
- DataFusion未内建MEASURE及metric DDL；两者必须由本产品前端与语义重写实现。
- Doris镜像4.1.3、服务报告4.1.3-rc02构建中，整数`5/2`返回2.5，`5 DIV 2`返回2；lowering必须依据输入类型处理。FILTER与默认NULL排序同样需要适配。
- Druid26.0.0在服务返回前已将Decimal大整数9007199254740993变成9007199254740992，印证不能用客户端Decimal转换恢复精度。legacy NULL与SQL NULL模式也有实测差异。
- Druid本次只有broker inline数据验证，不能将结果推广到持久化摄入或所有版本。ROW_NUMBER及部分查询形状失败需按版本/形状记录。
- Presto0.295镜像及备用下载受阻，没有执行SQL；其适配器、分页协议和语义一致性仍为未验证，不能计入上线门槛已通过。

这些是设计探针，不是自动编译器端到端验收。下一阶段必须补Presto执行、真实表与摄入数据、协议参数/取消、Spark能力差分，以及锁定Rust构建版本验证。

## 18. 官方依据与复核范围

以下为本次查阅的一手文档，实际API以实施锁定版本为准：

1. [DataFusion SQL参考](https://datafusion.apache.org/user-guide/sql/index.html)：SQL覆盖以具体条目为准，不等同Spark SQL全集。
2. [DataFusion操作符扩展](https://datafusion.apache.org/library-user-guide/extending-operators.html)：逻辑节点、ExtensionPlanner及物理计划扩展。
3. [DataFusion SQL unparser](https://docs.rs/datafusion-sql/latest/datafusion_sql/unparser/index.html)：关系计划输出SQL的基础模块，仍需目标能力验证。
4. [Arrow格式](https://arrow.apache.org/docs/format/Columnar.html)：列式布局、类型与共享内存访问能力。
5. [Axum](https://docs.rs/axum/latest/axum/)：State/extractor与tower生态。
6. [sqlparser PostgreSqlDialect](https://docs.rs/sqlparser/latest/sqlparser/dialect/struct.PostgreSqlDialect.html)：PG parser方言，不构成完整PG数据库兼容承诺。
7. [SQLx](https://docs.rs/sqlx/latest/sqlx/)：异步数据库驱动与连接池；具体Doris兼容性须集成验证。
8. [CancellationToken](https://docs.rs/tokio-util/latest/tokio_util/sync/struct.CancellationToken.html)：协作取消信号，不替代远端KILL/取消协议。

已完成设计、文档核查及第17节的隔离实测；尚未创建产品Rust工程、运行Spark oracle或完成三后端一致性验收。性能与完整能力对齐仍须按实施阶段产生证据。
