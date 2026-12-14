# 032 验收记录

031 基线 `0b19e97`。在 `crates/metric-cli` 执行 `../../target/debug/deps/query-44db4b02ce58ca98 --quiet`，5 项通过。仓库根执行 `target/debug/deps/doris_execution_parity-14e112da87ae932d --quiet`，11 项通过。默认跳过 5 项本机容器测试。

## 环境与基线

2026-12-14，Darwin，Rust 1.98.1，DataFusion 55.2.0，Arrow 59.3.2，mysql 28.0.4。使用本机临时容器 `apache/doris:all-in-one-4.1.3`，单 FE、单 BE，构建 `doris-4.1.3-rc02-7126cf65d96`。会话为 UTC，业务日按 `America/New_York` 取值，宿主测试使用 `TZ=Pacific/Auckland`。

实施前两次运行 `target/debug/metric compile --request crates/metric-doris/src/models/period_sales.json` 均在 `/query` 拒绝 SELECT 项，返回 `UNSUPPORTED_SYNTAX/query_bind`。见 `.artifacts/032-baseline.log`。启动 `cargo test --workspace --locked --all-features --no-fail-fast --test doris_execution_parity --test compile --test query -- period_` 后，编译依赖期间完成实现。该次 3 项通过，1 项容器测试忽略，见 `.artifacts/032-red.log`。

补测 `cargo test --workspace --locked --all-features --test doris_execution_parity -- period_single_offset` 发现分期左连接误报为来源阶段，见 `.artifacts/032-offset-red.log`。修正为聚合后阶段并移除仅查历史值时多余的本期 SUM。`cargo test --workspace --locked --all-features --test doris_execution_parity -- period_` 通过 3 项，见 `.artifacts/032-offset.log`。

## 验收项

- H3201 使用[11 条手算明细](../../crates/test-support/oracle/period.rs)对照 DataFusion。纽约闰日最后一微秒计入 2 月，下一微秒计入 3 月。2 月 29 日 GMV 为 15，前日为零，环比 NULL，去年同期取 2 月 28 日的 10，同比 0.500000。3 月 3 日前一天只有未付款记录，前日值为 NULL。3 月 4 日全 NULL。3 月合计 29，前月 15，去年 33，环比 0.933333，同比 -0.121212。
- H3202 同一请求经 HTTP 编译及四种 CLI 输入得到一致结果。拒绝月中端点、倒置区间、对照年份越界、HAVING 和 COUNT，返回 `INVALID_QUERY/query_bind`。字面量参数报 `INVALID_MEASURE/query_bind`。
- H3203 本期、前期、同期只绑定一张物理表，两个聚合后左连接。对三个输入列分别注入保真损失，均返回 `DataLoss`。仅查同比或前日时，验证两次扫描、一次连接、日期参数顺序、支付条件与 `PeriodShift` 单位。只查前日时 SQL 仅含一次 SUM。单偏移加排序和 LIMIT 仅离线验证。
- H3204 `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 通过。85 例适配后匹配，含 13 个预期错误。原有 37 例 `WIRE_MISMATCH` 仍由 `validate_result` 逐行检查非空约束，未启用 `DORIS_STRICT_WIRE`。新增 4 例无原始协议差异。见 `.artifacts/032-parity-final.log` 和[本切片实际 SQL、参数与对照结果](results.txt)。
- H3205 在 `crates/metric-cli` 执行 `TZ=Pacific/Auckland ../../target/debug/deps/query-44db4b02ce58ca98 --ignored period_queries --nocapture` 通过。真实 CLI 和 HTTP 逐项核对日、月、单日及空集的 schema 与行。仅展示 3 月 1 日仍得到 `20.00 15.00 25.00 0.333333 -0.200000`。将展示起点提前一天，两入口均在建立只读会话前拒绝，返回 `UNVERIFIED_COMBINATION`。见 `.artifacts/032-query.log`。

## 工程门禁

`python3 scripts/check.py` 的六条命令均退出 0。7 项 Python 测试、33 个切片规格、格式、Clippy、216 项 Rust 测试及文档构建通过。常规门禁忽略 9 项容器测试。见 `.artifacts/032-check.log`。`python3.14 scripts/check_specs.py` 和 `git diff --check` 通过，另用本机脚本检查 11 份改动文档的相对路径，未发现缺失目标。

用 `target/debug/metric compile --request -` 补测原始非空 DATE 列。2024 年元旦按日或月取上期、闰日取同比均通过，日期键非空，对照值和增长率可空。0001 年元旦取前日、0001 年末取去年同期、月末作为月粒度端点均返回 `INVALID_QUERY/query_bind`。这 6 项仅验证编译。

门禁完成后复用生成的测试二进制，串行运行查询和执行层的容器回归。加上 H3204 的严格差分，9 项容器测试全部通过。

- 在 `crates/metric-cli` 执行 `TZ=Pacific/Auckland ../../target/debug/deps/query-44db4b02ce58ca98 --ignored --test-threads=1 --nocapture`，5 项通过。`.artifacts/032-query-final.log` 包含 27 个 `CLI HTTP MATCH`，其中本切片的[四份 CLI 实测响应](results.jsonl)与 HTTP 的 schema 和行逐项一致。
- 在仓库根执行 `target/debug/deps/metric_doris-d186d4b3237157dc --ignored --test-threads=1 --nocapture`，3 项通过，覆盖独占连接取消、绑定执行和只读查询。见 `.artifacts/032-doris.log`。

## 验证边界

编译限单表、一个日或月维度和一个 Decimal SUM。执行仅放行 `period_sales` 的四个完整计划，通用后端仍为 `Unverified`。Doris 通过原生日期运算、分期聚合和左连接改写实现，增长率沿用 016 定点计算，未启用本地补偿。未验证其他构建、多节点、其他引擎或远端 CI，未部署。未新增依赖，未重跑独立依赖审计，[既有停维风险](../001-semantic-compile/dependencies.md)仍保留。
