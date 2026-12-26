# 007 本地验收

## 提交前复核（2026-12-13）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、8个切片的规格检查、fmt、Clippy（-D warnings）、89个Rust测试（2+3+3+1+2+10+0+2+3+5+12+46，含007新增7个）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文记录的89个测试一致。
- 本批007改动已本地提交。
- 限制不变：未新增依赖、未修改`Cargo.lock`；未运行远端CI、Spark差分、后端原生执行与独立依赖审计，001记录的3项传递依赖停维风险仍在。

2026-12-13，基线 `dfcddf2`。本机 Darwin x86_64、Rust 1.98.1、Python 3.14.8。沿用 DataFusion 55.2.0、Arrow 59.3.2 和 sqlparser 0.62.0。没有新增依赖或修改 `Cargo.lock`。

## 输入与对照方法

[完整请求](../../crates/metric-cli/tests/fixtures/typed_aggregates.json) 固定 PG 方言、语义 profile、catalog、定义 YAML 和消费 SQL。[编译器测试](../../crates/metric-compiler/tests/sql_source/typed_aggregates.rs) 通过 `compile_with_source` 和 `compile_with_sources` 注入内存表，用默认 `SessionContext` 执行编译器生成的计划，对照[验收预期](spec.md#验收)。生产入口仅编译。

- 分组复用 [002 双表数据](../002-sql-source/spec.md#验收)。LEFT JOIN 和过滤后 `net` 为 10、20、7、5、NULL。
- 全局查询使用 `sales` 或 `SELECT amount AS net, posted FROM sales`。定义按 `posted = TRUE` 过滤，保留 10、-2、20、7、5、NULL。最低值先补零再乘 2，最高值通过 CASE 将 NULL 换成 0，其余金额加 1。
- 边界测试使用 `customers(customer_id int64?, region utf8)`，地区均为 `east`。两批编号分别为 `[9223372036854775807,null,-9223372036854775808]` 和 `[null,null]`。

## 基线与专项回归

- `python3.14 scripts/check_specs.py` 在 draft 和 ready 阶段均检查 8 个切片，0 个错误。
- `cargo test --workspace --all-features --locked -- --skip typed_aggregate` 原有 82 项通过，见 `.artifacts/007-baseline.log`。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/typed_aggregates.json` 在旧版退出 2。`MIN(net)` 触发 `UNSUPPORTED_SYNTAX/definition`，定位 `/metric_view/definition/measures/0/expr`。实现后同一命令退出 0，计划包含 `min(net)`、`max(net)`、宽累加 SUM 和三种计数。
- `cargo test --workspace --all-features --locked --no-fail-fast typed_aggregate` 在旧版 7 项失败，编译器拒绝 MIN，Router 返回 422。实现后同一命令 7 项通过。日志为 `.artifacts/007-red.log` 和 `.artifacts/007-first.log`。

## 逐项结果

| ID | 本地结果 |
|---|---|
| H701 | 依序得到 `[-1,null,null,null,1,0,1]`、`[0,5,7,12,2,2,0]`、`[1,10,10,10,1,1,1]`、`[2,20,20,20,1,1,1]`。七列均为 int64，仅 low、high、total 可空。`WHERE bucket > 2` 无行。生产编译及生成响应后两表扫描次数均为 0。 |
| H702 | 两类来源均得到 `[-4,21]`，仅负数为 `[-4,-1]`，仅 NULL 为 `[0,0]`，全局空集为 `[null,null]`。两列始终可空，能力标识不变。 |
| H703 | 直接聚合编号得到 `[-9223372036854775808,9223372036854775807]`，全 NULL 得到 `[null,null]`。 |
| H704 | `MIN(net + 9223372036854775807)` 和 `MAX(net / (net - net))` 均编译成功，执行分别报告 `Arithmetic overflow` 和 `Divide by zero`。 |
| H705 | 未选度量也校验类型、列可见性、函数形状和解析错误，定位第三个度量。消费查询直接调用 MAX 得到 `UNSUPPORTED_SYNTAX/query_bind`，定位 `/query`。 |
| H706 | MIN 含根节点深度 64 通过，65 被拒绝。MAX 含注释 16384 字节通过，16385 被拒绝。越界均为 `RESOURCE_LIMIT/request`。 |
| H707 | Router 和 CLI 整请求文件、整请求 stdin、分文件查询、查询 stdin 的完整 JSON 一致。成功时另核对计划和 schema，失败时核对错误码、阶段及路径。 |

## 真实 HTTP 与 CLI

通过 `python3.14` 的 `subprocess` 启动 `target/debug/metric serve --bind 127.0.0.1:0`，本次监听 `127.0.0.1:64944`。`http.client` 请求 `/healthz` 和 `/readyz` 均返回 200，就绪能力为 `compile`。逐项比较 `POST /v1/compile` 和 `target/debug/metric compile --request -` 的完整 JSON 与输出流。

- 原始请求 HTTP 200、CLI 0，结果写 stdout，能力为 `semantic_compile_sql_source_v1`。
- 将第二个度量替换为 `MAX(area)`、`MAX(amount)`、`MAX(DISTINCT net)`、`MAX(net + )` 和含 63 次加法的 MAX，依次返回 `TYPE_ERROR`、`UNKNOWN_FIELD`、`UNSUPPORTED_SYNTAX`、`SQL_PARSE_ERROR`、`RESOURCE_LIMIT`。前四项阶段为 `definition`，末项为 `request`。均为 HTTP 422、CLI 2，错误写 stderr，路径为 `/metric_view/definition/measures/1/expr`。
- 关闭连接并发送 SIGINT，服务退出 0。

另用 `python3.14` 循环调用 `target/debug/metric compile --request -`，将第二个度量分别改用 MIN 和 MAX。每种函数均验证 `net`、`CASE WHEN net < 0 THEN 0 ELSE net END` 成功，`area` 报错并指明函数名，`DISTINCT net`、`ALL net`、`*`、`net, net`、`SUM(net)` 被拒绝，`amount` 不可见。共 18 项通过。

## 本地门禁

`python3 scripts/check.py` 通过，`.artifacts/check.log` 中 6 条命令均退出 0。6 项 Python 工程测试通过，8 个切片的规格检查无错误。`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --all-features --locked` 和 `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` 均通过。Rust 测试从 82 项增至 89 项，无失败、忽略或过滤。rustdoc 等待构建目录解锁后完成。

门禁启动后仅更新文档和规格状态。`implemented` 阶段复跑 `python3.14 scripts/check_specs.py` 和 `git diff --check` 通过。

## 验证边界

Spark 仅对照本地 `MetricViewSuite.scala` 第 543 行的多聚合用例，未运行 Spark 差分。未验证 Doris、Druid、PrestoDB 的原生执行、改写、本地补偿及数据损失。未运行远端 CI、性能基准或独立依赖审计。[001](../001-semantic-compile/dependencies.md) 记录的三项传递依赖停维风险仍在。
