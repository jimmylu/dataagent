# 024 验收记录

2026-12-14。本机 Rust 1.98.1，DataFusion 55.2.0，Arrow 59.3.2，PG 方言，沿用[事件请求](../../crates/metric-cli/tests/fixtures/temporal_types.json)的语义 profile。`cargo tree --locked -e features -i arrow-array` 确认依赖已启用 `chrono-tz`。未改锁文件。

## 基线与失败

- `cargo test --workspace --all-features --locked --test semantic_compile` 通过 13 项。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/temporal_types.json` 在旧实现报 `UNSUPPORTED_TYPE/catalog`，定位 `/catalog/tables/0/columns/0/type` 的 `date`。
- `cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test compile --test doris_sql_emitter -- temporal_types` 的 4 项和 `cargo test --workspace --all-features --locked --test doris_execution_parity -- temporal_types` 的 1 项均按预期失败。目录拒绝日期，API 返回 422。
- `cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test compile --test doris_sql_emitter --test doris_execution_parity -- temporal_types emits_without_execution` 实现后首轮 6 项通过。追加聚合参数和类型化 NULL 检查后，聚合夹具的行内 YAML 将 COALESCE 的逗号解析成字段分隔符，报 `INVALID_DEFINITION`。已为 SQL 字符串加双引号。

## H2401—H2404

- 表名和 SELECT 来源保留 date、timestamp 类型和可空性。拒绝无时区、非 UTC、毫秒与纳秒 provider。拒绝未知标签、动态时区、固定偏移、非法地区、非时间点输入、混合类型和时间列数值运算。
- Router 与四种 CLI 输入一致。另用 `target/debug/metric serve --bind 127.0.0.1:0` 和 Python 3.14 对照 `POST /v1/compile` 与 `target/debug/metric compile --request -` 的完整 JSON。正常请求 HTTP 200、退出 0，输出可空 date 与非空 int64。改用 `Bad/Zone` 后 HTTP 422、退出 2，`TYPE_ERROR/definition` 定位 `/metric_view/definition/dimensions/0/expr`。服务已结束。
- 生成候选不扫描数据。纽约时区作为 Utf8 参数绑定，业务日期明细保留 `(0,1)` 血缘和目标时区。CASE 中的空值按 DATE 与 DATETIME(6) 生成。RemoteOnly 和 AllowLocal 均拒绝缺失或非 UTC 会话、已知时间列信息损失。没有启用生产下推或本地补偿。

## H2405 时间结果

修正夹具后复跑专项，6 项全部通过。另运行 `TZ=Pacific/Auckland target/debug/deps/doris_execution_parity-14e112da87ae932d --exact checks_temporal_types` 通过。使用[手工预期](plan.md)和[时间语义决策](decision.md)对照 9 个非空时间点和 1 行 NULL。

| 场景 | DataFusion 结果 |
|---|---|
| 纽约日期与时间点去重 | 3 月 9、10、11 日各 1、3、1，11 月 3 日 4，NULL 组 0 |
| UTC 日期与非空记录日 | 3 月 10、11 日各 4、1，11 月 3、4 日各 3、1，NULL 组 0 |
| 原始时间点和记录日 | 10 行，保留相邻一微秒的两对时间点，回拨的两个 01:30 分别保留，NULL 最后 |
| 业务日期为空 | 仅 1 组，时间点为 NULL，计数 0 |
| 全局空集 | 精确去重计数 0 |
| 聚合参数中取纽约日期并用记录日兜底 | 精确去重得到 4 个日期、9 个时间点 |

## H2406 本地 Doris

`DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture` 首轮 60 例匹配。增加聚合参数后，运行 `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture`，61 例适配后全部匹配，包括 13 个预期执行错误。预算、超时和取消检查通过。见[新增候选 SQL、参数、列协议和结果](results.txt)。

本地 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，会话 `+00:00`，查询超时 15 秒。直接读 DATE 和 DATETIME(6)，原始协议分别返回 DATE 和 scale 为 6 的 DATETIME。CONVERT_TZ 改写后结果同上表。全套 17 个用例存在原始协议非空标记差异，其中新增 5 例涉及 6 个计数列，沿用既有逐值校验。时间列没有协议适配。

未运行 `DORIS_STRICT_WIRE=1`、远端 CI、Druid、PrestoDB 或生产部署。未覆盖所有地区、历史时区规则及日期范围极限。生产评估仍为 `Unverified`。

## 工程检查

`python3 scripts/check.py` 六项门禁均退出 0，包括 7 项 Python 工程测试、25 个切片规格检查、格式、严格 Clippy、189 项 Rust 测试及严格 rustdoc。默认忽略的 1 项 Docker 集成测试已按 H2406 单独执行。并行排队的第二次 Cargo 差分在重新编译依赖时主动停止，未作为通过证据。`cargo fmt --all -- --check`、`python3.14 scripts/check_specs.py` 和 `git diff --check` 另行通过。
