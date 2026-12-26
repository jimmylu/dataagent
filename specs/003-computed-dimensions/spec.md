# 003 计算维度

状态为 `implemented`。H301—H308 已通过[本地验收](evidence.md)。本切片实现 S04 的搜索式 CASE，使指标作者可以一次定义金额分档，由消费查询按公开维度过滤和汇总。

## 合同增量

沿用 [001](../001-semantic-compile/spec.md) 和 [002](../002-sql-source/spec.md) 的请求、YAML 0.1、PG 方言、语义 profile、响应和错误结构。只扩展 `dimensions[].expr`。`capability_set` 仍按来源返回 `semantic_compile_v1` 或 `semantic_compile_sql_source_v1`。生产编译只生成 schema 和逻辑计划，不读取数据。

维度可以直接引用来源列，或使用 `CASE WHEN 谓词 THEN 结果 [WHEN 谓词 THEN 结果 ...] [ELSE 结果] END`。

- 条件沿用定义 filter 子集，允许列与同类型字面量比较、`IS [NOT] NULL`、`AND/OR/NOT` 和括号，包括 [026 时间过滤与日期函数](../026-temporal-filter/spec.md)。按书写顺序选第一个 TRUE，跳过 FALSE 和 UNKNOWN。命中 NULL 结果后停止。
- 结果允许非限定来源列、单引号字符串、int64 整数、布尔值或 NULL。所有有类型的结果必须严格同型，无隐式转换。NULL 采用该类型，缺省 ELSE 等价于返回 NULL。全 NULL 无法定型。
- 可空性沿用固定版本 DataFusion 对来源 schema 和 CASE 的推导。缺 ELSE 或 ELSE 可空时结果可空。可达的可空 THEN 也使结果可空，能证明返回列非空的保护条件如 `WHEN net IS NOT NULL THEN net ELSE 0` 产生非空输出。条件可空本身不使输出可空。
- 每个条件和结果只看表列或 SQL 投影列，按定义顺序校验全部维度及分支，包括未选维度和运行时不会命中的分支。消费层通过公开名使用维度，遵循原有分组和输出别名规则。
- THEN、ELSE 也允许 [004 标量函数](../004-scalar-dimensions/spec.md) 和 [005 整数算术](../005-arithmetic-dimensions/spec.md)。[009](../009-decimal-semantics/spec.md) 允许 Decimal 条件比较及同型 Decimal 结果。[024](../024-temporal-types/spec.md) 支持同型时间结果和业务日期转换。简单 CASE、嵌套 CASE、通用 CAST、其他函数、聚合和维度互引不在范围内。[006](../006-measure-input-expressions/spec.md) 允许在聚合参数顶层使用搜索式 CASE。后端下推和执行留待后续切片。

失败返回 HTTP 422 或 CLI 退出 2 并写 stderr。路径为 `/metric_view/definition/dimensions/{索引}/expr`，默认阶段 `definition`。解析失败或尾随内容为 `SQL_PARSE_ERROR`，语法超出子集为 `UNSUPPORTED_SYNTAX`，未知列为 `UNKNOWN_FIELD`，条件或结果类型冲突、全 NULL、非法数字为 `TYPE_ERROR`。解码后超过 16 KiB 或 AST 深度超过 64（含 CASE、括号、运算符与叶节点）为 `RESOURCE_LIMIT/request`。

## 验收

沿用 002 的双表 schema、七笔销售、三行客户、LEFT JOIN、来源 WHERE、定义 filter 和三个度量。替换维度及消费查询如下。

```yaml
dimensions:
  - name: amount_band
    expr: |
      CASE WHEN net IS NULL THEN 'unpriced'
           WHEN net >= 10 THEN 'high'
           ELSE 'low' END
```

```sql
SELECT amount_band, MEASURE(revenue) AS revenue, MEASURE(orders) AS orders
FROM sales_metrics GROUP BY amount_band ORDER BY amount_band
```

| ID | 可观察结果 |
|---|---|
| H301 | 内存执行示例依序得到 `["high",30,2]`、`["low",12,2]`、`["unpriced",NULL,1]`。输出依序为非空 utf8、可空 int64、非空 int64。 |
| H302 | 表名和单表 SQL 在重叠条件、UNKNOWN、消费 WHERE、别名排序和空集下结果一致。 |
| H303 | 执行整数、布尔与字符串分支，验证首个 NULL、缺省和显式 ELSE NULL、受保护列与左连接补空列的值和可空性。 |
| H304 | 条件和分支类型冲突、全 NULL、整数越界均定位到维度。验证 int64 下界。 |
| H305 | 未使用维度和不可达分支也拒绝隐藏列、其他定义字段和非法语法，消费层看不到内部列。 |
| H306 | 表达式恰好 16 KiB 或深度 64 可编译，越界一单位返回资源错误。 |
| H307 | 生产示例编译和生成响应后，两张表的扫描次数均为零。 |
| H308 | HTTP 与四种 CLI 输入路径的成功 schema、计划及未知字段和类型错误 JSON 一致，核对退出码和输出流。 |
