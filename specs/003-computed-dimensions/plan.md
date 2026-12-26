# 003 实施设计

1. `metric-compiler` 在定义层复用来源输出作用域和谓词绑定。直接列保留原类型，CASE 按顺序绑定条件、列和字面量，合并结果类型，最后填入有类型的 NULL。避免依赖引擎的隐式类型转换。
2. 生成 DataFusion `Expr::Case`，使用来源列的 schema 推导可空性。沿用 `BoundDimension`、消费 WHERE、分组与输出 schema 核对。保持来源 → 定义过滤 → 消费过滤 → 分组聚合 → 输出和排序的顺序。
3. 复用 `sql_source` 内存表和生产扫描计数，按行比较真实编译计划的结果。重点覆盖 LEFT JOIN 可空性、三值逻辑、作用域和表达式预算。固定现有 DataFusion / Arrow / sqlparser 版本，不新增依赖。
4. `metric-cli` 共用 Router 和子进程对照测试。用同一夹具做本机真实 HTTP 冒烟。最后运行 `python3 scripts/check.py`，记录本地结果和未验证路径。

## 深度预算

sqlparser 在递归超限后可能把 CASE 当作标识符重试，外层只能看到尾随内容。解析前复用来源的 token 嵌套检查，给 CASE 根节点保留一层，在 WHEN、THEN 和 ELSE 处分开计数。解析器允许多进入一层，使恰好越界的比较表达式可交由 AST 遍历分类。最终深度上限保持 64，包含根节点和叶节点。
