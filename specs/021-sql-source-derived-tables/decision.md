# 021 作用域和改写

派生表以必填别名建立新的名称边界。只在当前层做列解析，禁止查找父层或孙层。单独限制派生表深度为 8，约束嵌套计划及后端遍历成本。整棵来源保留 002 的一次 JOIN 和两个不同物理表限制。多实例、自连接及 CTE 留给后续规格。

当前投影只能重命名列，来源谓词只含列、字面量和受限比较逻辑。Doris 可通过列位置消除投影。对于 `L LEFT JOIN (SELECT ... FROM R WHERE p) r`，右侧只在 `键相等 AND p` 时匹配。把 `p` 放到关联后的 WHERE 会丢失未匹配的左行。左侧过滤可在关联后执行。此规则只用于当前 INNER 和 LEFT 子集，新增表达式或 JOIN 种类时需重新验证。

## LEFT JOIN 补空后的常量推断

DataFusion 55.2.0 在右侧 `WHERE region = 'east'` 时把常量属性传播到 LEFT JOIN 的输出，省略了消费层 `ORDER BY region ASC NULLS LAST` 所需的物理排序。补空后实际还存在 NULL。对 LEFT JOIN 右输入各层来源过滤显式构造 `p IS TRUE`，仍只接受 TRUE 行，避免当前物理优化器误推常量。后端仅在 Filter 根位置按等价谓词 `p` 判断依赖和生成 SQL。测试核对物理输出排序与实际行序，升级 DataFusion 时复核该处理。
