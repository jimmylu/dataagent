# 001—005 复盘与后续迭代计划

2026-12-13，001—005 复盘基线为 `3335692`。本次在 011 本地验收后调整后续顺序。当前产品范围以 [PROJECT.md](../PROJECT.md) 为准，完成状态以 `specs/` 下的规格与证据为准。

## 迭代顺序

下一规划切片为 **026 时间过滤与日期函数**。后续新增语义逐项在 Doris 上回归，保留 [014 的受检算术、计数列非空约束及原始协议对照](../../specs/014-doris-execution-parity/evidence.md)。

| 阶段 | 切片 | 进度与交付目标 |
|---|---|---|
| M1 基础语义编译 | 001—005 | 已完成本地验收 |
| M2 常用业务指标编译 | 006—011 | 已完成本地验收，生产入口只编译 |
| M3 首个后端执行验证 | 012—014 | 单节点差分 13 例适配后通过，原始协议仍缺计数列非空标记 |
| M3.5 核心业务语义增强 | 015—020 | 电商和广告模型的 17 个指标已通过固定数据的本地与 Doris 差分验收 |
| M4 复杂数据来源与时间语义 | 021—026 | 补齐复杂 SQL 来源和按业务时间分析的能力 |
| M5 多后端执行与一致性 | 待拆分 | 扩展到 Druid、PrestoDB，验证补偿边界 |
| M6 高级分析指标 | 待拆分 | 支持跨时间、跨粒度的分析 |
| M7 指标资产管理与服务治理 | 待拆分 | 管理模型版本、依赖和服务生命周期 |

026 起均为规划，表中编号表示建议实施顺序，优先级表示业务重要性。每个切片启动时按实际依赖与验证结果复核范围。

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
| P0 · 026 temporal-filter | 时间过滤与日期函数 | 验证时间范围端点、时区转换及过滤与分桶的一致性 |

024—026 按时间类型、分桶、过滤的顺序验证。

## M5 多后端执行与一致性

复用 012 的能力判断和 020 的业务用例，依次验证 Druid、PrestoDB 的自动 SQL 生成和真实执行。PrestoDB 详细验证留到实际适配。按引擎版本、配置和数据编码核对金额、精确去重、NULL、时间与粒度。验证本地补偿所需的原始字段及读取成本。若金额精度或去重键已丢失，明确拒绝相应的精确指标。

## M6 高级分析指标

在时间语义和分组粒度明确后，验证同比、环比、年初至今和月初至今累计、滚动窗口、排名及固定粒度占比。对库存和账户余额等半可加指标，分别定义跨实体和跨时间的汇总方式。预聚合匹配与重聚合以原始明细结果为对照，覆盖加权平均和精确去重的限制。

## M7 指标资产管理与服务治理

建设持久化模型目录、版本管理、DDL、创建上下文、血缘与影响分析、权限和审计。沿用 018 的模型内依赖信息，补充跨模型依赖、变更和发布验证。统一管理查询取消、并发限制和资源预算，沿用 M3 开始的执行安全检查。

## 持续验证

- 按 [SDD 流程](../engineering/sdd.md) 先给出合同与失败用例，再记录解析、规划和真实计划结果。每次变更复核入口一致性、作用域、预算、零扫描和错误路径。
- 逐切片维护 Spark 参考样例、Rust 结果与未验证差异。分开记录本地门禁、远端 CI 和真实后端验证。
- 计算基座变化时复查依赖树和独立审计。[001 记录](../../specs/001-semantic-compile/dependencies.md) 的三项传递依赖停维风险仍在。
