# 005 整数算术维度

状态为 `implemented`。H501—H507 已通过[本地验收](evidence.md)。延续 [S04](../../docs/plans/2026-12-11-semantic-layer-rust-design.md)，让指标作者按金额区间分组，消费查询复用公开的区间编号。

## 合同

两种来源的 YAML `dimensions[].expr` 顶层、搜索式 CASE 的 THEN 和 ELSE、COALESCE 参数可用 int64 算术。操作数支持非限定来源输出列、带符号整数、NULL、整数 COALESCE 和算术子表达式。支持括号、一元正负号、二元 `* / %` 和 `+ -`，按 PG 优先级，同级二元运算左结合。顶层仍不接受单独字面量。CASE 仍限顶层。

每步输出 int64，任一操作数为 NULL 时该步返回 NULL，裸 NULL 按 int64 定型。任一操作数可空时运算结果可空。除法向零截断，余数与被除数同号或为零，最小整数对 -1 取余为零。求值时除零、模零或任一步超出 int64 范围（含最小整数取负、除以 -1）均报错。编译只绑定和构造计划，不求值或扫描数据。

未使用的维度和不可达的分支也要绑定。错误定位 `/metric_view/definition/dimensions/{索引}/expr`，HTTP 422，CLI 退出 2 写 stderr。阶段 `definition`，错型、非整数或越界数字为 `TYPE_ERROR`，不可见列为 `UNKNOWN_FIELD`，白名单外形式为 `UNSUPPORTED_SYNTAX`，解析失败为 `SQL_PARSE_ERROR`。超过 16 KiB 或深度 64（括号、操作符和叶节点均计层）为 `RESOURCE_LIMIT/request`。

保持能力标识和传输合同。[006](../006-measure-input-expressions/spec.md) 扩展了度量的聚合参数。[009](../009-decimal-semantics/spec.md) 支持 Decimal 比较、舍入和聚合。行级算术仍限 int64，聚合后的运算见 [011](../011-composite-measures/spec.md)。不支持浮点、隐式转换、任意函数、后端 SQL 生成或生产执行。

## 验收

沿用 [002 输入数据](../002-sql-source/spec.md#验收) 及 LEFT JOIN 请求的来源、过滤和度量。过滤后 `net` 为 10、20、7、5、NULL。

```yaml
dimensions:
  - name: bucket
    expr: COALESCE(net / 10, -1)
```

```sql
SELECT bucket, MEASURE(revenue) AS revenue, MEASURE(orders) AS orders
FROM sales_metrics GROUP BY bucket ORDER BY bucket
```

| ID | 可观察结果 |
|---|---|
| H501 | 示例实际分组为 `[-1,null,1]`、`[0,12,2]`、`[1,10,1]`、`[2,20,1]`。三列均为 int64，仅 revenue 可空。生产计划和响应零扫描。 |
| H502 | 表名和单表 SQL 来源执行双列运算，按公开维度过滤、分组、按别名排序，能力标识不变。 |
| H503 | 执行验证优先级、结合性、括号、符号、负数除法和余数、CASE 与 COALESCE 组合及 NULL、可空性。 |
| H504 | int64 边界值精确。溢出、中间溢出、除零和模零能编译，执行报对应错误。 |
| H505 | 未使用维度也拒绝类型、数字、列名和语法错误。来源、filter、WHEN 和消费层保持限制。006 起度量参数只接受白名单内的整数运算。 |
| H506 | 上限处可编译，长链或字节数越界时错误分类和路径稳定。 |
| H507 | Router 与 CLI 四种输入方式的成功计划、schema 和失败 JSON 一致。 |
