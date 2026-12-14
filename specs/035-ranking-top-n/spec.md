# 035 排名与 Top N

状态为 `implemented`。见[验收记录](evidence.md)、[自动 SQL 与结果](results.txt)和[双入口实测](results.jsonl)。

消费 SELECT 新增一个带别名的排名列。`RANK()` 并列后跳号，`DENSE_RANK()` 连续编号，从 1 开始，输出非空 int64。`OVER` 可省略分区或指定一个分组维度，按一个 `MEASURE(name)` 排序。支持 ASC、DESC、NULLS FIRST/LAST，沿用外层排序默认值。相同度量值共享名次，NULL 互为并列。排序度量可以不单独投影。

```sql
SELECT region, store_id, MEASURE(gmv) AS sales,
       RANK() OVER (PARTITION BY region ORDER BY MEASURE(gmv) DESC NULLS LAST) AS place
FROM store_metrics WHERE store_id < 90
GROUP BY region, store_id
QUALIFY place <= 2
ORDER BY region, place
```

模型过滤和 WHERE 先筛明细，聚合后执行 HAVING，再对剩余组排名。可选的 `QUALIFY 排名别名 <= N` 是消费查询扩展，N 为 1 至 10000 的整数字面量，保留边界并列。最终 ORDER BY 自动在末尾追加缺少的分组维度升序且 NULL 最后。未写 ORDER BY 时先按分区、名次升序，再按分组维度。LIMIT 最后全局截断。

要求至少一个分组维度，只能与普通度量同用。分区未分组、非法窗口、多个排名、未指定别名和非法 Top N 报 `INVALID_QUERY/query_bind`，路径 `/query`。度量参数与位置错误沿用 `INVALID_MEASURE`。来源 SQL 禁用 QUALIFY。请求和响应结构不变。只增加 `model=store_sales` 固定执行许可，通用推送结论保持 `Unverified`。

- H3501 DataFusion 与手算对照分区、全局排名、并列跳号、NULL、空集、过滤顺序和确定性截断。
- H3502 HTTP 与四种 CLI 编译入口核对排名类型、别名、输入限制与错误。
- H3503 自动 SQL 复用聚合，跟踪分区和度量血缘，参数按层绑定，拒绝数据损失。
- H3504 临时 Doris 对照自动候选的值、顺序、协议、结果类型及空值。
- H3505 CLI 与 HTTP 执行相同许可计划，改变 N 在连接前拒绝。
