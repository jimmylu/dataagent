# 006 实施设计

1. 在 `metric-compiler/src/sql` 将维度解析与绑定提取为行表达式入口，供维度和单个聚合参数共用。度量整体采用同一受限 PG 方言，避免嵌套函数的命名参数试探重复解析。保留 AST 和解析器预算，检查 CASE 位于聚合括号内时的深度错误。
2. `definition.rs` 先校验聚合形状，再用度量路径和来源 schema 绑定参数。直接生成受检 SUM、COUNT 或精确 COUNT DISTINCT。绑定结果保存表达式、返回类型和可空性，取代仅存源列名的聚合枚举。保持 COUNT(*) 专用路径。
3. `lib.rs` 在实际查询粒度上展开选中的表达式，独立核对输出计划和绑定合同。沿用 DataFusion 55.2.0、Arrow 59.3.2、sqlparser 0.62.0 和 SUM 的 Decimal256 累加器，不新增依赖或公共 API。
4. 将 004、005 对 `SUM(coalesce(net, 0))` 和 `SUM(net + 1)` 的旧拒绝用例转为执行正例，保留非法函数和聚合外运算的拒绝覆盖。通过 `sql_source` 测试注入内存表，核对实际计划，另测生产扫描计数。
5. 用 `metric-cli` 夹具对照 Router、CLI、真实 HTTP。执行 `python3 scripts/check.py`，记录环境、结果和未验证路径。后续 MIN/MAX、AVG、Decimal 和多聚合组合各按路线图单独实施。

## 实施记录

`sql/dimension.rs` 和 `sql/dimension/arithmetic.rs` 移至 `sql/row.rs` 和 `sql/row/arithmetic.rs`。`RowExpressionDialect` 沿用 004 对命名参数试探的限制。分词后识别聚合参数内的 CASE，复用嵌套保护与最终 AST 深度检查。

维度和度量共用 `BoundField`，其中 `BoundColumn` 保存表达式、类型和可空性。两类字段分开绑定，`query.rs` 只把维度放入消费过滤条件可见的列集合。聚合签名决定返回类型和可空性，`lib.rs` 用绑定结果检查计划输出。
