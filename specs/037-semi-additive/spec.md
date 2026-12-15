# 037 半可加指标与重聚合

状态为 `implemented`。见[验收记录](evidence.md)、[自动 SQL 与结果](results.txt)和[双入口实测](results.jsonl)。

[037a](../037a-analysis-regression/spec.md) 明确日粒度限原始 DATE、时间戳转业务日期或在它们上连续按日截断。内层含更粗分桶或无法确定粒度的表达式仍拒绝。

库存与余额在同一天可以跨实体相加，跨日期累计会重复计算存量。消费 SELECT 支持带显式别名的 `CLOSING_SUM(度量, 实体维度, 日期维度)`。三个参数均为公开标识符，可带当前关系限定名。

```sql
SELECT region, CLOSING_SUM(stock, warehouse, snapshot_day) AS units,
       CLOSING_SUM(balance, warehouse, snapshot_day) AS amount
FROM inventory_metrics
WHERE snapshot_day >= DATE '2024-02-28' AND snapshot_day < DATE '2024-03-03'
GROUP BY region ORDER BY region
```

模型过滤和 WHERE 先作用于快照明细。每个输出分组内，每个实体独立取最后一个有记录的业务日，保留该日所有明细。日期为 NULL 的记录不参与，实体在范围内没有快照则不贡献值，不向范围外回溯。最后一天的数值为 NULL 时不回填旧值。对选中明细执行原有受检 SUM，忽略 NULL，结果类型不变。全 NULL 或全局空集返回 NULL，分组空集无行。排序和 LIMIT 最后执行。

首版要求表名来源、非空 int64 实体原列、日粒度 date 维度、直接 int64 或 Decimal SUM。支持无分组、按实体或其他公开维度分组。所有度量共享相同实体和日期。禁止 HAVING、混用普通或其他分析度量、用 AVG 或 COUNT DISTINCT 结果重聚合。非法形状和位置报 `INVALID_MEASURE`，非法组合报 `INVALID_QUERY`，阶段 `query_bind`，路径 `/query`。名称错误沿用公开作用域。请求与响应结构不变。只增加 `inventory_snapshots` 的固定只读计划。通用推送仍为 `Unverified`。

- H3701 手算、独立分片合并状态与 DataFusion 对照，包含闰日、缺日、同日多行、过滤、NULL、空集。
- H3702 HTTP 和 CLI 校验别名、限定名、输出类型与错误合同。
- H3703 核对 Doris 自动 SQL、窗口血缘、参数顺序、明细丢失拒绝。
- H3704 本机 Doris 严格差分，核对行序、类型、值和协议差异。
- H3705 通过 CLI 与 HTTP 查询同一组许可计划，拒绝未许可区间。
