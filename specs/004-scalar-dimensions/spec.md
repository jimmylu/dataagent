# 004 标量函数维度

状态为 `implemented`。H401—H407 已通过[本地验收](evidence.md)。按 [S04 及地区示例](../../docs/plans/2026-12-11-semantic-layer-rust-design.md) 扩展 [003 计算维度](../003-computed-dimensions/spec.md)，让同一地区的大小写变体合并，并给未匹配的销售行指定分组。

## 合同

只扩展 YAML `dimensions[].expr` 的顶层和搜索式 CASE 的 THEN、ELSE 结果。参数允许来源输出列、003 的字面量、NULL 及下列函数的组合。每个参数都要绑定，包括 COALESCE 中首个非空值后的参数和未使用的维度。保留原有非限定列作用域与 PG 标识符折叠，函数名也遵守该规则。

| 调用 | 类型和值 | 输出可空性 |
|---|---|---|
| `upper(value)`、`lower(value)` | 一个 utf8 参数，按锁定版 DataFusion 的 Unicode 大小写转换返回 utf8，NULL 传递，空串保留。单独的 NULL 参数按 utf8 定型。 | 沿用 DataFusion 保守的 nullable=true，非空输入也如此。 |
| `coalesce(first, second, ...)` | 至少两个参数，从左向右取首个非 NULL。支持 utf8、int64、boolean、[009 Decimal](../009-decimal-semantics/spec.md) 和 [024 date、timestamp](../024-temporal-types/spec.md)，所有有类型的参数必须同型，裸 NULL 按此类型定型。 | 全部参数可空时结果可空。 |
| `round(value,k)` | [009](../009-decimal-semantics/spec.md) 定义的 Decimal 舍入。 | 继承输入可空性。 |
| `date_trunc(unit,value)` | [025](../025-time-grain/spec.md) 按日、周、月、季度、年取起点，保留 date 或 timestamp 类型。 | 继承输入可空性。 |

不做隐式类型转换，不开放会话函数、任意 UDF、限定函数名、命名参数、通配符、ALL、DISTINCT、聚合修饰或窗口。CASE 保持顶层，WHEN 谓词与定义 filter 可使用 [026 日期函数](../026-temporal-filter/spec.md)。来源与消费 SQL 不能直接调用这些函数。COALESCE 可与 [005 整数算术](../005-arithmetic-dimensions/spec.md) 组合。[006](../006-measure-input-expressions/spec.md) 允许在聚合参数中使用这些标量函数。CAST 限 [024 业务日期转换](../024-temporal-types/spec.md)，可与分桶组合。语言区域配置和生产下推延后。调用方可按公开维度过滤、分组和排序。两种来源的能力标识、HTTP 和 CLI 传输合同、生产零扫描保持不变。

错误为 HTTP 422、CLI 退出 2 写 stderr，定位到 `/metric_view/definition/dimensions/{索引}/expr`。默认阶段 `definition`。函数或参数形式不支持、参数个数错误为 `UNSUPPORTED_SYNTAX`，不可见列为 `UNKNOWN_FIELD`，参数类型错误或 COALESCE 全为裸 NULL 为 `TYPE_ERROR`。保留 `SQL_PARSE_ERROR`。单个表达式超过 16 KiB 或 AST 深度超过 64 返回 `RESOURCE_LIMIT/request`，每层调用和叶节点各计一层。

## 验收

复用 [002 双表请求](../../crates/metric-cli/tests/fixtures/sql_source.json) 和 [测试数据](../002-sql-source/spec.md#验收)，仅替换维度和查询。`area` 是 LEFT JOIN 后可空的字符串，`net` 是可空整数。

```yaml
dimensions:
  - name: region
    expr: COALESCE(UPPER(area), 'UNKNOWN')
```

```sql
SELECT region, MEASURE(revenue) AS revenue, MEASURE(orders) AS orders
FROM sales_metrics GROUP BY region ORDER BY region
```

| ID | 可观察结果 |
|---|---|
| H401 | 内存执行示例依序返回 `["EAST",10,1]`、`["UNKNOWN",12,2]`、`["WEST",20,2]`，schema 为非空 utf8、可空 int64、非空 int64。生产同一计划编译和返回响应均零扫描。 |
| H402 | 表名与单表 SQL 均可按公开名过滤、分组合并大小写变体、按别名排序。验证 Unicode、空串、NULL 与非空输入的 schema。 |
| H403 | CASE 分支组合函数、带类型的 NULL、整数与布尔 COALESCE 按顺序取值，校验可空性。 |
| H404 | 未使用维度、不可达参数仍校验。错型、全 NULL、隐藏列、非法调用及函数白名单外的形式按错误合同拒绝。 |
| H405 | 来源、定义 filter、WHEN 和消费层拒绝新函数。006 起度量参数可使用白名单函数，仍拒绝其他函数。 |
| H406 | 深度及字节数恰好达到上限可编译，超出时错误阶段和路径保持稳定。 |
| H407 | Router 与 CLI 四种输入方式的计划、schema 和错误 JSON 一致，覆盖成功、类型及字段错误。 |
