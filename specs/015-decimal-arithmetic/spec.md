# 015 Decimal 行级加减乘

状态为 `implemented`。见[验收记录](evidence.md)。两种来源的维度、聚合参数和其中已有的 CASE 结果、COALESCE 参数、ROUND 输入支持 Decimal 行算术。使用场景包括 `SUM(amount * quantity)`、`SUM(amount - cost)`、`SUM(amount * 0.85)`。沿用 [005](../005-arithmetic-dimensions/spec.md) 的优先级、预算和作用域。

至少一侧是 Decimal 表达式时，允许二元 `+ - *`。整数按 `decimal(19,0)` 提升。裸 NULL 沿用 int64 定型，任一侧 NULL 返回 NULL，可空性取并集。Decimal 一元正负号保留原类型。普通带小数点的字面量仅能直接与 Decimal 表达式运算，精度为去掉整数部分前导零后的总位数，至少 1，保留小数末尾零。禁止指数。其他整数表达式、比较、CASE 与 COALESCE 同型要求及聚合后组合规则不变。

加减取 `s=max(s1,s2)`，`p=min(38,max(p1-s1,p2-s2)+s+1)`。乘法取 `s=s1+s2`，`p=min(38,p1+p2)`。每步严格检查结果范围，只有显式 ROUND 可舍入。SUM 独立宽累加后检查 `decimal(min(38,p+10),s)`，其余聚合沿用原签名。未选字段仍绑定。小数位超过 38、非法数字、错型、Decimal 除法和取余均为 `TYPE_ERROR/definition`，沿用字段索引路径，HTTP 422，CLI 退出 2。数值溢出仅在执行时报告。传输、能力标识及生产零扫描不变。

## 验收

- H1501 两种来源验证整数数量、税率、折扣、异位加减、正负号、NULL、过滤和分组，核对整数系数与 schema。
- H1502 验证 38 位精确值、行中间溢出、SUM 最终越界和抵消、空集。
- H1503 拒绝非法混型、超精度、小数位越界、除法和取余，包含未选字段。
- H1504 能力报告区分行算术和 ROUND，Doris 候选使用类型化参数，保留未验证结论和零扫描。
- H1505 在 [014 数据](../014-doris-execution-parity/plan.md) 上差分验证自动 SQL 的金额、NULL 和越界错误。
- H1506 Router 与四种 CLI 输入的 schema、计划及错误一致。
