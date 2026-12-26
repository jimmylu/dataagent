# 031 Doris 业务端到端验收

[037](../037-semi-additive/spec.md) 增加 `inventory_snapshots` 期末库存和余额的只读查询计划。

[036](../036-fixed-grain-share/spec.md) 增加 `store_lines` 固定粒度与占比计划。

[035](../035-ranking-top-n/spec.md) 增加 `store_sales` 分区及全局排名许可计划。

[034](../034-rolling-window/spec.md) 增加 `rolling_events` 的固定滚动查询。

[033](../033-period-to-date/spec.md) 新增 `activity_events` 的月初及年初至今查询计划。

状态为 `implemented`。见[验收记录](evidence.md)和[实测响应](results.jsonl)。

[032](../032-period-comparison/spec.md) 扩展了 `model` 的可选值，新增 `period_sales` 的四个同比与环比计划。

沿用 [028](../028-doris-execution-policy/spec.md) 的受信绑定、[029](../029-doris-query-cli/spec.md) 和 [030](../030-doris-query-api/spec.md) 的传输合同。部署方可在 `METRIC_DORIS_CONFIG` 增加 `model`，值为逻辑表名 `items`（缺省）、`order_lines`、`ad_events`、`calendar_events` 或 `temporal_events`。每个进程仅绑定一个模型和一张物理表。未知模型报 `SOURCE_CONFIGURATION`。请求不能指定许可、物理表或连接。

只增加 [020](../020-business-metric-parity/plan.md) 的 12 个计划和 [026](../026-temporal-filter/plan.md) 的 11 个计划。完整绑定计划含常量、排序和输出。保留列保真与明细前提。时间表使用 DATE 和存放 UTC 微秒的 DATETIME(6)，日期结果按 `YYYY-MM-DD` 计 10 字节。通用后端仍为 `Unverified`。不开放任意时间区间、时间戳输出、远端部署或自动回退。

- H3101 新模型按配置隔离，改变常量、缺失保真或跨模型请求在连接前拒绝。原 CLI 与 HTTP 编译同一业务请求得到相同计划，无数据库连接。
- H3102 精确绑定日期、UTC 微秒与纽约时区。日期按日历校验，拒绝非法日期及非零时间分量，预算不足无部分结果。
- H3103 两个真实入口逐项对照手算与 DataFusion 的 17 个指标，覆盖全局、单维、多维、两类空集和两个溢出。验证 11 个时间请求的边界、NULL、精度及顺序，错误只返回标识、阶段和类别。
- H3104 同一业务服务的连续成功查询可复用连接。每次独占并重新检查会话、构建和表，失效连接可替换，执行失败后释放并允许下一请求恢复，禁止重放业务语句。
