# 008 本地验收

## 提交前复核（2026-12-13）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、9个切片的规格检查、fmt、Clippy（-D warnings）、95个Rust测试（2+3+3+1+2+11+0+2+3+5+13+50，含008新增6个）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文记录的95个测试一致。
- 本批008改动已本地提交。
- 限制不变：未新增依赖、未变更`Cargo.lock`；未运行远端CI、Spark差分、后端原生执行与独立依赖审计，001记录的3项传递依赖停维风险仍在。

2026-12-13，基线 `3d4c236`。本机 Darwin x86_64、Rust 1.98.1、Python 3.14.8。沿用 DataFusion 55.2.0、Arrow 59.3.2 和 sqlparser 0.62.0。未新增依赖或变更 `Cargo.lock`。

## 输入与方法

[完整请求](../../crates/metric-cli/tests/fixtures/dimension_only.json) 固定 PG 方言、语义 profile、catalog、YAML 和消费 SQL。单维复用 [001 输入](../001-semantic-compile/spec.md#验收场景)，双表复用 [002 LEFT JOIN](../002-sql-source/spec.md#验收)。[验收预期](spec.md#验收)按过滤后的数据手工计算。`compile_with_source` 和 `compile_with_sources` 注入内存表，由默认 `SessionContext` 执行编译器产生的计划。生产入口只编译。

## 基线与专项回归

- `python3.14 scripts/check_specs.py` 在 draft 和 ready 阶段均为 9 个切片、0 个错误。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/dimension_only.json` 退出 2，返回 `INVALID_QUERY/query_bind`，路径 `/query`，消息为“至少选择一个MEASURE”。PG 解析器同样接受空投影 `SELECT FROM sales_metrics`，旧版在绑定阶段拒绝，008 继续覆盖该边界。
- 最初的 `cargo test --workspace --all-features --locked` 构建期间加入 H801，执行到该正例时因缺少 MEASURE 失败，见 `.artifacts/008-baseline.log`。直接执行 `target/debug/deps/sql_source-d7ec78a918c5dcf1 --skip dimension_only` 通过 46 项，换为 `dimension_only` 后 H802、H803 同因失败，H804、H805 通过。
- `cargo test --workspace --all-features --locked -- --skip dimension_only` 在修改生产代码前复核原有 89 项，全部通过。H110 保留缺少分组的拒绝检查，原先拒绝的显式分组查询移入 H801。日志为 `.artifacts/008-regression.log`。
- `cargo test --workspace --all-features --locked --no-fail-fast dimension_only` 在旧版复现 4 项失败。H801—H803 均报“至少选择一个MEASURE”，H806 的 Router 返回 422。H804、H805 保持通过。调整绑定后同一命令 6 项全部通过。日志为 `.artifacts/008-red.log`、`.artifacts/008-first.log`。

## 逐项结果

| ID | 本地结果 |
|---|---|
| H801 | 表名来源的 `region` 为可空 utf8。无 ORDER BY 时按多重集合比较，east、west、NULL 各一行，能力仍为 `semantic_compile_v1`。 |
| H802 | 双表查询按序得到 `["EAST",1]`、`["WEST",-1]`、`["WEST",2]`、`[null,0]`。market 可空 utf8，bucket 非空 int64。逻辑计划只有一个 Aggregate，含两个分组键和零个聚合表达式。生成响应前后两张表扫描次数均为 0。 |
| H803 | 两次投影 region 并分别命名。`bucket > 0` 时降序得到 WEST、EAST。`bucket >= 0` 时降序取两行得到 NULL、WEST，升序指定 NULLS FIRST 取一行得到 NULL。`bucket > 2` 和 LIMIT 0 均无行。`SUM(net / (net - net))` 只有显式选中执行后才报 `Divide by zero`。 |
| H804 | 14 个非法查询逐项核对 `query_bind`、`/query` 和错误码，含空投影、不匹配的分组、作用域、度量误用及禁止的语法。 |
| H805 | 空度量列表返回 `INVALID_DEFINITION`，路径 `/metric_view/definition/measures`。未引用的 `SUM(area)` 返回 `TYPE_ERROR`，路径 `/metric_view/definition/measures/0/expr`。阶段均为 `definition`。 |
| H806 | Router 和 CLI 整请求文件、整请求 stdin、分文件查询、查询 stdin 返回相同的完整 JSON，覆盖成功和缺少分组、隐藏列、SELECT DISTINCT 三种错误。 |

## 真实入口

`python3.14` 通过 `subprocess` 启动 `target/debug/metric serve --bind 127.0.0.1:0`，本次监听 `127.0.0.1:58787`。`http.client` 请求 `/healthz` 和 `/readyz` 均返回 200，就绪能力为 `compile`。比较 `POST /v1/compile` 与 `target/debug/metric compile --request -` 的完整 JSON、输出流和退出码。

- 原始双维请求及改为单维 region 的请求均为 HTTP 200、CLI 0，结果写 stdout。能力为 `semantic_compile_sql_source_v1`，计划中聚合表达式列表为空。
- 空投影、缺少 GROUP BY、隐藏列 area、裸度量 revenue、SELECT DISTINCT 依次返回 `INVALID_QUERY`、`INVALID_QUERY`、`UNKNOWN_FIELD`、`INVALID_MEASURE`、`UNSUPPORTED_SYNTAX`。阶段为 `query_bind`，路径 `/query`。
- `LIMIT 10001` 为 `RESOURCE_LIMIT/request`，路径 `/query`。定义改为 `SUM(area)` 返回 H805 同一错误。七项均为 HTTP 422、CLI 2，错误写 stderr。关闭连接并发送 SIGINT，服务退出 0。

另用 `python3.14` 循环调用 `target/debug/metric compile --request -`，基于 `grouped.json` 和 `dimension_only.json` 核对 10 项边界。表名来源的单维、带引号的别名、重复分组键和不同别名重复投影通过。SQL 来源调换维度顺序并设 `LIMIT 10000`、按未选地区为空过滤也通过。关系别名遮蔽、排序名大小写不匹配、排序序号和混用分组序号均被拒绝。

## 本地门禁

`python3 scripts/check.py` 通过，`.artifacts/check.log` 中 6 条命令均退出 0。6 项 Python 工程测试通过，9 个切片的规格检查无错误。`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --all-features --locked` 和 `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` 全部通过。Rust 测试从 89 项增至 95 项，无失败、忽略或过滤。

门禁启动后仅更新文档与规格状态。`implemented` 阶段复跑 `python3.14 scripts/check_specs.py` 和 `git diff --check` 均通过。

## 验证边界

本地 Spark `MetricViewSuite.scala` 第 452 行用序号分组，第 633 行按两个维度名称分组。008 只接受显式维度名称。未运行 Spark 差分、远端 CI、Doris、Druid 或 PrestoDB 原生执行、改写、补偿和数据损失验证。未运行性能基准，未重跑独立依赖审计，[001](../001-semantic-compile/dependencies.md) 记录的三项传递依赖停维风险仍在。
