# 010 AVG 平均值度量

状态为 `implemented`。H1001—H1007 已通过[本地验收](evidence.md)。按[路线图](../../docs/plans/2026-12-13-semantic-compile-roadmap.md)扩展 S05 和 S17。指标作者可以按消费查询的实际分组求平均金额，并在汇总时按非空记录数加权。精度选择及与 Spark 的差异见[决策记录](decision.md)。

## 合同

两类来源的 `measures[].expr` 接受 `AVG(expr)`。参数遵循 [006 行表达式](../006-measure-input-expressions/spec.md)，允许 int64 或 [009 Decimal](../009-decimal-semantics/spec.md) 来源列、受检整数算术、顶层搜索式 CASE、COALESCE 和 Decimal ROUND。消费查询通过 `MEASURE(name) AS alias` 引用。传输、能力标识及生产零扫描约定不变。

| 输入 | 可空输出 | 示例 |
|---|---|---|
| int64 | `decimal(23,4)` | 2、0、0 得 0.6667 |
| `decimal(p,s)` | `decimal(p+d,s+d)`，`d = min(4,38-p)` | `decimal(22,3)` 得 `decimal(26,7)`，`decimal(38,9)` 保持原类型 |

先执行来源、定义和消费过滤，再逐行计算参数。每组忽略 NULL，合并分区时分别累加精确和与非空计数，最后相除并按输出小数位舍入到最近值，中点远离零。全 NULL 或全局空集返回 NULL，分组空集无行。输入即使非空，输出仍可空。参数中的溢出、除零在执行时报告。未选择的度量仍须绑定，不执行其计算。

沿用 [007 错误合同](../007-typed-aggregates/spec.md)。错型为 `TYPE_ERROR`，隐藏列为 `UNKNOWN_FIELD`，无效调用形状为 `UNSUPPORTED_SYNTAX`，阶段 `definition`，路径 `/metric_view/definition/measures/{索引}/expr`。HTTP 422，CLI 退出 2。拒绝 DISTINCT、ALL、星号、裸字面量、多个参数、聚合修饰、窗口、嵌套和消费层直接调用。保留表达式字节、深度限制。[011](../011-composite-measures/spec.md) 支持聚合后组合，浮点、后端执行和物化汇总表延后。

## 验收

| ID | 可观察结果 |
|---|---|
| H1001 | 表名与 SQL 来源对 int64 行表达式、条件和过滤求均值，验证非空输入、全 NULL、全局空集和能力标识。 |
| H1002 | 不等大小的分区分别含 10 和 0、0、0，另含 NULL。合并后均值 2.5000，分组验证非空计数、空组、排序和重新汇总。 |
| H1003 | int64 两端、超过浮点精确范围的相邻数、正负循环小数和中点均按整数系数比较。 |
| H1004 | Decimal 验证逐行 ROUND、保留整数位、38 位边界、宽累加及中点舍入。 |
| H1005 | LEFT JOIN 混合聚合及响应零扫描。选中受检算术错误时执行失败。 |
| H1006 | 未选字段也拒绝错型、未知列、非法形状和超预算输入，直接调用 AVG 在消费层拒绝。 |
| H1007 | [请求夹具](../../crates/metric-cli/tests/fixtures/average_measures.json) 在 Router 与四种 CLI 输入下返回一致的成功计划、schema 和错误。 |
