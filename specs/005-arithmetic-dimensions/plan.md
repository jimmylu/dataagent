# 005 实施设计

1. `metric-compiler/src/sql/dimension.rs` 复用 PG AST、深度检查、`Scope`、带符号字面量和同型结果绑定。先识别带符号字面量以保留 int64 最小值。一元取负按受检的零减操作数处理。
2. DataFusion 55.2.0 的物理二元表达式默认 `fail_on_overflow=false`，整数加减乘会绕回。计划中嵌入仅供编译器构造的固定 `ScalarUDFImpl`，通过 `datum::apply` 调用 Arrow 59.3.2 的 `add/sub/mul/div/rem` 内核。每个节点签名固定为两个 int64，结果可空性取输入并集。无需注册会话函数或新增依赖。
3. 沿用现有过滤、分组与排序路径。通过 `sql_source` 测试执行实际逻辑计划，分别核对解析、绑定、schema、值和执行错误。将 003 拒绝加法的用例移入正例，保留不支持运算符的拒绝断言。
4. `metric-cli` 固定请求对照 Router 和 CLI。运行本地 HTTP 冒烟与 `python3 scripts/check.py`，同步产品边界、相邻规格和证据，标明远端未验证路径。
