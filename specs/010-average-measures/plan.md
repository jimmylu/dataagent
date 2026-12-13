# 010 实施设计

1. 规格检查器的验收编号从三位扩展到三位及以上，先验证四位编号能匹配且漏项失败。更新 001、006、007、009 的合同，保留对未支持聚合的拒绝测试。
2. `metric-compiler/src/definition.rs` 在聚合签名处绑定 AVG，复用行表达式、形状和作用域校验，独立推导可空 Decimal 输出。`lib.rs` 保留实际计划和公开 schema 的核对。
3. 使用锁定版 DataFusion 的 Decimal256 AVG，先把输入精确转换到比原值多一位小数的 Decimal256。合并各分区的和与计数后，保留足够的小数位，最终由 Arrow 严格转换到 Decimal128。见[精度决策](decision.md)。
4. 在 `sql_source` 执行实际编译计划，用 Arrow 类型、整数系数和 NULL 对照人工预期。单独验证不等大小分区、正负半值、分组和全局查询。`metric-cli` 对照 Router、CLI 和本机 HTTP。
5. 运行 `python3 scripts/check.py`，更新产品范围、路线图和证据。无需新增依赖、公共接口或后端适配。
