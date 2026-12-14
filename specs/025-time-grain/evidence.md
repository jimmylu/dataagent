# 025 验收记录

2026-12-14。Rust 1.98.1、DataFusion 55.2.0、Arrow 59.3.2，沿用[完整请求](../../crates/metric-cli/tests/fixtures/time_grain.json)的 PostgreSQL 方言与语义 profile，未增加依赖。见[设计及手工基准](plan.md)和[明细输入](../../crates/metric-compiler/tests/parity/calendar.rs)。

## 基线与失败

- `cargo test --workspace --all-features --locked --test sql_source --test doris_execution_parity -- temporal_types` 通过 3 项。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/time_grain.json` 在旧实现解析成功，绑定 `DATE_TRUNC('week', recorded_on)` 时返回 `UNSUPPORTED_SYNTAX/definition`，路径 `/metric_view/definition/dimensions/0/expr`。
- `cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test compile --test doris_sql_emitter --test doris_execution_parity -- time_grain` 在接入绑定器前有 5 项失败，API 返回 422，Rust 编译入口均拒绝分桶。

## H2501—H2504

`cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test compile --test doris_sql_emitter --test doris_execution_parity -- time_grain emits_without_execution` 通过 6 项。

- 表名和 SELECT 来源均执行通过。混合大小写 `WeEk` 和 COALESCE 组合的非空日期保留类型与可空性。1500-02-28、2021-01-01、2500-12-31 的周起点分别为 1500-02-26、2020-12-28、2500-12-27。相应日期零点后一微秒的日桶返回 UTC 零点。Date32 最大值按周计算、微秒最小值回推午夜均在执行时报告越界。
- 未使用维度及度量中的错误仍定位到具体 `expr`。非法粒度、类型、参数形式、隐藏字段、窗口、来源 SQL 及消费查询中的直接函数调用均拒绝。
- Router 与四种 CLI 输入一致。另用 `target/debug/metric serve --bind 127.0.0.1:0` 和 Python 3.14 比较 `POST /v1/compile` 与 `target/debug/metric compile --request -` 的完整 JSON。正常请求 HTTP 200、退出 0，输出 `week_start` 可空 date 和 `events` 非空 int64。将首个粒度换成 `hour` 后 HTTP 422、退出 2，`TYPE_ERROR/definition` 定位 `/metric_view/definition/dimensions/0/expr`。服务已结束。
- 候选保留周与年两个独立操作、时间点列 `(0,1)` 血缘、可空性和嵌套业务时区操作。纽约时区绑定为 Utf8 参数。两种策略都允许丢失未用日期列，拒绝丢失所需时间点列和非 UTC 会话。生产生成零扫描，无本地补偿执行。

## H2505—H2506

`TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 单独运行专项构建的本地 Docker 测试。镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，会话 `+00:00`，查询超时 15 秒。可用 `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture` 重建并执行。

| 用例 | 手算、DataFusion 与 Doris 共同结果 |
|---|---|
| UTC 日与年 | 负 1 微秒归 1969-12-31，闰日保留。1969、2020、2021、2024 年各 1、1、3、4 行 |
| 日期周与纽约周 | 2020-12-28 所在周分别为 3、4 行，纽约当地 1 月 3 日仍属于前一周 |
| 日期月 | 2024 年 2、3、4 月分别为 1、1、2 行 |
| 日期季度与纽约季度 | 2024 年前两季度按记录日为 2、2 行，按纽约当地日期为 3、1 行 |
| 周去重与空集 | 全局 6 个非空周，空集返回 0 |

全套 70 例适配后匹配，包括 13 个预期执行错误。预算、超时和取消检查通过。26 例有原始协议非空标记差异，新增 9 例均为直接计数列，按既有规则逐值校验。日期列协议为 DATE，时间点列为 scale 6 的 DATETIME。NULL 独立分组排在最后，非空计数为 0。见[自动生成 SQL、参数、协议及结果](results.txt)。

未运行 `DORIS_STRICT_WIRE=1`、远端 CI、Druid、PrestoDB 或生产部署。1500 年、2500 年和越界用例仅在本地 DataFusion 执行。未证明所有历史时区或后端日期范围等价。生产评估保留 `Unverified`。

## 工程门禁

`python3 scripts/check.py` 六项命令均退出 0。7 项 Python 工程测试、26 个切片规格、格式、严格 Clippy、194 项 Rust 测试与严格 rustdoc 均通过。默认忽略的 1 项 Docker 集成测试已单独执行。另运行 `cargo fmt --all -- --check`、`python3.14 scripts/check_specs.py` 和 `git diff --check` 通过。用 Python 3.14 复核保存的 9 组行值一致，协议差异仅涉及计数列的非空标记。
