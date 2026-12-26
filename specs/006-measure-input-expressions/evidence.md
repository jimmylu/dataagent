# 006 本地验收

## 提交前复核（2026-12-13）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、7个切片的规格检查、fmt、Clippy（-D warnings）、82个Rust测试（2+3+3+1+2+9+0+2+3+5+12+40，含006新增7个）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文记录的82个测试一致。
- 本批006改动已本地提交，未推送远端；006状态为`implemented`。
- 限制不变：未新增依赖、未变更锁文件；未运行远端CI、Spark差分与后端原生执行，未重跑独立依赖审计，001记录的3项传递依赖停维风险仍在。

2026-12-13，基线 `3335692`。本机 Darwin x86_64、Rust 1.98.1、Python 3.14.8，沿用 DataFusion 55.2.0、Arrow 59.3.2 和 sqlparser 0.62.0。没有新增依赖或变更 Cargo.lock。

## 场景与方法

[双表请求](../../crates/metric-cli/tests/fixtures/measure_input.json) 固定 PG 方言、语义 profile、来源 SQL、YAML、catalog 和消费 SQL。[编译器用例](../../crates/metric-compiler/tests/sql_source/measure_inputs.rs) 复用 [002 数据](../002-sql-source/spec.md#验收)，另有以下输入。

- `items(price int64?, quantity int64, paid boolean)` 依次为 `(5,2,true)`、`(3,4,false)`、`(NULL,3,true)`、`(9,0,true)`。表名或 `SELECT price, quantity, paid FROM items`，定义按 `quantity > 0` 过滤，公开维度 `settled` 对应 `paid`。
- `customers(customer_id int64?, region utf8)` 依次为 `(1,East)`、`(2,EAST)`、`(3,'')`、`(NULL,other)`。定义按 `region IS NOT NULL` 过滤。

测试通过 `compile_with_source` 和 `compile_with_sources` 注入内存表，以默认 `SessionContext` 执行实际生成的逻辑计划。生产入口使用 schema-only 来源。Spark 参照为本地 `MetricViewSuite.scala` 第 586 行的 `sum(count * price)` 用例。这里验证 Rust 同类表达式，Spark 运行差分待补。

## 基线、失败与回归

- `cargo test --workspace --all-features --locked -- --skip measure_input` 原有 75 项通过。`python3.14 scripts/check_specs.py` 在 draft 与 ready 阶段均为 7 个切片、0 个错误。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/measure_input.json` 在旧版退出 2，`SUM(net * 2)` 返回 `UNSUPPORTED_SYNTAX/definition`，定位 `/metric_view/definition/measures/0/expr`。
- `cargo test --workspace --all-features --locked --no-fail-fast measure_input` 旧版 7 项失败，含 `SUM(price * quantity)`、`COUNT(lower(region))` 被拒绝和 Router 返回 422。改为共享行表达式绑定后 7 项通过。补充两种计数的行级错误和 CASE 保护分支后，同一命令再次通过。日志分别为 `.artifacts/006-red.log`、`.artifacts/006-first.log`、`.artifacts/006-extra.log`。

## 逐项结果

| ID | 本地结果 |
|---|---|
| H601 | 双表分组得到 `[[-1,null,0,1],[0,24,0,0],[1,20,1,1],[2,40,1,1]]`。四列 int64，仅 doubled 可空。WHERE 排除全部组后无行。生产编译与构建响应后双表扫描计数均为 0。 |
| H602 | 两类来源的乘积求和、条件求和、补空计数、算术计数依次为 `[22,10,3,2]`，仅已结算为 `[10,10,2,1]`，空集为 `[null,null,0,0]`。原先拒绝的 `SUM(net + 1)`、`SUM(coalesce(net, 0))` 分别得到 46、42。 |
| H603 | 四行客户数据的 LOWER 计数为 4，UPPER 去重为 3，排除空编号后归一化去重为 2，空串保留。FALSE 计数为 3、去重为 1，全 NULL 去重为 0。 |
| H604 | SUM 和 DISTINCT 计数的逐行溢出报 `Arithmetic overflow`。SUM 和普通计数的零分母报 `Divide by zero`。`SUM(net + 3000000000000000000)` 仅在最终转换时溢出。CASE 跳过分母为零的行后得到 -4。所有计划均可编译。 |
| H605 | 未使用的第三个度量逐项比较 code、stage 和 path，覆盖命名空间隔离、类型、语法、调用形式和非法聚合。 |
| H606 | 算术链、函数、CASE 含聚合深度 64 通过，65 或过深嵌套为 `RESOURCE_LIMIT/request`。16384 字节通过，16385 字节拒绝。 |
| H607 | Router 与 CLI 整请求文件、整请求 stdin、分文件查询、查询 stdin 返回一致。计划包含受检乘法、CASE 和精确去重。 |

## 真实入口

`python3.14` 通过 `subprocess` 启动 `target/debug/metric serve --bind 127.0.0.1:0`，本次为 `127.0.0.1:59697`。`http.client` 请求 `/healthz` 和 `/readyz` 均为 200，就绪能力为 `compile`。逐项对照 `POST /v1/compile` 与 `target/debug/metric compile --request -` 的完整 JSON 和输出流。

- 原始请求 HTTP 200、CLI 0，能力为 `semantic_compile_sql_source_v1`，计划含 `checked_mul`。
- 替换第三个度量为 `COUNT(UPPER(net))`、`COUNT(UPPER(region))`、`SUM(COUNT(net))`、`SUM(net + )` 和含 63 次加法的 SUM，依次得到 `TYPE_ERROR`、`UNKNOWN_FIELD`、`UNSUPPORTED_SYNTAX`、`SQL_PARSE_ERROR`、`RESOURCE_LIMIT`。前四项阶段为 `definition`，末项为 `request`。均 HTTP 422、CLI 2，路径为 `/metric_view/definition/measures/2/expr`。
- 关闭连接并发送 SIGINT，服务退出 0。

## 本地门禁

`python3 scripts/check.py` 通过，`.artifacts/check.log` 中 6 条命令均退出 0。6 项 Python 工程测试通过，7 个切片的规格检查无错误。`cargo fmt --all --check`、全目标 Clippy `-D warnings`、`cargo test --workspace --all-features --locked` 和 `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` 均通过。Rust 测试从 75 项增至 82 项。门禁启动后仅更新文档与规格状态。

## 验证边界

未运行远端 CI、Spark 差分、Doris、Druid、PrestoDB 的原生执行、改写、本地补偿和数据损失验证。未做性能基准，未重跑独立依赖审计，[001](../001-semantic-compile/dependencies.md) 已记录三项传递依赖停维风险。
