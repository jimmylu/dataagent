# 023 实施与验证

1. 更新 002、012、013 和 022 合同，建立失败测试。沿用锁文件。将原顶层 UNION ALL 拒绝样例迁移为执行断言，保留消费和派生表拒绝。
2. `sql_source.rs` 复用 SELECT 白名单与 CTE 作用域，两个分支独立绑定和检查预算。使用 Arrow 字段顺序校验列类型和可空性，构造 DataFusion Union 与可选 Distinct。`lib.rs` 沿用 SQL 能力标识和按索引注入。
3. `backend/requirements.rs` 逐位置追踪两个输入，DISTINCT 需要所有列。`backend/emitter.rs` 按实际扫描顺序命名表，分支过滤留在分支内，合并后再计算度量。用两种策略检查数据损失。
4. [014 明细](../014-doris-execution-parity/plan.md) 中 `items` 取 `cost >= 0`，按 bucket 合计 price 得 30、5、-5。合并 [020](../020-business-metric-parity/plan.md) 的 `ad_events` 中 channel=1 的 views，键 1 加两次 100，键 2 加 0。ALL 得 230、5、-5，去重得 130、5、-5。额外投影 clicks 后，两条 100 的 clicks 分别为 6 和 4，去重仍得 230。两侧都过滤为空时无分组行。
5. 同表两侧各取 `cost >= 0` 的 bucket、amount，去重后分组金额应为 `3.011`、`NULL`、`-1.005`。跨表 ALL 后只取 `COUNT(*)`，4 条商品和 3 条广告应得 7。
6. 运行专项、HTTP 与 CLI、Doris Docker 差分和 `python3 scripts/check.py`。记录实际结果与未验证项。
