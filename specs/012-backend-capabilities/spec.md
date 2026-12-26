# 012 后端能力判断

[037](../037-semi-additive/spec.md) 增加 `Operation::ClosingDay`，在行阶段记录期末日期、实体及分组键的血缘。

[036](../036-fixed-grain-share/spec.md) 按聚合别名区分不同粒度的结果类型，记录固定键与两次扫描的血缘。

[035](../035-ranking-top-n/spec.md) 记录排名方式、排序方向、NULL 位置及分区和排序度量血缘。

[034](../034-rolling-window/spec.md) 追踪滚动范围连接、业务日回退及窗口内精确聚合的血缘。

[033](../033-period-to-date/spec.md) 增加 `RunningSum(TimeGrain)`，追踪聚合后的累计窗口、日期键和输入血缘。

[032](../032-period-comparison/spec.md) 增加聚合后 `PeriodShift`，保留每期扫描和日历对齐键的血缘。

[024](../024-temporal-types/spec.md) 的 `Operation::BusinessDate` 保留输入时间点、带目标时区的 `intermediate`、日期输出及 `PreserveNulls` 条件。

[025](../025-time-grain/spec.md) 的行级 `Operation::DateTrunc(TimeGrain)` 记录日历粒度、输入和结果类型、列血缘及 `PreserveNulls`。业务日期转换单独保留。

状态为 `implemented`。H1201—H1208 已通过[本地验收](evidence.md)。这是 [M3 路线图](../../docs/plans/2026-12-13-semantic-compile-roadmap.md) 的第一步，为 013 标出 Doris 原生与改写候选、证据缺口和已损失的信息。见[设计决策](decision.md)和[实施计划](plan.md)。

## 范围

[023](../023-sql-source-union/spec.md) 增加来源操作 `Operation::UnionAll` 与 `Operation::UnionDistinct`。按位置合并血缘，后者需要完整投影行保真。

首版在 `metric-compiler` 提供只读 Rust 评估接口，消费 001—011 编译出的同一份类型化计划。支持表名来源、受限 SELECT、一次 INNER 或 LEFT JOIN。首个目标是 Doris。Druid、PrestoDB 的远端操作均标为未验证，已知的源数据损失仍单独报告。

保留现有 HTTP、CLI、请求 JSON、结果 schema、错误、`capability_set` 和空 `diagnostics`。不引入连接配置、远端探测、SQL 生成、计划改写、执行或自动回退。013 生成 SQL，014 验证执行等价性。012 只给出判断依据和待验证条件。

## 输入

入口为 `CompiledQuery::assess_backend(&self, target: &BackendTarget) -> CapabilityReport`。只对成功编译的计划评估。编译失败仍按 [001 合同](../001-semantic-compile/spec.md) 返回原错误，不构造报告。一次调用只评估一个目标，所有输入由 Rust 调用方显式提供。

| 输入 | 语义 |
|---|---|
| 计划 | 已绑定的表、列、算子、类型、可空性、查询粒度与语义 profile。保留业务运算和计划节点之间的关联。 |
| 目标快照 | 引擎、实际构建号、影响该规则的会话设置。按规则精确匹配，缺项为未知。镜像标签不能替代构建号。 |
| 数据前提 | 以请求内 catalog 表和列索引定位，记录明细粒度是否保留、所需列是否保真、原始行能否无损读取。每项取已确认、已否定或未知。 |
| 策略 | `remote_only` 仅考虑远端。`allow_local` 额外考虑完整读取所需明细后在 DataFusion 计算，实际读取与预算审批留给执行层。 |

catalog 的逻辑 schema 不能证明底层存储保真。只检查查询依赖的表、列和粒度，包含 JOIN 键、过滤、分组和排序的间接依赖。[019 HAVING](../019-measure-filtering/spec.md) 依赖影响所有输出，过滤记为 `PostAggregate`。未使用度量仍按原合同校验，不参与能力判断。`COUNT(*)` 依赖行数与粒度，即使无需读取某一列的值也要检查。

`BackendTarget::new(engine, policy)` 默认不提供构建号和时区。`grain`、`readable` 按表索引，`columns` 按 `(表索引, 列索引)`，均从 0 开始。映射缺项为未知，`true` 确认保留或可读，`false` 确认丢失或不可读。`readable=false` 只阻断读取明细的本地路径。`approximate_distinct_only=true` 表示匹配的 Doris 快照仅能提供近似算法且没有已知精确改写。默认 `false` 不提供精确性证明。

## 输出与决策

`CapabilityReport` 包含目标快照、语义 profile、策略、查询结论和有序明细。每条明细提供位置、阶段、操作、输入及结果类型与可空性、所需条件、候选方式、证据来源与原因码。位置用计划节点路径、表达式位置和关联输出名定位，列回溯到 catalog 索引。重复聚合保留一条聚合判断，并关联所有依赖它的输出。

阶段至少区分来源与 JOIN、行级计算与过滤、分组与聚合、聚合后投影、排序及 LIMIT。按计划从输入到输出遍历，同层按输入和表达式顺序，重复评估顺序稳定。无匹配规则的节点也须出现。不得从调试文本推断能力。

`node_path` 从根节点向下记录每层输入的零基序号。`expression_path` 从所在节点的表达式序号开始，按业务操作数向下定位，分组键排在聚合之前。内部别名、扩精和缩位合并到对应业务操作。`inputs` 与 `result` 表示逻辑类型，`intermediate` 记录宽累加输入或组合计算的左侧中间类型。表扫描、JOIN、排序等没有单一标量输出的操作可省略 `result`。`rule` 对应[历史报告](../../validation/backends/report.json)中的 Doris 用例标识，`reasons` 在明细和查询两级保留。

| 候选方式 | 条件 |
|---|---|
| `native` | 目标可直接表达该操作。 |
| `rewrite` | 有具体等价改写规则，明细给出规则标识及成立条件。 |
| `local` | 需要保留所有必要明细，在本地按原计划计算。012 不拆分部分聚合。 |
| `unsupported` | 已知无法满足当前策略或输入已丢失必要信息。 |

候选方式允许为空。证据分 `unverified`、`probe_only` 和 `verified`。历史手写探针只能产生限定条件下的提示。`verified` 要有同构建、配置、类型、查询形状和适用范围的自动差分证据。012 不预置已验证的 Doris 规则。

查询结论按下列顺序归并，保留所有明细与独立原因。候选提示不能提升结论。

1. 必要的原始信息已确认丢失，返回 `data_loss`。两种策略均不可补偿。仅某个远端算法有损且原始行仍在时，继续评估其他路径。
2. 所有必要数据前提已确认，且每个远端操作及其组合都已验证时，全原生返回 `native`，包含改写返回 `rewrite`。
3. `allow_local` 下，若所有必要原始行均可无损读取，且读取与本地计算路径已验证，返回 `local`。不能提前执行会改变结果的过滤、去重、聚合、排序或 LIMIT。
4. 若每条策略允许的路径都有确定的阻断原因，返回 `unsupported`。若仍有路径仅缺证据、配置或绑定事实，返回 `unverified`。未知算子默认未验证。`remote_only` 不因存在本地候选而返回 `local`。

报告供后续适配器诊断，不能据此启动查询。`unverified` 可携带供 013 在隔离测试中生成候选 SQL 的提示。`data_loss`、`unsupported` 和 `unverified` 均不可计入后端通过项。

## 判断示例

以 [011 请求](../../crates/metric-cli/tests/fixtures/composite_measures.json) 为例。保持 SQL 来源和定义不变，查询按 `profit ASC LIMIT 1` 排序。目标匹配历史 Doris 快照，策略为 `remote_only`，原始数据保真。预期查询结论为 `unverified`。部分明细如下。

| 阶段与操作 | 关联输出 | 候选和证据 | 仍需证明 |
|---|---|---|---|
| 行级 `price * quantity` | profit、price | 无候选，`unverified` | 每步 int64 溢出报错且 NULL 传递 |
| 聚合 `SUM(price * quantity)` | profit、price | 无候选，`unverified` | 宽累加、最终越界、空集行为 |
| 聚合后销售额除以数量 | price | 无候选，`unverified` | 分母为零返回 NULL，结果为 `decimal(23,4)` |
| 可空利润升序，NULL 末尾 | profit | `rewrite`，`probe_only`，规则 `null_sort` | 显式空值键与 LIMIT 组合的执行结果 |

若已确认 `items.cost` 的原始值丢失，结论变为 `data_loss`。若改为只查单价，`filter: cost >= 0` 仍依赖成本，结论不变。去掉该过滤条件且只查单价后，成本不再影响结论。

## 验收

固定现有夹具的 PG 方言和 `SEMANTIC_PROFILE`。下表验证报告及原计划，具体输入与人工预期见[用例设计](plan.md)。已验证路径的归并用测试专用规则验证，禁止将模拟结果登记为 Doris 能力。

| ID | 可观察结果 |
|---|---|
| H1201 | 表名和 SQL 来源均可对同一计划重复评估。报告顺序、原计划、schema 和响应不变，所有源表扫描计数为 0。错误请求保留原 code、stage、path。 |
| H1202 | LEFT JOIN、三层过滤、纯维度分组、排序与 LIMIT 的实际依赖完整。未选度量和无关损失列不产生阻断。右表匹配失败导致的可空性可见。 |
| H1203 | 区分受检行级整数除法和聚合后定点比例，报告截断、除零、溢出及舍入差异。重复销售额只评估一次，关联利润和单价两个输出。 |
| H1204 | 区分 ROUND、SUM、AVG 的输入精度、输出精度、内部扩精及空集规则。覆盖 int64、`decimal(22,3)` 和 `decimal(38,38)`。 |
| H1205 | 精确匹配 Doris 构建与会话后才给出相应历史提示。升序 NULL 末尾与降序 NULL 开头分别判断。缺配置、不同构建、其他引擎或未知操作不继承肯定结论。 |
| H1206 | 精确去重、金额和行数分别验证原始键丢失、金额失真和明细粒度丢失。区分源数据损失、远端有损算法和未知存储。两种策略均不能恢复已丢失的数据。 |
| H1207 | 用测试规则逐项覆盖六种查询结论及混合路径。验证策略切换、证据缺口、已知阻断、无损读取前提、组合未验证和多原因保留。 |
| H1208 | 011 加权单价按分组和全局在内存执行结果不变。历史提示不能使整条查询通过。原 API 与 CLI 成功和错误合同回归通过。 |
