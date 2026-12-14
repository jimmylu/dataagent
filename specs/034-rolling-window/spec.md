# 034 按业务日滚动销售额和活跃用户

状态为 `implemented`。见[验收记录](evidence.md)、[自动 SQL 与结果](results.txt)和[双入口实测](results.jsonl)。

消费 SELECT 的 `ROLLING_7D(name)`、`ROLLING_30D(name)` 各接受一个公开度量，要求输出别名。支持单表直接 SUM 和 COUNT(DISTINCT expr)，可同时输出同类 `MEASURE(name)` 当日值。保留原类型、可空性与受检缩位。请求结构不变。

只按一个公开 DATE 日维度分组，允许时区转换及日分桶。WHERE 沿用 032 的日期等值和非空左闭右开区间。对每个有获准记录的展示日 D，窗口包含 D 和此前 6 或 29 个日历日。模型过滤同时约束展示日和历史明细。缺日不补行，NULL 日期不展示。SUM 忽略 NULL，全 NULL 返回 NULL。每个窗口内跨日精确去重，忽略 NULL，无用户返回 0。最后排序、截断。

不支持 HAVING、同期比较、MTD/YTD 混用、其他聚合、无界或回退早于 0001-01-01 的范围，报 `INVALID_QUERY/query_bind`，路径 `/query`。参数形状错误沿用 `INVALID_MEASURE`。通用后端保持 `Unverified`，执行只增加 `model=rolling_events` 固定许可计划。

- H3401 手算与 DataFusion 对照两个端点、缺日、跨日重复、同日多行、春秋夏令时、空集、全 NULL、历史过滤和输出 schema。
- H3402 HTTP 与 CLI 四种编译输入的成功与失败合同一致。
- H3403 自动 SQL 使用同一物理绑定，限制历史范围，追踪列血缘，拒绝近似去重和数据损失。
- H3404 临时 Doris 严格对照自动生成的 SQL、结果、类型和行序。
- H3405 真实 CLI 与 HTTP 执行许可计划，未授权区间在连接前拒绝。
