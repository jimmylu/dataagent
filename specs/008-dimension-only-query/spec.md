# 008 纯维度查询

状态为 `implemented`，见[本地验收](evidence.md)。按[迭代计划](../../docs/plans/2026-12-13-semantic-compile-roadmap.md)补齐 S06 的纯维度查询。调用方可以按地区或地区与金额分组枚举可用值，无需选择度量。

## 合同

沿用 [001](../001-semantic-compile/spec.md) 的请求、能力标识、定义和错误合同。表名和 SQL 来源的消费查询可仅选择一个或多个公开维度，必须显式 `GROUP BY`。按公开维度标识比较 SELECT 与 GROUP BY 的集合，允许顺序不同。相同维度可以用不同输出名重复投影，仍只分组一次。SELECT 至少输出一列。

来源过滤、定义过滤和消费 WHERE 均在分组之前。WHERE 可使用未选择的公开维度。每种维度值组合输出一行，重复的 NULL 键合为一组，空输入无行。输出按 SELECT 顺序保留名称、类型及可空性。ORDER BY 使用输出名，LIMIT 在排序后生效。未排序时不保证顺序。

定义仍须声明至少一个度量，所有定义均绑定。SELECT 与 [019 HAVING](../019-measure-filtering/spec.md) 均无需的度量不进入聚合计划，也不求值。生产编译不扫描数据。全局和带度量分组查询的语义不变。暂不开放明细查询、SELECT DISTINCT、序号分组和 GROUP BY ALL。

## 验收

表名来源复用 [001 数据](../001-semantic-compile/spec.md)。双表来源复用 [002 LEFT JOIN](../002-sql-source/spec.md#验收)，过滤后 `(area, net)` 为 `(east,10)`、`(west,20)`、`(NULL,7)`、`(NULL,5)`、`(west,NULL)`。公开 `region = UPPER(area)`、`bucket = COALESCE(net / 10, -1)`。

```sql
SELECT m.region AS market, m.bucket
FROM sales_metrics AS m
GROUP BY m.bucket, m.region
ORDER BY market, bucket
```

| ID | 可观察结果 |
|---|---|
| H801 | 001 原拒绝用例 `SELECT region FROM sales_metrics GROUP BY region` 得到 east、west、NULL 各一次。`region` 为可空 utf8。 |
| H802 | 双表示例依序得到 `["EAST",1]`、`["WEST",-1]`、`["WEST",2]`、`[null,0]`。market 可空 utf8，bucket 非空 int64。计划仅有两个分组键，生产响应零扫描。 |
| H803 | 过滤未选择维度、重复投影、输出别名排序、NULL 顺序、LIMIT 和空集均按合同执行。未选的除零度量不求值。 |
| H804 | 空投影、缺少分组、维度集合不等、输出重名、错误排序为 `INVALID_QUERY`。隐藏列和输出别名分组为 `UNKNOWN_FIELD`，裸度量为 `INVALID_MEASURE`，白名单外语法为 `UNSUPPORTED_SYNTAX`。均为 `query_bind`、`/query`。 |
| H805 | 空度量列表和未用的错误度量仍在 `definition` 阶段失败，分别定位 `measures` 和具体 `expr`。 |
| H806 | Router 与四种 CLI 输入对成功计划和错误返回相同 JSON。成功 HTTP 200、CLI 0，错误 HTTP 422、CLI 2。 |
