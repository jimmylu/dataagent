# 011 本地验收

2026-12-13，基线 `57c96b6`，Darwin x86_64，Rust 1.98.1，DataFusion 55.2.0，Arrow 59.3.2，sqlparser 0.62.0。

## 基线与合同

- `cargo test --workspace --all-features --locked` 在新增测试接入前构建基线，109 项通过，详见 `.artifacts/011-baseline.log`。
- `python3.14 scripts/check_specs.py` 在 draft 和 ready 阶段均检查 12 个切片，0 个错误。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/composite_measures.json` 在旧版退出 2。`SUM(price * quantity) - SUM(cost)` 返回 `UNSUPPORTED_SYNTAX/definition`，路径 `/metric_view/definition/measures/0/expr`。

## 专项回归

- `cargo test --workspace --all-features --locked --no-fail-fast composite_measures` 最初 7 项失败。H1103 的 YAML 行内映射把 COALESCE 的逗号当成字段分隔符。为表达式加引号后复跑，6 项编译器测试均因旧版拒绝聚合组合失败，Router 成功用例收到 422。日志为 `.artifacts/011-red.log` 和 `.artifacts/011-red-fixed.log`。
- 实现后同一命令通过 7 项。`cargo test --workspace --all-features --locked --no-fail-fast` 通过 116 项。补充空值计数、整数极值、38 位缩位、小数位冲突和字节上限后重跑专项，仍通过全部 7 项。日志为 `.artifacts/011-first.log`、`.artifacts/011-workspace.log`、`.artifacts/011-extra.log`。
- 重跑基线 CLI 请求退出 0，逻辑计划中只有一个 Aggregate，销售额、成本和数量各聚合一次。利润和单价共同使用 `METRIC_AGG_0`，单价使用 `nullif` 处理零分母。无浮点类型。

## 实际计划执行

[请求夹具](../../crates/metric-cli/tests/fixtures/composite_measures.json) 固定 PG 方言、语义 profile、catalog、YAML 和查询。[执行测试](../../crates/metric-compiler/tests/sql_source/composite_measures.rs) 使用 `compile_with_source` 和 `compile_with_sources` 注入内存表，默认 `SessionContext` 执行自动编译的计划，对照 Arrow schema、精确整数系数与 NULL。

| ID | 结果 |
|---|---|
| H1101 | 表名和 SQL 两种来源均先排除成本为负的行。按加权单价降序得到 `(1,37,16.6667)`、`(2,25,5.0000)`。按第二组过滤并取一行得到 `(2,25,5.0000)`。全局利润 62，单价 `85/10 = 8.5000`，输出可空 int64 与 `decimal(23,4)`。 |
| H1102 | 正负抵消及两个相同计数相减作分母均返回 NULL。3 行、2 个非空值，`3-2*3` 为 -3，`(3-2)*3` 为 3，结果非空。5 和 NULL 的和除以非空数得 5.0000，除以总行数得 2.5000。全 NULL、全局空集的和除以计数为 NULL，分组空集无行。 |
| H1103 | LEFT JOIN 生产编译两表扫描次数为 0。4 个输出共享一个 Aggregate 中的 4 个聚合调用。全局 `SUM(net) / COUNT(DISTINCT area)` 为 21.0000，两次投影一致。两倍总额为 84，极差为 15。分组后按键得到 NULL、NULL、10.0000、20.0000。 |
| H1104 | `1/32`、`1/(-32)` 分别为 0.0313、-0.0313，`1/20001` 为零。int64 最小值除以 -1 保留正的 9223372036854775808.0000。`decimal(22,3)` 的 1 和 2 汇总后除以行数得 `decimal(36,7)` 的 1.5000000。最高精度的正负最小单位除以 2 均舍入回原值。两个 38 位整数上界相加在执行时报错。 |
| H1105 | 行级除零与乘法溢出、SUM 回转越界、聚合后加法与乘法溢出均在选中执行时报错。仅选择计数时每例均返回 2。 |
| H1106 | 未选度量也拒绝裸列、裸常量、嵌套、定义互引、窗口、错型和未知列。小数位不一致时拒绝相减。深度 64、长度 16384 字节通过，各增加 1 时为 `RESOURCE_LIMIT/request`。消费层组合为 `INVALID_MEASURE/query_bind`。 |
| H1107 | Router 与 CLI 整请求文件、整请求 stdin、分文件查询、查询 stdin 的成功响应和三类错误 JSON 一致。 |

## 真实入口

用 `python3.14` 的 `subprocess` 启动 `target/debug/metric serve --bind 127.0.0.1:0`，本次监听 `127.0.0.1:59238`。`/healthz`、`/readyz` 均返回 200，就绪能力仅有 `compile`。用 `http.client` 发送 `POST /v1/compile`，逐项对照 `target/debug/metric compile --request -` 的完整 JSON、输出流和退出码。

- 分组、全局、表名来源、CASE 条件分母、两次计数相减作分母均为 HTTP 200、CLI 0，写 stdout。单价为可空 `decimal(23,4)`，能力按来源保持不变。五个计划均只有一次销售额乘法和一个聚合节点。
- 分母改为 `quantity`、`SUM(MAX(quantity))`、`AVG(quantity)`、`SUM(hidden)` 分别得到 `UNSUPPORTED_SYNTAX`、`UNSUPPORTED_SYNTAX`、`TYPE_ERROR`、`UNKNOWN_FIELD`。阶段 `definition`，路径 `/metric_view/definition/measures/1/expr`。消费层直接相除得到 `INVALID_MEASURE/query_bind`，路径 `/query`。五项均为 HTTP 422、CLI 2，写 stderr。关闭连接并发送 SIGINT 后服务退出 0。
- 另用 `python3.14` 读取 010 夹具，将 `SUM(items)`、`COUNT(*)`、`COUNT(DISTINCT region)`、`MIN(items)`、`AVG(items)`、`AVG(net)`、`SUM(net)`、`MAX(net)` 两两组合，对四种运算符循环执行 `target/debug/metric compile --request -`。256 个组合中 92 个通过，类型与可空性符合合同，其余 164 个均为 `TYPE_ERROR/definition`，路径 `/metric_view/definition/measures/0/expr`。此遍历只检查编译与 schema。

## Decimal 类型遍历

用 `python3.14` 将 010 夹具改为表名来源 `payments`，逐一设置 `amount` 为 `decimal(p,s)`，其中 `1 ≤ p ≤ 38` 且 `0 ≤ s ≤ p`。每次用 `target/debug/metric compile --request -` 全局查询以下四个度量。

- `MAX(amount) - MIN(amount)` 扩展一位精度，上限 38。
- `SUM(amount) / COUNT(DISTINCT region)` 先对 SUM 扩精至 `min(p+10,38)`，再按剩余精度最多增加四位小数。
- `(MAX(amount) - MIN(amount)) / (SUM(items) + COUNT(*))` 按差值的精度推导商。
- `(MIN(amount) / COUNT(*)) + AVG(amount)` 先分别推导两个同小数位结果，再为加法扩精。

779 次编译的 3116 个输出均可空，名称、顺序、精度和小数位符合预期。每个逻辑计划仅有一个聚合节点、七个聚合调用，无浮点类型。遍历只检查编译、计划和 schema，实际数值由 H1104 的代表用例验证。

## 编译耗时样本

通过 `rustc --edition=2024 -L dependency=target/debug/deps --extern metric_compiler=target/debug/deps/libmetric_compiler-6bca427ff4729ca1.rlib` 链接本地 debug 库。每个 CLI 夹具先用 `CompileRequest::from_json` 解析一次，调用 `compile` 预热 10 次，随后用 `Instant` 分别计时 100 次，输入和结果通过 `std::hint::black_box`，不计响应序列化与网络。取排序后的第 50 和第 95 项。构建任务与采样并发，样本只用于复核流程，不能据此判断 release 性能或回归。

`.artifacts/011-before typed_aggregates average_measures` 的 p50/p95 依次为 3298/5755 µs、1836/2682 µs。

`.artifacts/011-after typed_aggregates average_measures composite_measures` 的 p50/p95 依次为 3214/6301 µs、1370/1732 µs、1614/1839 µs。

## 本地门禁

`python3 scripts/check.py` 通过，`.artifacts/check.log` 中六项命令均退出 0。

- `python3.14 scripts/test_harness.py` 通过 7 项工程测试，`python3.14 scripts/check_specs.py` 检查 12 个切片，0 个错误。
- `cargo fmt --all --check` 与 `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过。
- `cargo test --workspace --all-features --locked` 通过 116 项，比基线 109 项增加 7 项，无失败、忽略或过滤。
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` 成功生成三个 crate 的文档。

门禁启动后只更新了文档与规格状态。切换到 `implemented` 后，`python3.14 scripts/check_specs.py`、`git diff --check` 和 `git diff --exit-code -- Cargo.lock` 均通过。用 `python3.14` 检查 14 份变更文档中的 149 个本地链接，目标路径均存在，未验证页内锚点。新增源码、夹具和规格文件均以换行结尾，无行尾空白。未新增依赖。

## 验证边界

本地 Spark `MetricViewFactorySuite.scala` 第 349 行的用例断言 `SUM(amount * weight) / SUM(weight)` 字符串能被保存。未运行 Spark 差分、远端 CI、Doris、Druid 或 PrestoDB 原生执行、改写、补偿或数据损失验证。未运行 release 基准和独立依赖审计。[001](../001-semantic-compile/dependencies.md) 记录的三项传递依赖停维风险仍在。
