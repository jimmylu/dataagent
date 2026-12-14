# 022 来源 CTE

状态为 `implemented`，见[验收记录](evidence.md)。指标作者可在 YAML `source` 的顶层 SELECT 前用 `WITH name AS (SELECT ...), ...` 命名和复用明细关系。沿用 [021](../021-sql-source-derived-tables/spec.md) 的投影、过滤、派生表和等值 JOIN。见[完整请求](../../crates/metric-cli/tests/fixtures/source_cte.json)和[决策](decision.md)。

按声明顺序绑定。每个 CTE 只看得到前面的 CTE 和物理表，主查询及其中的派生表可以使用所有声明。单段名称优先匹配可见 CTE，多段名称只找 catalog。非递归定义体可以读取同名物理表。折叠后名称必须合法且唯一。所有定义都校验，只有主查询实际依赖的定义进入计划。每次引用独立限定，显式别名遮蔽原名，只能看到投影列。

允许两侧通过 CTE 引用同一物理表，按各自的过滤条件和 JOIN 粒度保留所有匹配行。直接物理表自连接仍拒绝。`compile_with_source` 的同一个 provider 可供同一 catalog 索引重复使用，`compile_with_sources` 仍按索引注入。生产只编译。能力标识、HTTP、CLI 和消费查询语法不变。

最多 8 个 CTE。每个定义与主查询的每个 SELECT 分支展开后各自最多一次 JOIN，派生表和 CTE 引用合计每条路径最多 8 层，主查询根不计。沿用 16 KiB、128 列和表达式预算。递归、嵌套 WITH、物化提示、列名列表、DML 和 CTE 内集合操作均拒绝。[023](../023-sql-source-union/spec.md) 允许主查询顶层 UNION。

错误沿用 002，默认 `definition` 和 `/metric_view/definition/source`。未知或尚不可见的关系报 `UNKNOWN_RELATION`，隐藏列报 `UNKNOWN_FIELD`，重复名及歧义报 `INVALID_DEFINITION`，语法超范围或多次 JOIN 报 `UNSUPPORTED_SYNTAX`，预算超限报 `RESOURCE_LIMIT/request`。

- H2201 顺序依赖、同名物理表、带限定名的物理表、派生表内引用及未使用定义的计划裁剪符合预期。
- H2202 重复引用保持别名、重复键、NULL、非空左列和可空右列，支持两种 provider 入口。
- H2203 拒绝越界引用、重名、未使用的非法定义、递归和不支持的子句，验证展开深度、数量及 JOIN 边界。
- H2204 Router 与四种 CLI 输入对照成功与错误响应。
- H2205 Doris 候选按实例区分物理表，按 SQL 顺序绑定参数，保留必要列血缘、数据损失拒绝和零扫描。
- H2206 DataFusion 核对直接复用、链式复用和内连接的人工结果。
- H2207 本机 Doris 对照同一批自动候选的结果、类型、NULL 和排序。
