# 018 实施计划

1. 更新定义合同，增加 SQL 来源、CLI、后端和执行差分测试，记录旧实现拒绝合法引用的失败。
2. `definition` 建立模型内索引，AST 遍历记录引用和深度。按依赖顺序检查预算和绑定一次，保留声明索引。`definition/scalar` 在数值位置读取已绑定结果，`query` 在投影前核算输出。无新依赖。
3. 复用聚合提取、类型检查与后端血缘，不改写用户 SQL 文本。验证 CASE、别名、舍入、重复引用和错误。相同聚合共享，外层标量表达式允许重复计算。
4. 复用 [014 数据](../014-doris-execution-parity/plan.md)。收入为 `SUM(amount * quantity)`，成本为 `SUM(amount)`，利润为两者之差。分组利润依次为 2.006、NULL、1.005，百分比 39.98、NULL、NULL。全局利润 3.011，百分比 60.02。全局空集均为 NULL。引用 `too_many` 应报溢出。
5. 运行专项、真实 Doris 严格差分及 `python3 scripts/check.py`。本地 DataFusion 为执行基准，Doris 只验证改写候选。原生直通和生产补偿未开放，数据损失拒绝生成。
