# 016 聚合后 Decimal 分母与比例

状态为 `implemented`，见[验收记录](evidence.md)。在 [011](../011-composite-measures/spec.md) 的两种来源和组合语法内，`measures[].expr` 的 `/` 允许 int64 或 Decimal 聚合结果除以任意合法 Decimal 聚合结果，包括组合子树。按实际查询粒度计算各叶子，再按表达式树求值。

Decimal 分母的每次除法输出可空 `decimal(38,6)`。以两侧已定型的值精确相除，只在该节点输出时舍入到最近值，中点远离零。分母为零或任一侧 NULL 返回 NULL。舍入后超过 32 个整数位在执行时报溢出。子表达式仍独立执行范围检查。整数分母遵循 011。行级 Decimal 除法仍拒绝。聚合外常量按 [017](../017-aggregate-scalar-expressions/spec.md) 绑定，度量互引按 [018](../018-derived-measures/spec.md) 绑定。API、CLI、能力标识及生产零扫描不变。

## 验收

- H1601 两类来源按组计算 `(SUM(amount) - SUM(cost)) / SUM(amount)`，验证全局重算、零、NULL、空集和聚合复用。
- H1602 验证 int64 分子、AVG 分母、异位小数、正负中点及相邻值、38 位系数、极小分母和执行溢出。
- H1603 能力报告保留聚合后 Ratio、两侧类型、结果、宽计算及条件，生成 Doris 定点候选，零扫描。
- H1604 自动候选在 014 数据上对照 DataFusion 和人工结果，核对类型、值、NULL、零及错误。
- H1605 Router 和四种 CLI 输入对照成功响应和行级除法错误。
