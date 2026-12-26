# 011 多聚合组合度量

状态为 `implemented`。H1101—H1107 已通过[本地验收](evidence.md)。按[路线图](../../docs/plans/2026-12-13-semantic-compile-roadmap.md)继续 S05。在一个度量内用多个聚合计算利润、价差、加权单价和每单金额。见[完整请求](../../crates/metric-cli/tests/fixtures/composite_measures.json)及[精度决策](decision.md)。

## 合同

表名和 SQL 来源的 `measures[].expr` 允许用括号和二元 `+ - * /` 组合 [007](../007-typed-aggregates/spec.md) 的聚合结果，包括 COUNT(*)、精确 COUNT DISTINCT 和 AVG。优先级与结合性沿用 PG。每个聚合参数独立按 [006](../006-measure-input-expressions/spec.md) 绑定到来源输出。[017](../017-aggregate-scalar-expressions/spec.md) 扩展数字常量、ROUND、COALESCE 和搜索式 CASE。[018](../018-derived-measures/spec.md) 支持聚合外显式引用度量。禁止裸列、无聚合度量、循环引用、聚合嵌套和窗口。

先执行来源、定义及消费过滤，按实际 GROUP BY 或全局粒度对原始行聚合，再计算组合表达式。每个聚合独立忽略 NULL，COUNT(*) 仍统计所有行。同一查询对相同聚合只规划一次。消费层仍以 `MEASURE(name) AS alias` 引用，保持排序、LIMIT、API 与 CLI 传输、能力标识和生产零扫描。

| 运算 | 输入 | 输出 |
|---|---|---|
| `+ - *` | 两个 int64 | 逐步检查溢出的 int64 |
| `+ -` | 两个小数位相同的 Decimal | `decimal(min(38,max(p1,p2)+1),s)`，检查最终精度 |
| `/` | int64 或 Decimal 分子，int64 分母 | 可空 Decimal，按分子套用 [010 AVG](../010-average-measures/spec.md) 精度规则，最近值舍入，中点远离零 |

任一操作数 NULL 时结果 NULL。加减乘的可空性取两侧并集。组合除法的分母为零时返回 NULL。各聚合保留原有输出范围，行级整数除法仍向零截断，除零和溢出在执行时报告。全局空集各叶子遵循原规则，分组空集无行。[015](../015-decimal-arithmetic/spec.md) 扩展行级 Decimal 加减乘，[016](../016-decimal-ratios/spec.md) 扩展聚合后 Decimal 分母。

定义中不支持的形状返回 `UNSUPPORTED_SYNTAX`，不兼容的操作数返回 `TYPE_ERROR`，聚合内的未知列返回 `UNKNOWN_FIELD`。阶段 `definition`，路径 `/metric_view/definition/measures/{索引}/expr`。仍校验未选字段，整棵表达式沿用 16 KiB 和 64 层预算。消费查询直接写组合表达式仍拒绝。语义错误 HTTP 422，CLI 退出 2。

## 验收

`items(bucket,price,quantity,cost)` 均为 int64。两组有效记录分别是 `(1,10,1,4)`、`(1,20,2,9)` 和 `(2,5,7,10)`。利润为 `SUM(price * quantity) - SUM(cost)`，加权单价为 `SUM(price * quantity) / SUM(quantity)`。

| ID | 可观察结果 |
|---|---|
| H1101 | 两类来源的分组利润为 37、25，加权单价为 16.6667、5.0000。全局利润 62，加权单价 8.5000。验证过滤、排序、LIMIT 和输出类型。 |
| H1102 | 分母正负抵消、全 NULL、全局空集和分组空集符合合同。区分 COUNT(*) 和 COUNT(expr)，验证加减乘的优先级、括号及非空计数。 |
| H1103 | 重复聚合与重复输出复用同一聚合节点，LEFT JOIN 生产零扫描，精确去重分母按查询粒度计算。 |
| H1104 | 整数极值和正负中点的商不经浮点。Decimal 加减和除以计数保留精度，检查 38 位越界。 |
| H1105 | 验证行级、聚合及组合阶段的溢出和行级除零，未选表达式不求值。 |
| H1106 | 拒绝嵌套、裸列、循环引用、错型、未知字段、消费层组合和超预算表达式，核对错误码、阶段和路径。 |
| H1107 | Router 与四种 CLI 输入的成功响应和错误一致。 |
