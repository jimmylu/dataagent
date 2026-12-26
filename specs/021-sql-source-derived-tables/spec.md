# 021 来源子查询

状态为 `implemented`，见[验收记录](evidence.md)。[002 来源合同](../002-sql-source/spec.md)中的 `FROM` 和 `JOIN` 输入可写成 `(SELECT ...) [AS] alias`。示例见[请求](../../crates/metric-cli/tests/fixtures/derived_tables.json)。指标作者可在关联前筛选明细，再按外层投影定义维度和度量。

每个 SELECT 沿用显式列投影、可选别名和 WHERE 白名单。派生表必须有合法别名，不接受列别名列表、LATERAL、相关引用、标量子查询、星号、计算投影、聚合、嵌套 WITH 或集合操作。消费查询不扩展。整棵来源最多一次 INNER 或 LEFT 等值 JOIN，直接关联的物理表必须不同。[022](../022-sql-source-cte/spec.md) 扩展顶层 WITH 和 CTE 重复引用。每条路径最多 8 层派生表，顶层不计，各层投影最多 128 列。保留 16 KiB、表达式深度和解析器预算。

每层独立解析限定名，只向外暴露投影的列名、顺序、类型及可空性。别名只在所在层生效，各层可以同名。子查询先过滤和投影，再与同层其他输入关联。LEFT JOIN 对右侧补空后才应用本层 WHERE。顶层输出进入定义，消费查询仍只见公开字段。

错误沿用 002 的阶段和路径。语法超范围为 `UNSUPPORTED_SYNTAX`，不可见关系或列分别为 `UNKNOWN_RELATION` 或 `UNKNOWN_FIELD`，重名和歧义为 `INVALID_DEFINITION`。超出预算报 `RESOURCE_LIMIT/request`。保持 SQL 来源能力标识、HTTP 422、CLI 退出 2 和生产零扫描。

- H2101 嵌套投影重命名、内外别名复用和分层过滤得到手工预期的结果。
- H2102 JOIN 两侧和 JOIN 外层均可嵌套。验证 INNER、LEFT、重复键、空值、provider 顺序、可空性及零扫描。
- H2103 拒绝跨层引用、重复列、错误语法、自连接、超出整树 JOIN 限制以及深度和投影超限，检查错误三元组。
- H2104 Router 和四种 CLI 输入对照成功响应和隐藏列错误。
- H2105 Doris 候选保留 JOIN 前后过滤、参数顺序和物理列血缘。已丢失的关键列阻断生成。
- H2106 以固定数值数据在 DataFusion 对照 LEFT、INNER 与外层过滤，核对类型、NULL 和行序。
- H2107 在隔离 Doris 执行上述自动候选，保留原始 SQL、参数、结果及差异。
