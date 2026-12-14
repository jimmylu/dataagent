# 006 聚合参数表达式

状态为 `implemented`。H601—H607 已通过[本地验收](evidence.md)。落实[迭代计划](../../docs/plans/2026-12-13-semantic-compile-roadmap.md)中的 S05 首步。指标作者可以直接定义 `SUM(price * quantity)`、条件计数和归一化后的精确去重。

## 合同

两类来源的 YAML `measures[].expr` 接受单个聚合或 [011 聚合结果组合](../011-composite-measures/spec.md)。`COUNT(*)` 保持原义。`SUM(expr)`、`COUNT(expr)`、`COUNT(DISTINCT expr)`、[007 MIN/MAX](../007-typed-aggregates/spec.md) 和 [010 AVG](../010-average-measures/spec.md) 的单个参数复用维度行表达式。先执行来源、定义过滤与消费 WHERE，再在查询粒度上聚合。

- 参数允许非限定来源输出列、[搜索式 CASE](../003-computed-dimensions/spec.md)、[标量函数](../004-scalar-dimensions/spec.md) 和[受检整数算术](../005-arithmetic-dimensions/spec.md)。沿用原有括号、字面量、函数签名、分支定型和 WHEN 限制。CASE 只能在参数顶层，单独字面量和裸 NULL 不作参数。
- SUM 接受 int64 和 [009 Decimal](../009-decimal-semantics/spec.md)，忽略 NULL，空集或全 NULL 返回 NULL。每行整数算术逐步检查 int64，SUM 以宽整数精确累加后检查最终输出范围。行级溢出、除零和最终越界在求值时报错。生产编译不扫描数据或执行表达式。
- 两种表达式计数接受 int64、utf8、boolean、Decimal、date 和 timestamp，包括[时间分桶](../025-time-grain/spec.md)的结果。先计算表达式，排除 NULL，再按需精确去重。FALSE 和空串参与计数。COUNT 系列均为非空 int64，空集为 0。分组空集无行。
- 聚合参数内禁止引用其他定义、嵌套聚合和 MEASURE。聚合外按 [018](../018-derived-measures/spec.md) 显式引用度量。禁止聚合外裸列、SUM DISTINCT、ALL、命名参数、FILTER、窗口及其他聚合。来源 SQL、定义 filter、维度、消费查询、传输结构和两种能力标识不变。

未选度量与不可达分支同样校验。HTTP 422，CLI 退出 2 写 stderr。路径 `/metric_view/definition/measures/{索引}/expr`。阶段 `definition`，不可见列为 `UNKNOWN_FIELD`，类型不符和数字越界为 `TYPE_ERROR`，白名单外形式为 `UNSUPPORTED_SYNTAX`，解析失败为 `SQL_PARSE_ERROR`。每个完整度量最多 16 KiB、AST 深度 64，含聚合根节点，超限为 `RESOURCE_LIMIT/request`。

## 验收

沿用 [002 的 LEFT JOIN 和输入数据](../002-sql-source/spec.md#验收) 及 [005 金额分组](../005-arithmetic-dimensions/spec.md#验收)。过滤后 `(net,area)` 为 `(10,east)`、`(20,west)`、`(7,NULL)`、`(5,NULL)`、`(NULL,west)`。

```yaml
measures:
  - name: doubled
    expr: SUM(net * 2)
  - name: large_orders
    expr: COUNT(CASE WHEN net >= 10 THEN net END)
  - name: regions
    expr: COUNT(DISTINCT UPPER(area))
```

```sql
SELECT bucket, MEASURE(doubled) AS doubled, MEASURE(large_orders) AS large_orders,
       MEASURE(regions) AS regions
FROM sales_metrics GROUP BY bucket ORDER BY bucket
```

| ID | 可观察结果 |
|---|---|
| H601 | 实际分组为 `[-1,null,0,1]`、`[0,24,0,0]`、`[1,20,1,1]`、`[2,40,1,1]`。四列均为 int64，仅 doubled 可空。生产编译和响应零扫描。 |
| H602 | 表名和单表投影执行双列乘积、CASE 条件求和、COALESCE 和算术。检验过滤顺序、公开维度、全局与空集。 |
| H603 | 归一化后去重，保留空串和 FALSE。分开核对 COUNT(*)、COUNT(expr)、COUNT(DISTINCT expr) 与全 NULL。 |
| H604 | 编译不求值。实际执行分别报告行溢出、除零和宽累加后回转溢出。 |
| H605 | 未用度量也拒绝错型、越界、隐藏列、聚合参数引用其他定义、非法调用和聚合嵌套，核对阶段及索引路径。 |
| H606 | 含聚合的深度和字节预算恰好达限成功，越界返回资源错误。覆盖算术链、函数和 CASE。 |
| H607 | Router 与 CLI 四种输入方式的计划、schema、成功与错误 JSON 一致。 |
