# 004 本地验收

## 提交前复核（2026-12-13）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、5个切片的规格检查、fmt、Clippy（-D warnings）、68个Rust测试（2+3+3+1+2+7+0+2+3+5+12+28，含004新增7个）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文记录的68个测试一致。
- 本批004改动已本地提交，未推送远端；004状态为`implemented`。
- 限制不变：未运行远端CI、Spark差分与后端原生执行；未新增crate、未变更锁文件，未重跑独立依赖审计，001记录的3项传递依赖停维风险仍在。

本地 Darwin x86_64、Rust 1.98.1、Python 3.14，锁定 DataFusion 55.2.0、Arrow 59.3.2、sqlparser 0.62.0。`cargo tree -e features -i datafusion-functions --locked` 确认现有依赖图已启用字符串函数。编译器显式声明 DataFusion 的 `string_expressions`，没有新增 crate 或变更锁文件。

原始 SQL、catalog、PG 方言和语义 profile 见[请求夹具](../../crates/metric-cli/tests/fixtures/scalar_dimension.json)。内存输入沿用 [002 数据](../002-sql-source/spec.md#验收)，另有 H402 的五行客户数据。测试调用 `compile_with_source` 或 `compile_with_sources`，用 `SessionContext::new()` 执行实际编译的逻辑计划。

## 基线和失败复现

- `cargo test --workspace --all-features --locked -- --skip scalar_dimension` 通过原有 61 项。
- `python3.14 scripts/check_specs.py` 检查 5 个切片，0 个错误。`target/debug/metric compile --request crates/metric-cli/tests/fixtures/scalar_dimension.json` 在旧版退出 2，返回 `UNSUPPORTED_SYNTAX/definition`，路径为 `/metric_view/definition/dimensions/0/expr`。
- `cargo test --workspace --all-features --locked --no-fail-fast scalar_dimension` 在旧版 7 项失败。首次绑定实现通过 6 项，深层调用未完成，手动终止该测试进程。用 `python3.14` 替换夹具中的维度表达式，通过 `target/debug/metric compile --request -` 复现，原解析器 20 层 `upper` 超出 3 秒，63 层超出 12 秒。
- 修正[命名参数试探](plan.md#解析预算)后，同一专项命令 7 项通过。CLI 探针 1、20、63 层成功，64 和 1024 层返回 `RESOURCE_LIMIT/request`。超时只用来定位问题，未做性能基准。
- 独立重试 `target/debug/deps/sql_source-d7ec78a918c5dcf1 scalar_dimension` 和 `target/debug/deps/compile-8ee60dec9ab93a6b scalar_dimension`，编译器 6 项及跨入口 1 项再次通过。

## 逐项验收

| ID | 实际结果 |
|---|---|
| H401 | `COALESCE(UPPER(area), 'UNKNOWN')` 产生非空 utf8，收入可空、计数非空。排序后得到 `["EAST",10,1]`、`["UNKNOWN",12,2]`、`["WEST",20,2]`。生产编译和响应后两张表的扫描计数均为 0。 |
| H402 | 表名与单表投影均对 East、EAST、ÉTÉ、空串、skip 做 LOWER 并过滤 skip，按别名排序得到 `[["",1],["east",2],["été",1]]`。非空输入的 LOWER 仍报告可空。 |
| H403 | CASE 组合结果按 UNKNOWN、east、west、NULL 分组为 1、1、1、2 行。整数回退优先取 -1，布尔 FALSE 保留。`coalesce(upper(NULL), "upper"(AREA))` 保留两行 NULL 分组。 |
| H404、H405 | 错型、未知列、函数及参数形式超范围逐项比较 code、stage、path。来源、定义 filter、度量、WHEN 和消费 SELECT 中的新函数均拒绝。 |
| H406 | 深度 64、16 KiB 通过，越界一单位或 1024 层调用返回资源错误。 |
| H407 | Router 与 CLI 整请求文件、stdin、分文件查询和查询 stdin 四种方式的计划、schema、错误 JSON 一致，核对退出码与输出流。 |

## 真实入口

`python3.14` 通过 `subprocess` 启动 `target/debug/metric serve --bind 127.0.0.1:0`，本次为 `127.0.0.1:57433`。`http.client` 请求 `/healthz`、`/readyz` 均返回 200，就绪能力为 `compile`。对相同请求调用 `POST /v1/compile` 和 `target/debug/metric compile --request -`，比较完整 JSON。

- 原始请求 HTTP 200、CLI 0，计划包含 `coalesce(upper(`，能力为 `semantic_compile_sql_source_v1`。
- 将 `UPPER(area)` 的参数替换为 `net`、`amount`，分别得到 `TYPE_ERROR`、`UNKNOWN_FIELD`。HTTP 422、CLI 2，stderr 的阶段和路径均为 `definition`、`/metric_view/definition/dimensions/0/expr`。
- SIGINT 后服务退出 0。

## 本地门禁

`python3 scripts/check.py` 退出 0，`.artifacts/check.log` 的六项命令均退出 0。Python 工程测试 6 项通过，规格检查 5 个切片、0 个错误。`cargo fmt --all --check` 和 Clippy 全目标严格检查通过。`cargo test --workspace --all-features --locked` 通过 68 项，比原有 61 项多出本切片的 7 项。`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` 通过。

门禁启动后只修改了 README、`docs/PROJECT.md` 和各切片文档，没有改动代码。文档修改后重跑 `python3.14 scripts/check_specs.py`，仍为 5 个切片、0 个错误。

一次工具交接被运行环境拒绝（HTTP 409 `tool_handoff_rejected`），后台门禁进程未受影响。期间直接运行已构建的 `sql_source` 和 `compile` 测试程序，7 项再次通过。

## 未验证项

未运行远端 CI、Spark 差分、Doris / Druid / PrestoDB 原生执行、改写、本地补偿和数据损失验证。未验证跨引擎或不同语言区域的大小写等价性。未重跑独立审计，[已有 3 项停维风险](../001-semantic-compile/dependencies.md)仍在。
