# 009 本地验收

## 提交前复核（2026-12-13）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、10个切片的规格检查、fmt、Clippy（-D warnings）、102个Rust测试（2+3+3+1+2+12+0+2+3+5+13+56，含009新增7个）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文记录的102个测试一致。
- 本批009改动已本地提交。
- 限制不变：未新增依赖、未变更`Cargo.lock`；未运行远端CI、Spark差分、后端原生执行与独立依赖审计，001记录的3项传递依赖停维风险仍在。

2026-12-13，基线 `49d2fb8`。本机 Darwin x86_64、Rust 1.98.1、Python 3.14.8。沿用 DataFusion 55.2.0、Arrow 59.3.2 和 sqlparser 0.62.0。

## 验证方法

[完整请求](../../crates/metric-cli/tests/fixtures/decimal_semantics.json) 固定 PG 方言、语义 profile、catalog、来源、YAML 定义和消费查询。[执行用例](../../crates/metric-compiler/tests/sql_source/decimal_semantics.rs) 通过 `compile_with_source` 注入 `payments` 内存表。输入 `amount` 可空，按声明的精度校验整数系数。默认 `SessionContext` 执行实际编译计划，逐批比较 Arrow schema、Decimal128 系数、Int64 计数和 NULL。

## 基线与旧版行为

- `python3.14 scripts/check_specs.py` 在 draft 和 ready 阶段均检查 10 个切片，0 个错误。
- `cargo test --workspace --all-features --locked -- --skip decimal_semantics` 通过已有 95 项测试，日志为 `.artifacts/009-baseline.log`。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/decimal_semantics.json` 旧版退出 2，`decimal(22,3)` 触发 `UNSUPPORTED_TYPE/catalog`，路径 `/catalog/tables/0/columns/0/type`。

## 专项回归

- `cargo test --workspace --all-features --locked --no-fail-fast decimal_semantics` 在旧版复现 7 项失败。编译器的 6 项测试均在有效标签处失败，Router 返回 422。实现后同一命令通过 7 项。日志为 `.artifacts/009-red.log` 和 `.artifacts/009-first.log`。
- `cargo test --workspace --all-features --locked --test sql_source decimal_semantics` 在完成类型和聚合后通过 3 项，舍入与比较相关的 3 项仍失败，见 `.artifacts/009-types.log`。
- 增加 `decimal(1,0)` 与 `.0` 的比较后，同一编译器命令通过 5 项、失败 1 项。去除尾零后系数文本为空，误报 `TYPE_ERROR/plan`。构造系数时保留一个前置零后，重跑工作区专项命令通过全部 7 项。日志为 `.artifacts/009-edge-red.log` 和 `.artifacts/009-extra.log`。
- 再次执行基线 CLI 请求，退出 0。计划包含舍入的 `Decimal128(22,2)`、累加的 `Decimal256(76,3)` 和输出的 `Decimal128(32,3)`，未出现浮点类型。

## 逐项结果

| ID | 本地结果 |
|---|---|
| H901 | `(1,0)`、`(1,1)`、`(38,9)`、`(38,38)` 的标签与 Arrow 类型往返一致。14 个非法标签均指向列 type。提供器小数位不符返回 `INVALID_REQUEST/request`，路径 `/catalog/tables/0/columns`。 |
| H902 | 表名和 SQL 两类来源的生产编译扫描次数均为 0。内存执行得到总额 `18014398509481985.000`，类型 `decimal(32,3)`。最小值 `-1.250`，最大值 `9007199254740993.125`，计数 3，去重 2。全 NULL 和全局空集均为 `[null,null,null,0,0]`。 |
| H903 | ±1.245 舍入到 ±1.25，±1.244 到 ±1.24，9.995 到 10.00。两笔 1.245 先舍入再求和为 2.50，原始和为 2.490。`decimal(38,38)` 的 -0.5、比 0.5 小一个最小单位的值和 0.5 舍入到整数分别为 -1、0、1。分组空集无行。 |
| H904 | 来源、定义、消费过滤和 CASE 中的比较能区分 `90071992547409930000.001` 至 `.004`。结合 COALESCE，三次汇总分别得到 `-1.250`、`90071992547409930000.003`、`90071992547409930000.001`。`.0` 仅命中 0。 |
| H905 | 对正负两端的系数 ±(10³⁸−1)，连续累加两次再抵消一次，结果保持边界值。全局向外增加一个最小单位、分组重复极值均在执行时报告精度或溢出错误。 |
| H906 | 同型 JOIN 编译通过。精度、小数位或类型不符返回 `TYPE_ERROR/definition`，路径 `/metric_view/definition/source`。另核对越界数字、隐式舍入、非法 ROUND、混型和算术的错误码、阶段与路径。 |
| H907 | Router 与 CLI 整请求文件、整请求 stdin、分文件查询、查询 stdin 的完整 JSON 一致，覆盖成功计划、非法类型和过滤精度错误。 |

## 真实入口

用 `python3.14` 的 `subprocess` 启动 `target/debug/metric serve --bind 127.0.0.1:0`，本次监听 `127.0.0.1:49678`。`/healthz` 与 `/readyz` 均返回 200，就绪能力仅有 `compile`。逐项比较 `POST /v1/compile` 与 `target/debug/metric compile --request -` 的完整 JSON、输出流与退出码。

原始请求、将 ROUND 改为 0 位并按 `cents = .0` 过滤、将输入改为 `decimal(38,9)` 并按 `cents > 9007199254740993.01` 过滤，均返回 HTTP 200、CLI 0，结果写 stdout，能力为 `semantic_compile_sql_source_v1`。

以下 6 项均返回 HTTP 422、CLI 2，错误写 stderr。关闭连接并发送 SIGINT 后服务退出 0。

| 输入变化 | 错误码与阶段 | 路径 |
|---|---|---|
| `decimal(39,3)` | `UNSUPPORTED_TYPE/catalog` | `/catalog/tables/0/columns/0/type` |
| `ROUND(net,4)` | `TYPE_ERROR/definition` | `/metric_view/definition/dimensions/0/expr` |
| `SUM(net + 1)` | `TYPE_ERROR/definition` | `/metric_view/definition/measures/0/expr` |
| `AVG(net)` | `UNSUPPORTED_SYNTAX/definition` | `/metric_view/definition/measures/0/expr` |
| `cents > 1.005`、`cents = 1e1` | `TYPE_ERROR/plan` | `/query` |

另用 `python3.14` 循环调用 `target/debug/metric compile --request -`，将 `amount` 设为非空，按 `cents` 过滤并分组。`+0001.2300`、38 位全 9 的纯小数、38 位全 9 的负整数和 `-.0` 均编译通过，舍入维度保持非空。用 `decimal(38,38)` 比较 1、`decimal(38,0)` 比较 10³⁸、`decimal(1,1)` 比较 0.01 均返回 `TYPE_ERROR/plan`，路径 `/query`。

## 本地门禁

`python3 scripts/check.py` 通过，`.artifacts/check.log` 记录 6 条命令均退出 0。6 项 Python 工程测试通过，10 个切片的规格检查无错误。`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --all-features --locked` 和 `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` 全部通过。Rust 测试由 95 项增至 102 项，无失败、忽略或过滤。未新增依赖或修改 `Cargo.lock`。

门禁启动后仅更新规格和文档。切换到 `implemented` 后复跑 `python3.14 scripts/check_specs.py` 与 `git diff --check` 均通过。使用 `python3.14` 检查 14 份变更文档中 131 个本地链接的目标路径，均存在，未检查页内锚点。

## 验证边界

Spark 仅静态对照本地 `Sum.scala` 第 82 行的精度推导。未运行 Spark 差分、远端 CI、Doris、Druid 或 PrestoDB 的原生执行、改写、补偿和数据损失验证。未运行性能基准或独立依赖审计。[001](../001-semantic-compile/dependencies.md) 记录的三项传递依赖停维风险仍在。
