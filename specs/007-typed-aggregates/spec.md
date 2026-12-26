# 007 类型化聚合与整数极值

状态为 `implemented`，见[本地验收](evidence.md)。按[迭代计划](../../docs/plans/2026-12-13-semantic-compile-roadmap.md)继续 S05。指标作者可以在同一查询中查看最低金额、最高金额、合计和订单数。

## 合同

两类来源的 `measures[].expr` 新增 `MIN(expr)`、`MAX(expr)`。聚合结果可按 [011](../011-composite-measures/spec.md) 组合，参数遵循 [006 行表达式](../006-measure-input-expressions/spec.md) 的作用域和类型规则。只绑定来源输出列。支持括号、整数算术、COALESCE 和参数顶层的搜索式 CASE。未使用的度量同样校验。名称按 PG 规则折叠。

| 聚合 | 输入 | 输出 | 全 NULL 或全局空集 |
|---|---|---|---|
| `MIN`、`MAX` | 单个 int64 或 Decimal 表达式 | 可空，类型同输入 | NULL |
| `SUM` | 单个 int64 或 Decimal 表达式 | 可空 int64 或 [009 扩精度 Decimal](../009-decimal-semantics/spec.md)，保留宽累加与最终范围检查 | NULL |
| `AVG` | 单个 int64 或 Decimal 表达式 | [010 可空 Decimal](../010-average-measures/spec.md)，按非空行数求均值 | NULL |
| `COUNT(expr)`、`COUNT(DISTINCT expr)` | 单个 int64、Decimal、utf8、boolean、[date 或 timestamp](../024-temporal-types/spec.md) 表达式 | 非空 int64 | 0 |
| `COUNT(*)` | 所有行 | 非空 int64 | 统计全部行，空集为 0 |

在来源、定义和消费过滤之后，按查询粒度求每行表达式的最小值或最大值，忽略 NULL。分组空集无行。极值保留有符号整数精度，参数中的溢出和除零在执行时报告。编译不扫描数据或求值。

MIN/MAX 和 AVG 不接受 DISTINCT、ALL、通配符、裸字面量、命名参数、多参数、聚合内排序、FILTER、窗口、嵌套聚合或定义互引。字符串排序和布尔极值延后。传输、能力标识及 MEASURE 引用规则保持不变。

定义错误为 HTTP 422、CLI 退出 2 写 stderr，路径 `/metric_view/definition/measures/{索引}/expr`。默认阶段 `definition`，类型不符或数字越界为 `TYPE_ERROR`，不可见列为 `UNKNOWN_FIELD`，调用形式不支持为 `UNSUPPORTED_SYNTAX`，解析失败为 `SQL_PARSE_ERROR`。完整表达式超过 16 KiB 或 AST 深度 64 为 `RESOURCE_LIMIT/request`。

## 验收

沿用 [002 输入和 LEFT JOIN](../002-sql-source/spec.md#验收) 以及 [005 分组](../005-arithmetic-dimensions/spec.md#验收)。过滤后金额为 10、20、7、5、NULL，`bucket` 为 `COALESCE(net / 10, -1)`。

```yaml
measures:
  - name: lowest
    expr: MIN(net)
  - name: highest
    expr: MAX(net)
  - name: revenue
    expr: SUM(net)
  - name: orders
    expr: COUNT(*)
  - name: priced
    expr: COUNT(net)
  - name: regions
    expr: COUNT(DISTINCT UPPER(area))
```

```sql
SELECT bucket, MEASURE(lowest) AS low, MEASURE(highest) AS high,
       MEASURE(revenue) AS total, MEASURE(orders) AS orders,
       MEASURE(priced) AS priced, MEASURE(regions) AS regions
FROM sales_metrics GROUP BY bucket ORDER BY bucket
```

| ID | 可观察结果 |
|---|---|
| H701 | 示例按序得到 `[-1,null,null,null,1,0,1]`、`[0,5,7,12,2,2,0]`、`[1,10,10,10,1,1,1]`、`[2,20,20,20,1,1,1]`。仅 low、high、total 可空。分组空集无行。生产响应零扫描。 |
| H702 | 表名和单表 SQL 均验证负数、混合 NULL、消费过滤、CASE、算术、COALESCE。即使参数非空，全局空集两个极值也返回 NULL。 |
| H703 | 精确保留 int64 两端值，列输入全 NULL 时两个极值为 NULL。 |
| H704 | 极值参数逐行求值，受检溢出及除零在执行时失败。 |
| H705 | 未选度量也拒绝错型、未知列、非法调用和嵌套，核对阶段及索引。消费 SQL 不直接接受极值聚合。 |
| H706 | MIN/MAX 表达式预算含根节点，深度与字节上限通过，超出拒绝。 |
| H707 | Router 与四种 CLI 输入的成功计划、schema、错误 JSON 一致。 |
