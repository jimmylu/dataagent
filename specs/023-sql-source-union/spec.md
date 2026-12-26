# 023 来源 UNION

状态为 `implemented`，见[验收记录](evidence.md)。指标作者可在 YAML `source` 中合并两个明细来源，再统一过滤、分组和聚合。沿用 [002](../002-sql-source/spec.md) 的输入、输出、错误结构、生产零扫描和 `semantic_compile_sql_source_v1`。消费查询、HTTP 和 CLI 参数不变。见[请求](../../crates/metric-cli/tests/fixtures/source_union.json)。

仅在顶层接受两个 SELECT 之间的一次 `UNION ALL`、`UNION` 或 `UNION DISTINCT`。两侧各自遵循 021 的投影、过滤、派生表和一次 JOIN 限制，允许引用顶层 022 CTE。分支限定名互不可见，可以重复读取同一物理表。CTE 本体、派生表和消费查询内不开放集合操作。暂不支持括号分支、连续集合操作、按名合并、排序和分页。

按投影位置对齐，沿用左侧名称和顺序。列数相同，类型完全相同，含 Decimal 精度与小数位。任一侧可空则结果可空。ALL 保留每个输入行，另两种写法按完整投影行精确去重，同一位置的 NULL 彼此相等。去重先于定义与消费过滤，后续聚合可以只使用部分列。来源不承诺行序。

来源错误定位 `definition` 和 `/metric_view/definition/source`。列数不同报 `INVALID_DEFINITION`，类型不一致报 `TYPE_ERROR`，超范围语法报 `UNSUPPORTED_SYNTAX`。越界名称和预算错误沿用原合同。仅右分支提供的别名对定义不可见，按引用位置报错。

Rust 能力报告在来源阶段增加 `Operation::UnionAll` 和 `Operation::UnionDistinct`，按位置合并两侧血缘。去重依赖每个投影列。Doris 仅生成参数化候选，证据仍为 `Unverified`。

- H2301 同表、CTE、不同别名和 NULL 行在 ALL 与整行去重下得到手工预期，未消费列参与去重。
- H2302 跨表按位置对齐，核对可空性、扫描顺序、缺失 provider 和分支内 JOIN。
- H2303 拒绝列数和类型不匹配、越界名称、非法分支、嵌套和连续集合操作。
- H2304 Router 和四种 CLI 输入的成功与类型错误响应一致。
- H2305 Doris 保留分支过滤、别名、参数顺序和必要列，拒绝数据损失。仅支持近似去重的快照允许 ALL，拒绝整行去重。生产零扫描。
- H2306 DataFusion 对照人工预期，覆盖跨表、重复行、空集和 NULL。
- H2307 本地 Doris 执行同一批自动候选，核对类型、值、NULL 和顺序。
