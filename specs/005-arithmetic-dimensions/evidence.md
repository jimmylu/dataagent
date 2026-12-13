# 005 本地验收

## 提交前复核（2026-12-13）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、6个切片的规格检查、fmt、Clippy（-D warnings）、75个Rust测试（2+3+3+1+2+8+0+2+3+5+12+34，含005新增7个）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文记录的75个测试一致。
- 本批005改动已本地提交，未推送远端；005状态为`implemented`。
- 限制不变：未新增crate、未变更锁文件；未运行远端CI、Spark差分与后端原生执行，未重跑独立依赖审计，001记录的3项传递依赖停维风险仍在。

2026-12-13 本地 Darwin x86_64，Rust 1.98.1、Python 3.14.8。沿用 DataFusion 55.2.0、Arrow 59.3.2、sqlparser 0.62.0 和原 Cargo.lock。

原始 SQL、catalog、PG 方言和语义 profile 见[请求夹具](../../crates/metric-cli/tests/fixtures/arithmetic_dimension.json)。数据见 [002 输入](../002-sql-source/spec.md#验收)。通过 `compile_with_source` 和 `compile_with_sources` 注入内存表，用默认 `SessionContext` 执行编译器生成的逻辑计划。

## 基线和复现

- `cargo test --workspace --all-features --locked -- --skip arithmetic_dimension` 通过原有 68 项。`python3.14 scripts/check_specs.py` 检查 6 个切片，0 个错误。
- 旧版 `target/debug/metric compile --request crates/metric-cli/tests/fixtures/arithmetic_dimension.json` 退出 2，`net / 10` 返回 `UNSUPPORTED_SYNTAX/definition`，路径为 `/metric_view/definition/dimensions/0/expr`。
- `cargo test --workspace --all-features --locked --no-fail-fast arithmetic_dimension` 旧版 7 项失败，含错型报语法错误、Router 返回 422。接入受检内核后相同命令 7 项通过。本地日志为 `.artifacts/005-red.log` 和 `.artifacts/005-first.log`。
- 补入 CASE 与 COALESCE 分支求值、`1 / 0`、内部函数不可直接调用等断言后，同一专项命令再次通过 7 项，见 `.artifacts/005-extra.log`。`net = 10` 时，两种条件表达式都跳过了分母为 `net - 10` 的分支。直接求值 `1 / 0` 报除零错误。

## 逐项验收

| ID | 结果 |
|---|---|
| H501 | LEFT JOIN 分组得到 `[[-1,null,1],[0,12,2],[1,10,1],[2,20,1]]`，三列均为 int64，只有收入可空。生产编译和响应后双表扫描计数均为 0。 |
| H502 | 两类来源计算金额减客户编号。消费层保留正值并按别名降序得到 `[[18,1],[9,1],[4,1]]`，两种能力标识不变。 |
| H503 | `net + 2 * 3 - 4 - 1` 得到 6、8、11、21、NULL。负数除法向零截断，负余数分组为 -2、-1、NULL。括号、CASE、COALESCE、NULL 传播及输出可空性逐项核对。 |
| H504 | 最大值乘 1、最小值除 1 精确保留，最小值对 -1 取余为 0。中间加法、减法、乘法、取负及除法溢出返回 `Arithmetic overflow`。除零、模零返回 `Divide by zero`。生产编译均成功。 |
| H505 | 未使用的维度仍检查类型、范围、名称和语法。来源、定义 filter、WHEN、度量及消费层的算术均按原错误合同拒绝。 |
| H506 | 深度 64、16 KiB 通过，超一层或一个字节返回 `RESOURCE_LIMIT/request`。另用 CLI 验证 8000 次 `+1` 的长链也返回资源错误。 |
| H507 | Router 与 CLI 整请求文件、整请求 stdin、分文件查询和查询 stdin 的计划、schema、错误 JSON 与退出状态均符合合同。 |

## 本地 HTTP 和 CLI

`python3.14` 通过 `subprocess` 运行 `target/debug/metric serve --bind 127.0.0.1:0`，本次地址为 `127.0.0.1:50757`。`http.client` 请求 `/healthz`、`/readyz` 均返回 200，就绪能力为 `compile`。将 `POST /v1/compile` 与 `target/debug/metric compile --request -` 的完整 JSON 对照，检查 CLI 输出流。

- 原始请求 HTTP 200、CLI 0，计划含 `checked_div`，能力为 `semantic_compile_sql_source_v1`。
- 将 `net / 10` 换为 `area / 10`、`amount / 10`、`net ^ 2`，分别得到 `TYPE_ERROR`、`UNKNOWN_FIELD`、`UNSUPPORTED_SYNTAX`，阶段为 `definition`。换成 `net` 后接 64 次 ` + 1` 得到 `RESOURCE_LIMIT/request`。四例均 HTTP 422、CLI 2，路径均为 `/metric_view/definition/dimensions/0/expr`。
- 服务收到 SIGINT 后退出 0。

## 本地门禁

`python3 scripts/check.py` 通过，`.artifacts/check.log` 中 6 条命令均退出 0。Python 工程测试 6 项通过，6 个切片规格检查无错误。`cargo fmt --all --check`、全目标 Clippy `-D warnings`、`cargo test --workspace --all-features --locked` 和 `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` 均通过。Rust 测试从 68 项增加至 75 项。门禁启动后仅修改文档和规格状态。

## 验证边界

未运行远端 CI、Spark 差分、Doris、Druid、PrestoDB 原生执行、改写、本地补偿及数据损失验证。未测试性能或重跑独立依赖审计，[001 记录](../001-semantic-compile/dependencies.md)中的三项传递依赖停维风险仍在。
