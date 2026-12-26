# 016 实施设计

1. 增加 CLI 夹具、内存表、报告和 Doris 差分测试。复现旧绑定拒绝 Decimal 分母，保留非法混型断言。
2. 在 `definition/composite` 增加独立的受检定点除法，复用聚合去重和投影阶段。沿用锁定的 Arrow i256，无新依赖。见[精度决策](decision.md)。
3. `backend/requirements` 识别业务操作数，`backend/emitter` 生成定点除法和 NULLIF。只读报告保持未验证，原始数据损失仍阻断候选。
4. 复用 [014 输入](../014-doris-execution-parity/plan.md)，验证分组金额与数量、零和空分母、舍入和越界。记录实际自动 SQL 和限制。运行 `python3 scripts/check.py`。
