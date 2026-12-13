# 001—005 复盘与后续迭代计划

2026-12-13，基线为 `3335692`。本文记录排序依据和里程碑，当前产品范围以 [PROJECT.md](../PROJECT.md) 为准。每个切片启动时按实际依赖和验证结果复核范围，完成状态以 `specs/` 下的规格与证据为准。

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

| 基线 | 当前覆盖与缺口 | 优先级 |
|---|---|---|
| S01、S09 | YAML 0.1、字段名称和输出 schema 已覆盖基础子集，元数据与往返仍缺 | P2 |
| S02、S10—S12、S16 | DDL、创建上下文、临时函数、持久化及生命周期延后 | P2 |
| S03、S08 | 单次来源 JOIN 和别名可用，子查询、CTE、UNION 与关系实例隔离仍缺 | P1 |
| S04、S07 | 计算维度、两层过滤、排序和 LIMIT 已覆盖基础子集，时间及更复杂谓词待补 | P1 |
| S05 | 仅列级 SUM、COUNT、COUNT DISTINCT 和 COUNT(*)，缺行表达式、更多聚合及聚合组合 | P0 |
| S06 | 全局、单维及多维可用，尚不能仅按维度分组 | P0 |
| S13—S15 | 深度预算、MEASURE 误用诊断与零扫描持续回归，模型依赖与循环检查随目录补齐 | 持续验证 |
| S17 | 仅 utf8、boolean、int64，优先解决 Decimal、平均值与除法，后续补时间及 schema 演进 | P0 |

## 排序依据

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
| P0 · 011 composite-measures | 多聚合组合，大 | 证明利润差值和加权价格按实际粒度计算，覆盖分母为零、重复聚合、嵌套和非法裸列 |

006—008 作为可独立交付的阶段。009 前确定 Decimal 的公开合同，011 前后补编译性能基准并复核后端转换边界。Spark 已有聚合参数算术和纯维度查询参考用例，复杂加权比例仍需运行对照，见[源码研究](../../metric_view_research.md)。

## M3 首个后端执行验证

| 顺序 | 目标与建议规模 | 可验证交付 |
|---|---|---|
| P0 · 012 backend-capabilities | 能力判断，中 | 按版本、配置、类型和查询形状区分原生、等价改写、本地补偿、无法满足，单列未验证与已损失信息 |
| P0 · 013 doris-sql-emitter | 生成 Doris SQL，大 | 从绑定计划生成目标 SQL，覆盖标识符、整数除法、NULL 排序与受检表达式，无法证明等价时给出诊断 |
| P0 · 014 doris-execution-parity | Doris 执行差分，大 | 同一模型和数据运行 DataFusion 与自动生成的 Doris SQL，核对值、类型、精度、NULL、粒度、排序与错误 |

Doris 优先利用已有关系查询和精确金额探针。手写 SQL 作为定位差异的参考，验收使用自动生成的 SQL。远端部署与外部写入单独授权。

## M4 来源和多后端扩展

P1 从 015 `sql-source-derived-tables` 开始验证来源子查询、别名和作用域。随后分别评估 CTE 依赖、UNION 的关系实例、时间分桶及时区、Druid 的精度与执行配置。PrestoDB 详细验证留到实际适配。模型目录、生命周期和创建上下文按业务接入需求重新排序。

## 持续验证

- 按 [SDD 流程](../engineering/sdd.md) 先给出合同与失败用例，再记录解析、规划和真实计划结果。每次变更复核入口一致性、作用域、预算、零扫描和错误路径。
- 逐切片维护 Spark 参考样例、Rust 结果与未验证差异。分开记录本地门禁、远端 CI 和真实后端验证。
- 计算基座变化时复查依赖树和独立审计。[001 记录](../../specs/001-semantic-compile/dependencies.md) 的三项传递依赖停维风险仍在。
