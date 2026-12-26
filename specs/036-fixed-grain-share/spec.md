# 036 固定粒度与占比

状态为 `implemented`。见[验收记录](evidence.md)、[自动 SQL 与结果](results.txt)和[双入口实测](results.jsonl)。

消费 SELECT 支持 `FIXED(度量, 维度)` 和 `SHARE(度量, 维度)`，均须显式别名。前者按指定维度重新计算已定义的度量，保持度量的类型与可空性。后者限直接 Decimal SUM，以当前组结果除以同一度量的固定粒度结果，返回可空 `decimal(38,6)`，中点远离零，分母为零或任一值为 NULL 时返回 NULL。占比不乘 100。

```sql
SELECT region, store_id, MEASURE(gmv) AS sales,
       FIXED(gmv, region) AS regional_sales, SHARE(gmv, region) AS fraction,
       FIXED(weighted_price, region) AS regional_price,
       FIXED(buyers, region) AS regional_buyers
FROM line_metrics WHERE store_id < 90
GROUP BY region, store_id ORDER BY region, store_id
```

模型 filter 和 WHERE 同时约束两个粒度的明细。区域独立重算加权均价与精确去重。NULL 区域形成一组并与同组门店匹配。只输出实际存在的明细分组。ORDER BY 和 LIMIT 最后执行，截断不改变分母。

首版限定表名来源、一个固定维度、至少一个额外分组维度。固定维度必须是已分组的公开维度，允许关系限定名。可与普通度量同用。拒绝 HAVING、其他分析模式及不同固定维度混用。不合规组合报 `INVALID_QUERY/query_bind`，错误参数形状或度量位置报 `INVALID_MEASURE/query_bind`，路径 `/query`。名称解析沿用现有公开作用域。请求响应结构不变，执行仅增加 `model=store_lines` 的固定许可计划，通用判断保持 `Unverified`。

- H3601 手算与 DataFusion 对照门店份额、加权均价、去重、NULL、零分母、空集、过滤和截断。
- H3602 HTTP 与四种 CLI 编译入口核对类型、限定名、别名和拒绝合同。
- H3603 自动 SQL 同表双粒度聚合、NULL 安全连接、参数顺序、血缘与数据损失拒绝。按绑定位置恢复内连接左侧直接输出的非空分组键和两侧直接计数缺失的协议非空标记。逐行拒绝意外 NULL，保持对其他列、类型和列序的严格检查。
- H3604 本机临时 Doris 严格对照值、行序、协议和错误。
- H3605 CLI 和 HTTP 实际执行许可计划，未许可的筛选范围在连接前拒绝。
