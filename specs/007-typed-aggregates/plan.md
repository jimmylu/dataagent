# 007 实施设计

1. 在 `metric-compiler/src/definition.rs` 集中表示受支持聚合的参数类型约束、表达式构造、返回类型和可空性。先检查函数形状、参数和修饰符，再通过 `sql::bind_row` 绑定单个参数，避免 DataFusion 自动放宽类型。保留 COUNT(*) 专用入口。
2. 使用锁定 DataFusion 55.2.0 的 `expr_fn::min` 和 `max`。SUM 仍用 `checked_int64_sum`，计数复用原实现。沿用 006 的 `BoundColumn` 和 `lib.rs` 输出核对，无需新依赖或改动 HTTP、CLI 传输。
3. 在 `sql_source` 用内存表执行编译器实际计划，对比两类来源、极值精度、空集、条件分支、错误传播和生产零扫描。参照 Spark `MetricViewSuite.scala` 的多聚合用例，分别记录 Rust 结果与未运行的差分。
4. `metric-cli` 增加可直接提交的请求，核对 Router、四种 CLI 输入和真实本机 HTTP。运行 `python3 scripts/check.py`，同步产品范围、规格与证据。

## 实施记录

`bind_measure` 先识别 `COUNT(*)` 或单个表达式参数，再根据折叠后的函数名和去重修饰符选择 `AggregateSignature`。每个参数只绑定一次。`Int64` 分支校验输入并生成可空结果，`Count` 分支沿用已绑定的标量类型并生成非空结果。表达式构造函数仅在编译期调用。输出统一为 `BoundColumn`，实际执行与入口对照见[本地验收](evidence.md)。
