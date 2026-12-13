# 004 实施设计

1. 复用 `metric-compiler` 的 PG AST、`Scope` 与来源 schema。抽出纯函数形状校验，使用固定的函数名与签名映射，显式生成 DataFusion 内建函数表达式，禁止自由查找函数。
2. 维度绑定内部统一表示有类型结果和待定 NULL。CASE 与 COALESCE 共用同型检查和 NULL 定型。复用既有结果 schema 核对、过滤与聚合路径，保持 `BoundDimension` 和公共接口稳定。
3. 使用锁定的 DataFusion 55.2.0 core 和 string 模块，核实 Cargo feature，不新增 crate。重点核对大小写转换的保守可空性、LEFT JOIN 补空、深层函数解析和执行计划的可用性。
4. 通过 `sql_source` 真实计划与 `metric-cli` 跨入口测试，先复现旧版失败，再验证新行为。将 003 曾拒绝的 LOWER 分支转为正例，并保留未注册函数的拒绝断言。
5. 运行 `python3 scripts/check.py` 及本机 HTTP/CLI 对照，同步规格、文档、限制和验收证据。

## 解析预算

sqlparser 0.62.0 的 PG 方言允许命名参数的名称本身是表达式。`parse_function_args` 在普通位置参数上会尝试完整解析名称，失败后再次解析实参。多层调用使重复工作逐层放大。

维度仍由 PostgreSQL 方言分词。维度专用的 `DimensionDialect` 保留 PG 的类型标识、标识符和表达式优先级，关闭 `supports_named_fn_args_with_expr_name`，使名称试探只读标识符。绑定层继续拒绝命名参数。其他定义字段、来源和消费查询维持原方言。解析器递归限制与 AST 检查同时保留。升级 sqlparser 时复查这些接口及深度边界。
