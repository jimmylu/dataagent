# 013 验收记录

2026-12-13，基线 `01341b0`，Darwin x86_64，Rust 1.98.1。沿用锁定的 DataFusion 55.2.0、Arrow 59.3.2。输入来自 [CLI 请求](../../crates/metric-cli/tests/fixtures)，预期见[计划](plan.md)。

## 命令与结果

- `cargo test --workspace --all-features --locked` 在实施前通过 124 项。
- `python3.14 scripts/check_specs.py` 在 draft 与 ready 阶段均通过 14 个切片。
- `cargo test --workspace --all-features --locked --test doris_sql_emitter` 首次因缺少 `emit_doris` 报 E0599，实施后 7 项通过。
- `python3 scripts/check.py` 首次报 Clippy `chunks_exact_to_as_chunks`，改为定长分支解构后重跑六项均退出 0。7 项工程测试、14 个切片、fmt、严格 Clippy、131 项 Rust 测试和 rustdoc 全部通过。`git diff --check` 和 `git diff --exit-code -- Cargo.lock` 通过。

## 观察

| 验收 | 结果 |
|---|---|
| H1301 | 12 个请求解析、规划并重复生成。报告与 012 一致，计划、响应及 schema 保持原值，扫描次数均为零。 |
| H1302 | `main.shop.sales` 分段引用，反引号转义。INNER 和 LEFT JOIN 分别绑定 t0 和 t1。行计算 10、-1 排在过滤值 true、0 和 `x'?;--` 前，字符串未进入 SQL。 |
| H1303 | `measure_input` 包含 DIV、乘法、CASE、UPPER、COALESCE、COUNT DISTINCT。除法附带截断、零错误和溢出条件。 |
| H1304 | `composite_measures` 分组共 3 个 SUM、1 个乘法，全局加权价格为 2 个 SUM。价格用 NULLIF 和定点 `/`。纯维度无 SUM，独立 COUNT(*) 保留行数。 |
| H1305 | 消费过滤的 1.20 为 Decimal128(22,2) 的 120。SUM 目标 (32,3)，AVG 目标 (26,7) 和 (23,4)。 |
| H1306 | 两个键分别选择空值方向，默认与显式顺序均在 LIMIT 3 之前。 |
| H1307 | 两种策略、六类阻断均返回原始报告和明确原因。 |

## 014 联调复验

`cargo test --workspace --all-features --locked --test doris_sql_emitter` 在缺少 `validate_result` 时以 E0599 失败，实施后九项通过。H1308 核对嵌套整数运算、零检查、严格转换与参数顺序。H1309 核对共享计数、重复投影、别名、组合度量、错列、错类型、实际 NULL 和宽度。生成 SQL 的[真实执行证据](../014-doris-execution-parity/evidence.md)另列，候选报告未升级。

`python3 scripts/check.py` 修复后六项均通过，含 137 项 Rust 测试。默认忽略的 1 项 Docker 测试已在 014 显式复验，适配后 13 项匹配，原始协议仍缺直接计数列非空标记。

## 首次验收限制

只验证生成合同。原生候选、改写候选都未在本切片交给 Doris 解析、规划或执行。本地补偿未实现，已损失数据拒绝生成。未运行远端 CI、Druid、PrestoDB、Spark 或独立依赖审计。014 负责真实执行差分。
