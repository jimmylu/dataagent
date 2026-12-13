# 010 本地验收

2026-12-13，基线 `8ce6181`。Darwin x86_64，Rust 1.98.1，Python 3.14.8，DataFusion 55.2.0，Arrow 59.3.2，sqlparser 0.62.0。

## 规格与基线

- `python3.14 scripts/test_harness.py` 在原检查器上通过 6 项，新增的四位编号测试失败。`python3.14 scripts/check_specs.py` 同样误报 010 的 7 项映射多余。将验收编号匹配扩展到至少三位后，7 项工程测试通过，draft 阶段 11 个切片、0 个错误。测试同时覆盖四位编号缺少映射时必须失败。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/average_measures.json` 在旧版退出 2，`AVG(net)` 返回 `UNSUPPORTED_SYNTAX/definition`，路径 `/metric_view/definition/measures/0/expr`。
- `cargo test --workspace --all-features --locked` 在新增测试接入前构建基线，102 项测试通过，见 `.artifacts/010-baseline.log`。将 001 和 006 的 AVG 拒绝案例改用 `MEDIAN`，原参数形式在 H1001、H1005 中执行。`ready` 阶段复跑 `python3.14 scripts/check_specs.py`，11 个切片、0 个错误。

## 专项回归

`cargo test --workspace --all-features --locked --no-fail-fast average_measures` 在旧版上 7 项失败。5 项执行用例在定义绑定处报 `UNSUPPORTED_SYNTAX`，`AVG(area)` 应报类型错误却被当成未知聚合，Router 成功请求收到 422。实现后同一命令 7 项通过。日志为 `.artifacts/010-red.log` 与 `.artifacts/010-first.log`。

[完整请求](../../crates/metric-cli/tests/fixtures/average_measures.json) 固定 PG 方言、语义 profile、catalog、YAML 和查询。[编译器测试](../../crates/metric-compiler/tests/sql_source/average_measures.rs) 将内存表注入 `compile_with_source` 和 `compile_with_sources`，执行实际生成的计划，用 Arrow 类型、十进制整数系数和 NULL 核对预期。H1002 的全局查询指定两个目标分区，其他用例使用默认 `SessionContext`。

| ID | 本地结果 |
|---|---|
| H1001 | 表名和单表 SQL 用 `posted = TRUE` 保留 10、-2、20、7、5、NULL。原值均值 8.0000，补零后 6.6667，条件命中后翻倍的均值 30.0000。消费层只选 NULL 时为 NULL、0.0000、NULL。全局空集三列均为 NULL。均为可空 `decimal(23,4)`。 |
| H1002 | 实际物理计划含 Partial 和 Final。分区一为 10、NULL，分区二为 0、0、0、NULL。总行数 6、非空计数 4，全局均值 2.5000。按 bucket 分组、按均值升序得到 `(2,0.0000,1)`、`(1,3.3333,3)`、`(3,NULL,0)`。分组空集无行。 |
| H1003 | int64 两端分别重复两次，均值保持边界。两端共同求平均为 -0.5000。9007199254740993 与下一整数的均值为 9007199254740993.5000。±2/3 得 ±0.6667，±1/32 得 ±0.0313，±1/19999 得 ±0.0001，±1/20001 得零。 |
| H1004 | `decimal(22,3)` 的 1、NULL、0、0 得 0.3333333。`decimal(36,2)` 的 0.01、0.01、0 得 `decimal(38,4)` 的 0.0067。38 位正负极值各重复两次，均值不溢出。`decimal(38,38)` 的正负最小单位分别与零求均值，均舍入回原值。逐行舍入 1.245、1.244 后求均值为 1.245000。 |
| H1005 | LEFT JOIN 两张生产表的扫描数均为 0。`AVG(net * 2)` 得 21.0000，`COUNT(net)` 为 4。未选错误度量时 `COUNT(*)` 为 5，选中执行才报溢出或除零。 |
| H1006 | 绑定未选字段时核对错型、隐藏列、定义互引和非法调用。深度 64、长度 16384 字节通过，再增加一级或一字节均报 `RESOURCE_LIMIT/request`。直接调用 AVG 报 `UNSUPPORTED_SYNTAX/query_bind`。 |
| H1007 | Router 与 CLI 整请求文件、整请求 stdin、分文件查询和查询 stdin 对照成功响应、字符串错型与 DISTINCT 错误，完整 JSON 一致。 |

另用 `python3.14` 按每批最多 32 个度量构造表名来源，循环调用 `target/debug/metric compile --request -`。遍历 1 至 38 位、每种精度从 0 至 p 位小数，共 779 种合法 Decimal 输入。输出均可空，精度为 `min(38,p+4)`，整数位数均为 `p-s`。计划无浮点类型，能力为 `semantic_compile_v1`。此遍历仅验证编译和 schema。

从专项日志中定位测试程序，执行 `target/debug/deps/sql_source-d7ec78a918c5dcf1 --exact average_measures::merges_unequal_partitions_by_count`，连续 10 次通过。

## 真实入口

重跑基线 CLI 请求退出 0。用 `python3.14` 的 `subprocess` 启动 `target/debug/metric serve --bind 127.0.0.1:0`，本次监听 `127.0.0.1:55191`。`/healthz`、`/readyz` 均返回 200，就绪能力仅有 `compile`。`http.client` 发送 `POST /v1/compile`，逐项比较 `target/debug/metric compile --request -` 的退出码、输出流和完整 JSON。

- 原始分组、全局查询、输入改为 `decimal(38,9)`、改用 `AVG(ROUND(net,2))` 均返回 HTTP 200、CLI 0，写 stdout。金额均值依次为 `decimal(26,7)`、`decimal(26,7)`、`decimal(38,9)`、`decimal(26,6)`。件数均值均为 `decimal(23,4)`，能力均为 `semantic_compile_sql_source_v1`。
- `AVG(region)`、`AVG(DISTINCT net)`、`AVG(amount)`、`AVG(SUM(net))` 分别报 `TYPE_ERROR`、`UNSUPPORTED_SYNTAX`、`UNKNOWN_FIELD`、`UNSUPPORTED_SYNTAX`。阶段 `definition`，路径 `/metric_view/definition/measures/0/expr`。消费层 `AVG(market)` 报 `UNSUPPORTED_SYNTAX/query_bind`，路径 `/query`。5 项均为 HTTP 422、CLI 2，写 stderr。关闭连接、发送 SIGINT 后服务退出 0。

## 本地门禁

`python3 scripts/check.py` 通过，`.artifacts/check.log` 记录 6 条命令均退出 0。7 项 Python 工程测试通过，11 个切片的规格检查无错误。`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --all-features --locked`、`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` 全部通过。Rust 测试由 102 项增至 109 项，无失败、忽略或过滤。未新增依赖或修改 `Cargo.lock`。

门禁启动后仅更新文档与规格状态。切换到 `implemented` 后，`python3.14 scripts/check_specs.py`、`git diff --check`、`git diff --exit-code -- Cargo.lock` 均通过。使用 `python3.14` 检查 12 份变更文档的 127 个本地链接，目标路径均存在，未验证页内锚点。

## 验证边界

Spark 仅静态对照本地 `Average.scala`，整数与高精度 Decimal 的[差异](decision.md)已记录。未运行 Spark 差分、远端 CI、Doris、Druid 或 PrestoDB 的原生执行、改写、补偿和数据损失验证。未运行性能基准或独立依赖审计。[001](../001-semantic-compile/dependencies.md) 记录的三项传递依赖停维风险仍在。
