# 001—005 复盘与后续迭代计划

2026-12-13，001—005 复盘基线为 `3335692`。2026-12-14 在 026 本地验收后调整后续顺序。当前产品范围以 [PROJECT.md](../PROJECT.md) 为准，完成状态以 `specs/` 下的规格与证据为准。

## 迭代顺序

**M8 单机试用已完成 [047b 本机验证](../../specs/047b-dynamic-sql-policy/evidence.md)，当前进入 [M9 统一元数据目录](2026-12-16-m9-unified-catalog/README.md)。** 048—051 暂停，保留原编号和相对顺序。M5 搁置，按实际需求重评。M6 已完成本机业务验收，037a—037f 处理[架构复盘](2026-12-15-m6-architecture-review/README.md)中的改造项。M7 从 [038 模型目录与不可变版本](../../specs/038-model-catalog/spec.md) 开始。

| 阶段 | 切片 | 进度与交付目标 |
|---|---|---|
| M1 基础语义编译 | 001—005 | 已完成本地验收 |
| M2 常用业务指标编译 | 006—011 | 已完成本地验收，生产入口只编译 |
| M3 首个后端执行验证 | 012—014 | 单节点差分 13 例适配后通过，原始协议仍缺计数列非空标记 |
| M3.5 核心业务语义增强 | 015—020 | 电商和广告模型的 17 个指标已通过固定数据的本地与 Doris 差分验收 |
| M4 复杂数据来源与时间语义 | 021—026 | 来源子查询、CTE、UNION、业务日期、分桶和区间过滤已通过本地与 Doris 差分验收 |
| M4.5 Doris 端到端查询 | 027—031 | 已在本机单节点验收，CLI 与 HTTP 的 23 个业务与时间请求结果和错误一致 |
| M6 高级分析指标 | 032—037 | 同期比较、累计、窗口、排名、跨粒度和半可加指标已通过本机 Doris 验收 |
| M7 指标资产管理与服务治理 | 038—042 | 按版本发布和查询模型，管理依赖、权限、审计与服务生命周期 |
| 整体验收与交付 | [043](../../specs/043-doris-service-acceptance/spec.md) | 本机 Doris、受管目录、独立运行包、运维与集成验证 |
| M8 容器化交付 | 044—051 | 服务端和客户端拆分、安全接入、容器部署与生产规模验收 |
| M9 统一元数据目录 | 052—063 | 物理表和指标模型的注册、发现、按版本绑定与可选外部目录接入 |
| M5 多后端执行与一致性 | 搁置 | 由实际用户需求触发重新评估 |

CLI 和 HTTP 已支持本机发布、回滚、受限查询、运行治理与[受限目录 DDL](../../specs/042-asset-lifecycle/spec.md)。交付状态和未通过项见 [043 验收记录](../../specs/043-doris-service-acceptance/evidence.md)。

## M1 基础语义编译

000 建立 Rust 工程、HTTP、CLI 和本地门禁。其后五个业务切片共 43 项验收。

| 切片及证据 | 交付 | 验收项 |
|---|---|---:|
| [001](../../specs/001-semantic-compile/evidence.md) | 请求内 catalog、YAML、MEASURE 展开、全局和动态分组 | 11 |
| [002](../../specs/002-sql-source/evidence.md) | 受限 SELECT 来源、投影、过滤、一次 INNER 或 LEFT JOIN | 10 |
| [003](../../specs/003-computed-dimensions/evidence.md) | 搜索式 CASE 维度 | 8 |
| [004](../../specs/004-scalar-dimensions/evidence.md) | UPPER、LOWER、COALESCE | 7 |
| [005](../../specs/005-arithmetic-dimensions/evidence.md) | 每步检查溢出的 int64 算术维度 | 7 |

005 收尾时 75 项 Rust 测试、6 项 Python 测试、6 个切片的规格检查、fmt、严格 Clippy 和 rustdoc 通过。真实 HTTP 与 CLI 结果一致。生产只返回 schema 和调试计划，内存测试执行同一编译器生成的计划。三种 OLAP 执行与 Spark 能力下限仍待证明。

### 对照 [Rust 设计的能力矩阵](2026-12-11-semantic-layer-rust-design.md#32-强制能力矩阵)

| 基线 | 005 收尾时的覆盖与缺口 | 当时优先级 |
|---|---|---|
| S01、S09 | YAML 0.1、字段名称和输出 schema 已覆盖基础子集，元数据与往返仍缺 | P2 |
| S02、S10—S12、S16 | DDL、创建上下文、临时函数、持久化及生命周期延后 | P2 |
| S03、S08 | 单次来源 JOIN 和别名可用，子查询、CTE、UNION 与关系实例隔离仍缺 | P1 |
| S04、S07 | 计算维度、两层过滤、排序和 LIMIT 已覆盖基础子集，时间及更复杂谓词待补 | P1 |
| S05 | 仅列级 SUM、COUNT、COUNT DISTINCT 和 COUNT(*)，缺行表达式、更多聚合及聚合组合 | P0 |
| S06 | 全局、单维及多维可用，尚不能仅按维度分组 | P0 |
| S13—S15 | 深度预算、MEASURE 误用诊断与零扫描持续回归，模型依赖与循环检查随目录补齐 | 持续验证 |
| S17 | 仅 utf8、boolean、int64，优先解决 Decimal、平均值与除法，后续补时间及 schema 演进 | P0 |

## 005 复盘时的排序依据

1. 维度已有复用价值，度量仍只存列名。先把行级表达式 `price * quantity` 绑定到来源，再在查询粒度上计算 `SUM(price * quantity)`，最后才组合聚合结果。绑定时保存度量类型与可空性，输出层独立核对实际计划。聚合参数和各作用域共用底层规则，各自校验入口。
2. 005 的整数 `5 / 2` 得到 2。平均金额可能需要 2.5。先定义数值返回类型、精度、舍入与零分母，再交付平均值和比例。禁止用分组均值的简单平均或分组去重数的和代替全局结果。
3. 先证明一个真实后端的转换和执行，再扩大 SQL 覆盖。[历史探针](2026-12-11-semantic-layer-validation.md) 中 Doris 的整数除法、默认 NULL 排序需要改写，Druid 的大整数 Decimal 存在精度损失，近似去重需要检查实际算法。结论仅适用于当时的版本、配置与输入。数据已损失时本地补偿无法复原。

## M2 常用业务指标编译

| 顺序 | 目标与建议规模 | 可验证交付 |
|---|---|---|
| P0 · [006 measure-input-expressions](../../specs/006-measure-input-expressions/spec.md) | 聚合参数表达式，中 | SUM、COUNT 与精确 COUNT DISTINCT 复用行表达式，验证条件聚合、NULL 和两阶段溢出 |
| P0 · [007 typed-aggregates](../../specs/007-typed-aggregates/spec.md) | MIN/MAX，小至中 | 先支持 int64 表达式，统一聚合签名、空集和可空性，字符串排序另行验证 |
| P0 · [008 dimension-only-query](../../specs/008-dimension-only-query/spec.md) | 纯维度查询，小 | 显式 GROUP BY 支持单维和多维枚举、过滤、排序、空集。可独立提前，不依赖 Decimal |
| P0 · [009 decimal-semantics](../../specs/009-decimal-semantics/spec.md) | Decimal，大 | 先记录[类型表示决策](../../specs/009-decimal-semantics/decision.md)，再验证 catalog、Arrow 映射、SUM、精度、舍入、溢出和输出兼容性 |
| P0 · [010 average-measures](../../specs/010-average-measures/spec.md) | AVG，中 | 按输入类型定义返回类型、精度、NULL 及空集，验证不等大小分组的合并方式 |
| P0 · [011 composite-measures](../../specs/011-composite-measures/spec.md) | 多聚合组合，大 | 证明利润差值和加权价格按实际粒度计算，覆盖分母为零、重复聚合、嵌套和非法裸列 |

[011 本地验收](../../specs/011-composite-measures/evidence.md) 已记录执行结果和编译耗时样本。015 起 `SUM(price * quantity)` 支持 Decimal 单价。016 起聚合后除法支持 Decimal 分母。指标复用列入 018。Spark 复杂加权比例仍需运行对照，见[源码研究](../../metric_view_research.md)。

## M3 首个后端执行验证

| 顺序 | 目标与建议规模 | 可验证交付 |
|---|---|---|
| P0 · [012 backend-capabilities](../../specs/012-backend-capabilities/spec.md) | 能力判断，已通过[本地验收](../../specs/012-backend-capabilities/evidence.md) | 按版本、配置、操作数类型、精度、小数位、计算阶段和查询形状区分原生、等价改写、本地补偿、无法满足，单列未验证与已损失信息 |
| P0 · [013 doris-sql-emitter](../../specs/013-doris-sql-emitter/spec.md) | 生成 Doris SQL，已通过[本地验收](../../specs/013-doris-sql-emitter/evidence.md) | 从绑定计划生成参数化 SELECT、类型化参数与诊断，覆盖标识符、整数除法、NULL 排序与受检表达式 |
| P0 · [014 doris-execution-parity](../../specs/014-doris-execution-parity/spec.md) | Doris 执行差分，已[实测](../../specs/014-doris-execution-parity/evidence.md) | 同一模型和数据运行 DataFusion 与自动生成的 Doris SQL，核对值、类型、精度、NULL、粒度、排序与错误 |

012 区分行级计算、聚合和聚合后计算。例如行级整数除零报错，011 的聚合结果相除遇到零分母返回 NULL。能力判断要保留这种差异，并为 015—019 的类型和表达式扩展留出位置。

### 014 首个后端验收

选取当前已支持的整数加权单价、Decimal 求和与平均值、精确去重和 NULL 排序等用例。用同一模型和输入执行 DataFusion 计划及自动生成的 Doris SQL，记录版本、配置、逐项结果和差异。手写 SQL 只用于定位问题。不能保证等价的路径须给出诊断并保留未通过项。接入执行时同步验证超时、取消和资源预算。远端部署与外部写入单独授权。

## M3.5 核心业务语义增强

014 之后优先解决实际金额和比率计算，再引入度量复用与结果过滤。015—019 每个切片同步补充类型合同、DataFusion 执行测试和 Doris 差分用例。以下表达式为计划验收场景，具体语法和精度规则由各切片确定。

| 顺序 | 目标 | 可验证交付 |
|---|---|---|
| P0 · [015 decimal-arithmetic](../../specs/015-decimal-arithmetic/spec.md) | Decimal 行级加减乘，已[验收](../../specs/015-decimal-arithmetic/evidence.md) | 支持 Decimal 单价乘整数数量、金额乘小数税率和折后金额。明确整数提升、结果精度、小数位、中间溢出及后续 SUM 的范围 |
| P0 · [016 decimal-ratios](../../specs/016-decimal-ratios/spec.md) | Decimal 分母与比例，已[验收](../../specs/016-decimal-ratios/evidence.md) | 支持 `(SUM(amount) - SUM(cost)) / SUM(amount)`。按查询粒度重算，商为可空 `decimal(38,6)` |
| P0 · [017 aggregate-scalar-expressions](../../specs/017-aggregate-scalar-expressions/spec.md) | 聚合后常量与标量表达式，已[验收](../../specs/017-aggregate-scalar-expressions/evidence.md) | 支持单位换算、百分比、外层 ROUND、COALESCE 和 CASE。验证常量定型、条件分支、空集和舍入顺序 |
| P0 · [018 derived-measures](../../specs/018-derived-measures/spec.md) | 同一模型内的度量互引，已[验收](../../specs/018-derived-measures/evidence.md) | 支持从收入和成本派生利润，再从利润和收入派生毛利率。区分来源列和度量名称，验证依赖展开、循环检测、复用、深度及规模限制 |
| P1 · [019 measure-filtering](../../specs/019-measure-filtering/spec.md) | HAVING 度量过滤，已[验收](../../specs/019-measure-filtering/evidence.md) | WHERE 先过滤明细行，HAVING 按聚合及派生度量结果筛选分组，最后排序并应用 LIMIT。覆盖隐藏度量、别名作用域和 NULL 行为 |
| P0 · [020 business-metric-parity](../../specs/020-business-metric-parity/spec.md) | 业务模型综合验收，已[验收](../../specs/020-business-metric-parity/evidence.md) | 用下列电商和广告模型对照 DataFusion 与 Doris，记录每个指标的定义、输入、人工预期和两端实际结果 |

### 020 业务试点验收

| 模型 | 代表指标 | 重点检查 |
|---|---|---|
| 电商订单明细 | GMV、净销售额、支付订单数、支付用户数、客单价、毛利润、毛利率、ARPU、加权单价 | Decimal 单价乘销量、折扣和退款、同一订单多行、跨组重复用户、多层度量依赖 |
| 广告投放 | 展示量、点击量、CTR、CPC、CPM、转化率、投入产出比、CPA | 金额与计数混合运算、千次换算、零曝光或零转化、空值与舍入 |

每套模型都要覆盖全局、单维和多维查询。使用分组大小不等、跨组重复和空输入数据，验证全局比例按原始分子分母重算，去重计数按目标粒度重新去重。核对名称、类型、金额精度、NULL、错误与排序。试点所需指标须在两端得到符合人工预期的结果。无法等价执行的项记录原因、影响和待补路径，不能计入通过项。

## M4 复杂数据来源与时间语义

| 顺序 | 目标 | 可验证交付 |
|---|---|---|
| P1 · [021 sql-source-derived-tables](../../specs/021-sql-source-derived-tables/spec.md) | 来源子查询，已[验收](../../specs/021-sql-source-derived-tables/evidence.md) | 验证嵌套投影、别名遮蔽、可见列边界和 LEFT JOIN 补空前后的过滤 |
| P1 · [022 sql-source-cte](../../specs/022-sql-source-cte/spec.md) | 顶层非递归 CTE，已[验收](../../specs/022-sql-source-cte/evidence.md) | 验证依赖顺序、名称作用域、同表重复引用和展开预算 |
| P1 · [023 sql-source-union](../../specs/023-sql-source-union/spec.md) | 顶层 UNION，已[验收](../../specs/023-sql-source-union/evidence.md) | 验证关系实例隔离、输出类型对齐、保留重复行与整行去重 |
| P0 · [024 temporal-types](../../specs/024-temporal-types/spec.md) | Date、Timestamp 与时区，已[差分验收](../../specs/024-temporal-types/evidence.md) | UTC 微秒时间点按指定地区取日期，验证纽约跨日、夏令时跳时与回拨 |
| P0 · [025 time-grain](../../specs/025-time-grain/spec.md) | 时间分桶，已[差分验收](../../specs/025-time-grain/evidence.md) | 日、周、月、季度、年分组起点，覆盖跨年周、闰日和业务时区 |
| P0 · [026 temporal-filter](../../specs/026-temporal-filter/spec.md) | 时间过滤与日期函数，已[差分验收](../../specs/026-temporal-filter/evidence.md) | 验证时间范围端点、时区转换及过滤与分桶的一致性 |

024—026 按时间类型、分桶、过滤的顺序验证。

## M4.5 Doris 端到端查询

[026 验收](../../specs/026-temporal-filter/evidence.md) 已在固定构建的本机 Doris 上对照 81 例，含 13 个预期执行错误，37 例原始协议缺少非空标记。027 将只读执行隔离到 `metric-doris`，建库、授权和装载只在测试夹具中进行。`emit_doris` 生成差分候选，通用判断仍为 `Unverified`。028 通过 `BoundReader` 单独许可三个 `items` 计划。029 已复用这条路径提供 CLI 查询。

保留 `metric compile` 和 `POST /v1/compile` 的离线合同。新增查询路径先限定单个 Doris 数据源、整条查询下推、受限大小的完整结果。使用部署侧配置的只读连接和表权限，调用者不能传入连接凭据、自选物理地址或绕过编译器提交目标 SQL。先在本机隔离环境验收，远端部署和外部写入单独授权。

| 顺序 | 切片 | 可验证交付 |
|---|---|---|
| P0 · [027](../../specs/027-doris-readonly-execution/spec.md) | `doris-readonly-execution` 只读执行，已[本机验收](../../specs/027-doris-readonly-execution/evidence.md) | 复用 013 参数化候选与 014 结果校验，隔离驱动与编译器。在本机独立测试库完成从模型请求到整数、Decimal 结果的执行，校验配置、参数顺序、错误分类、超时和资源释放 |
| P0 · [028](../../specs/028-doris-execution-policy/spec.md) | `doris-execution-policy` 数据源绑定与执行许可，见[本机验证](../../specs/028-doris-execution-policy/evidence.md) | 将逻辑表绑定到受信物理表，核对实际构建、UTC 会话、schema、精度、可空性和明细粒度依据。按已验证的算子组合开放执行，未验证、漂移、越权和已损失数据均在业务查询提交前拒绝 |
| P0 · [029](../../specs/029-doris-query-cli/spec.md) | `doris-query-cli` 首个用户入口，已[本机验收](../../specs/029-doris-query-cli/evidence.md) | `metric query --source local` 复用四种输入，返回有序 schema、行和查询标识。实测整数、Decimal、NULL、退出码与脱敏错误，日期和 UTC 微秒已验证编码 |
| P0 · [030](../../specs/030-doris-query-api/spec.md) | `doris-query-api` HTTP 与执行控制，见[本机验收](../../specs/030-doris-query-api/evidence.md) | API 复用 CLI 执行服务，限制身份、数据源、并发、行数、字节和总时限。支持主动取消、断连清理和后端终态检查，拒绝可能截断的会话 |
| P0 · [031](../../specs/031-doris-business-e2e/spec.md) | `doris-business-e2e` 见[双入口验收](../../specs/031-doris-business-e2e/evidence.md) | 从真实 CLI 和 HTTP 运行 020 两套模型的 17 个指标及 026 时间场景，对照手算、DataFusion、Doris 与两个入口。验证故障恢复、连接复用、诊断脱敏和原编译入口零扫描 |

### 027 首个可运行场景

使用 [014 的 items 明细](../../specs/014-doris-execution-parity/plan.md)，从请求内模型编译全局加权单价、金额合计和去重人数。绑定参数执行后应分别得到 `8.5000`、`2.006`、`2`。过滤为空时两个金额结果为 NULL，人数为 0。另测连接失败、错误时区、溢出、结果类型漂移和超限。建表与装载只留在测试夹具，查询使用独立只读身份。027 仅在受控测试中执行候选，公共查询入口依赖 028。

### 进入 M6 的条件

两套模型可以通过 CLI 和 HTTP 从请求得到一致且完整的结果，包含全局、单维、多维、空集及时间区间。实际执行必须有对应的构建、设置、数据前提和查询形状证据。保留 [014 的受检算术、非空约束及原始协议对照](../../specs/014-doris-execution-parity/evidence.md)。未覆盖的形状继续标记 `Unverified`，不自动回退或降低精度。未经验证的查询、超时、取消和预算错误均能独立复现。

## M6 高级分析指标

每个切片同时交付语义合同、DataFusion 对照、Doris 执行及 CLI/HTTP 用例。复用 024—026 的业务时区与时间范围，区分计算需要读取的历史范围和用户最终可见的日期范围。

| 顺序 | 切片 | 业务验收 |
|---|---|---|
| P0 · [032](../../specs/032-period-comparison/spec.md) | 同比与环比，见[双入口验收](../../specs/032-period-comparison/evidence.md) | 按自然日、月对齐上期和同期 GMV，明确缺期、零基数、闰日和月末规则。只展示本期时仍能读取获准的对照期 |
| P0 · [033](../../specs/033-period-to-date/spec.md) | 月初至今与年初至今，见[双入口验收](../../specs/033-period-to-date/evidence.md) | 按业务日计算累计值，验证跨月、跨年和部分展示区间。累计转化率按累计分子分母重算 |
| P0 · [034](../../specs/034-rolling-window/spec.md) | 滚动窗口，见[双入口验收](../../specs/034-rolling-window/evidence.md) | 近 7 日和 30 日销售额及活跃用户，覆盖缺日、跨日重复用户和夏令时，窗口包含当日 |
| P1 · [035](../../specs/035-ranking-top-n/spec.md) | 排名与 Top N，见[双入口验收](../../specs/035-ranking-top-n/evidence.md) | 验证分区、并列、NULL、确定性排序及排名与过滤的先后关系 |
| P1 · [035a](../../specs/035a-architecture-refactor/spec.md) | 架构重构，见[走查与设计](../../specs/035a-architecture-refactor/plan.md) | 分离查询分类与规划，共享日期约束，按窗口输出位置校验排名 |
| P1 · [036](../../specs/036-fixed-grain-share/spec.md) | 固定粒度与占比，见[双入口验收](../../specs/036-fixed-grain-share/evidence.md) | 门店和区域共享过滤范围，验证分母、加权单价、精确去重及 NULL 区域回连 |
| P1 · [037](../../specs/037-semi-additive/spec.md) | 半可加指标与重聚合，见[双入口验收](../../specs/037-semi-additive/evidence.md) | 过滤后按实体选末日并汇总同日明细，验证库存与余额、分片状态合并及非法重聚合拒绝 |
| [037a](../../specs/037a-analysis-regression/spec.md) | C1—C3 分析语义 | 日粒度、跨区末日、FIXED 溢出 |
| [037b](../../specs/037b-model-validation/spec.md) | S2 模型校验 | 独立校验并复用绑定，保留错误顺序与零扫描 |
| [037c](../../specs/037c-explicit-permits/spec.md) | S1 显式许可 | 复用 037b，固定完整查询、参数与输出合同 |
| [037d](../../specs/037d-planner-lineage/spec.md) | S3、S4 规划与血缘 | 统一明细过滤和直接 SUM 判定，核对扫描来源 |
| [037e](../../specs/037e-query-lifecycle/spec.md) | S5 查询生命周期 | 独立验证登记、取消、工作结束和异常阻断 |
| [037f](../../specs/037f-compile-baseline/spec.md) | 编译性能基线 | 六类请求对照原提交，分测 CLI 与 HTTP |

**进入 M7 的条件**为订单、广告及库存样本可在两个入口复现，时间边界、过滤作用域、计算粒度和执行限制都有可回归的例子。预聚合自动匹配优化单独评估。

## M7 指标资产管理与服务治理

沿用 M4.5 的只读执行和访问控制，逐步从请求内定义过渡到按已发布模型版本查询，保留原离线编译能力。[M7 整体设计](2026-12-15-m7-asset-governance-design/README.md) 列出 038—042 的评审决策和验收场景。已交付的接口以各切片合同为准。

| 顺序 | 切片 | 可验证交付 |
|---|---|---|
| P0 · [038](../../specs/038-model-catalog/spec.md) | 模型目录与不可变版本，见[本机验收](../../specs/038-model-catalog/evidence.md) | 保存定义、逻辑来源快照和创建上下文，按版本读取，重启可复现，验证并发修改冲突与基础访问权限 |
| P0 · [039](../../specs/039-lineage-check/spec.md) | 血缘与变更检查，见[本机验收](../../specs/039-lineage-check/evidence.md) | 从列、维度、基础及派生度量追踪跨模型依赖，检查环、破坏性 schema 变更及受影响查询 |
| P0 · [040](../../specs/040-managed-publications/spec.md) | 发布、回滚与版本查询，见[本机验收](../../specs/040-managed-publications/evidence.md) | 发布前编译并校验 Doris 绑定，查询固定模型与绑定版本，回滚不改变在途查询，记录操作者和版本变化 |
| P0 · [041](../../specs/041-service-governance/spec.md) | 权限、审计与服务治理，见[本机验收](../../specs/041-service-governance/evidence.md) | 细化模型、数据源和操作权限，统一查询状态、取消、配额、可观测性和脱敏审计，验证租户隔离与失败恢复 |
| P1 · [042](../../specs/042-asset-lifecycle/spec.md) | DDL 与资产生命周期，见[本机验收](../../specs/042-asset-lifecycle/evidence.md) | 将创建、查看、修改和退役映射到统一目录与权限规则，验证定义往返、依赖保护和跨版本迁移 |

**整体验收**要求同一业务模型能在 Doris 上完成创建、验证、发布、按版本查询、审计和回滚。另验证业务模型差分、进程停机、备份恢复与交付包。

## M8 容器化交付

043 已实测隔离 Linux 容器内的 systemd 部署与小规模恢复。M8 将后端、客户端、PostgreSQL 和 Doris 分开管理。首个部署目标为单受管进程，保留固定 Doris 构建和许可范围。引入外部地址和监听权限前须明确网络信任边界。

| 优先级 | 切片 | 交付与验收 |
|---|---|---|
| P0 | [044 服务端与 CLI 拆分](../../specs/044-server-client-split/spec.md) | `metric` 面向人和 Agent，进程内调用 Rust SDK `metric-client`，经回环 HTTP 访问独立的 `metric-server`，移除 CLI 启动服务和直连能力 |
| P0 | [045 服务配置与数据库网络连接](../../specs/045-database-network/spec.md) | 服务端显式启用隔离私网数据库，启动时固定 IPv4，支持密码文件，核对历史绑定与配置错误脱敏。HTTP 仍限回环 |
| P0 | [046 远程 API、TLS 与访问安全](../../specs/046-remote-api-tls/spec.md) | 双向 TLS 1.3 保护全部远程路由，保留业务 Bearer 授权，验证错误身份、明文拒绝和跨容器访问，默认维持回环 |
| P0 | [047 OCI 镜像与 Docker Compose](../../specs/047-oci-compose/spec.md) | Linux amd64 非 root 后端、独立 CLI 包、外置数据库与密钥，见[受管查询、重建与镜像回退实测](../../specs/047-oci-compose/evidence.md) |
| P0 | [047a 交互式 SQL 控制台](../../specs/047a-sql-console/spec.md) | 终端进入会话、发现已发布模型、直接输入语义 SQL、表格回显、连续查询和取消。保留脚本 JSON 和现有授权边界，临时 SQL 单独授权 |
| P0 | [047b 动态执行许可](../../specs/047b-dynamic-sql-policy/spec.md) | 按身份启用，在受管临时查询中按能力检查单表分组、过滤、度量与排序 |
| P0 | 048 健康检查、停机与可观测性 | 区分存活、编译就绪和业务探针，验证摘流、请求排空、资源指标与告警 |
| P0 | 049 容量与长稳 | 在目标资源限制下实测业务分布、峰值、过载与至少 24 小时持续负载，核对审计和资源趋势 |
| P0 | 050 重建与灾备 | 从独立备份恢复目录与明细，核对数据水位、权限和撤销记录，按业务 RTO、RPO 验收 |
| P1 | 051 多架构与跨平台交付 | 对目标 CPU 架构分别构建与验证镜像，在 Linux、macOS 和 Windows 验证客户端包 |

并行跟踪 [043 依赖审查](../../specs/043-doris-service-acceptance/evidence.md)。保持严格 RustSec 审查和原语义回归要求。容器上线前还需在目标宿主环境验证内核、容器运行时、资源限制、持久存储与网络。M8 不自动批准生产上线，也不启动 M5。

## M9 统一元数据目录

[整体设计与五项 ADR](2026-12-16-m9-unified-catalog/README.md) 已落实 [052 目录领域模型](../../specs/052-catalog-domain/spec.md)、[053 持久注册及格式 4 迁移](../../specs/053-catalog-registry/evidence.md)、[054 Doris 只读元数据采集](../../specs/054-doris-metadata-discovery/evidence.md)、[055 物理表与指标模型统一发现](../../specs/055-unified-discovery/evidence.md) 和 [056 会话命名空间与名称解析](../../specs/056-catalog-name-resolution/evidence.md)。模型可引用固定表版本并离线编译。下一步为 057 `dynamic-source-binding`，实施前单独评审 Doris 执行许可、数据前提与拒绝案例。外部适配器仍按独立规格评审。

| 切片 | 验收目标 |
|---|---|
| 052—055 统一目录 | 迁移既有资产，注册 Doris 表，用同一入口按授权发现表和指标模型 |
| 056—058 目录驱动的建模和执行 | 新增受支持的表无需修改代码。验证分级名称、绑定隔离、变更影响与历史回滚 |
| 059—062 外部集成 | 按企业需求只读接入 Gravitino 或 Unity Catalog，单独评估语义交换 |
| 063 目录验收 | 验证独立安装、升级恢复、授权、规模与已选适配器，保留 M8 生产验收缺口 |

## M5 多后端执行与一致性

搁置 Druid、PrestoDB 适配和跨引擎本地补偿。等有实际用户、目标引擎、数据前提与业务验收用例后再决定是否立项、优先级和切片编号。完成 M7 不触发自动排期。

## 持续验证

- 按 [SDD 流程](../engineering/sdd.md) 先给出合同与失败用例，再记录解析、规划和真实计划结果。每次变更复核入口一致性、作用域、预算、零扫描和错误路径。
- 逐切片维护 Spark 参考样例、Rust 结果与未验证差异。分开记录本地门禁、远端 CI 和真实后端验证。
- 计算基座变化时复查依赖树和独立审计。[001 记录](../../specs/001-semantic-compile/dependencies.md) 的三项传递依赖停维风险仍在。
