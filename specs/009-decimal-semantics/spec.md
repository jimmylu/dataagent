# 009 固定精度 Decimal

状态为 `implemented`。H901—H907 已通过[本地验收](evidence.md)。按[迭代计划](../../docs/plans/2026-12-13-semantic-compile-roadmap.md)扩展 S17。指标作者可以按精确金额过滤、分组、取极值、汇总和显式舍入。详见[类型表示决策](decision.md)。

## 合同

两类来源的 catalog 和输出 schema 接受小写 `decimal(p,s)`。参数是无前导零、无符号、无空白的十进制整数，`1 ≤ p ≤ 38`、`0 ≤ s ≤ p`。映射 Arrow Decimal128(p,s)。引用表中非法标签为 `UNSUPPORTED_TYPE/catalog`，路径 `/catalog/tables/{表索引}/columns/{列索引}/type`。未引用表仍跳过。提供器 schema 须完全一致。

公开维度可原样投影、分组、排序。JOIN 键、CASE 结果和 COALESCE 参数要求类型一致，包括 p 和 s，裸 NULL 按已有规则定型。来源 WHERE、定义 filter、WHEN 和消费 WHERE 允许 Decimal 列与正负整数或普通定点数字比较，数字可位于任一侧。只接受可精确表示的值，允许补零或去掉多余的尾零。拒绝指数、字符串、超精度和需要舍入的值。定义中报 `TYPE_ERROR/definition`，消费条件报 `TYPE_ERROR/plan`，路径沿用 001。

| 输入是 decimal(p,s) | 结果 |
|---|---|
| `ROUND(expr,k)` | `decimal(p,k)`，沿用输入可空性。k 为 0 至 s 的整数字面量。按最近值舍入，中点远离零，NULL 传递。可用于维度、CASE 结果和聚合参数。 |
| `SUM(expr)` | 可空 `decimal(min(p+10,38),s)`，精确累加后检查范围，执行时溢出报错。 |
| `MIN(expr)`、`MAX(expr)` | 可空 `decimal(p,s)`，按数值比较。 |
| `COUNT(expr)`、`COUNT(DISTINCT expr)` | 非空 int64，忽略 NULL，按需精确去重。 |

SUM、MIN、MAX 忽略 NULL，全 NULL 或全局空集返回 NULL。分组空集无行。ROUND 输入或位数越界报 `TYPE_ERROR`，错误形状报 `UNSUPPORTED_SYNTAX`。未选字段仍校验。保持 int64 原有语义、生产零扫描、API 和 CLI 传输及能力标识。[010 AVG](../010-average-measures/spec.md) 扩展平均值度量。[011](../011-composite-measures/spec.md) 支持聚合后的同小数位 Decimal 加减和以 int64 作分母的除法。暂不接受行级 Decimal 算术、浮点、隐式混型、通用 CAST 和自由定型的小数字面量。

## 验收

使用表 `payments(amount decimal(22,3)?)`，金额为 `9007199254740993.125` 两次、`-1.250` 和 NULL。表名来源或 `SELECT amount AS net FROM payments`，按来源输出名定义度量。消费查询示例见[请求夹具](../../crates/metric-cli/tests/fixtures/decimal_semantics.json)。

| ID | 可观察结果 |
|---|---|
| H901 | 精度边界、原 001 的 `decimal(38,9)`、Arrow schema 往返和提供器不匹配均有明确结果。非法标签附准确 catalog 路径。 |
| H902 | 两类来源汇总为 `18014398509481985.000`，输出 `decimal(32,3)`。极值为 `-1.250` 和 `9007199254740993.125`，计数 3、去重 2。验证 NULL 与空集。 |
| H903 | `ROUND(amount,2)` 对 ±1.245 得 ±1.25，±1.244 得 ±1.24，9.995 进位为 10.00。验证排序、合组、NULL 和逐行舍入后求和。 |
| H904 | 来源、定义、WHEN 和消费过滤以精确十进制比较，验证负数、反向比较、尾零、超出 int64 的系数及相邻值。 |
| H905 | 38 位正负边界抵消保持精确，全局与分组最终超界均执行失败。 |
| H906 | 非法舍入、混合类型、错误精度、隐式舍入和不支持的表达式均拒绝，核对错误码、阶段和路径。 |
| H907 | 生产编译零扫描，Router 与四种 CLI 输入对照 schema、计划、类型错误和 catalog 错误。 |
