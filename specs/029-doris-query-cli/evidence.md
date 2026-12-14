# 029 验收记录

2026-12-14，基线 `3886a77`，本机 Darwin、Rust 1.98.1、DataFusion 55.2.0、mysql 28.0.4。

## 基线与失败测试

- 从 `target/debug/deps` 复跑 `cli-fa6fd198a30649a9 --quiet`、`compile-0c26b97dd154ec34 --quiet` 和 `metric_doris-21dd497efe42d38c --quiet`，分别通过 2、26、6 项。编译合同首次从仓库根运行时一个相对路径找不到文件，从 Cargo 使用的 `crates/metric-cli` 工作目录重跑通过。
- `target/debug/metric query --source local --request crates/metric-doris/src/items.json` 在实现前退出 2，报告未知子命令。以 028 的已编译依赖运行 `rustc --edition=2024 --test --emit metadata` 检查 `crates/metric-doris/src/lib.rs`，新增测试报 E0599，缺少 `QueryResult::text_rows`。
- `cargo test --workspace --all-features --locked --test query` 首轮遇到 Clap 参数组重名，两个子进程退出 101。`target/debug/metric query --help` 复现 `Inputs` 重名，将外层改为 `QueryArgs`。见 `.artifacts/029-red.log`。
- `cargo test --workspace --all-features --locked --lib -- encodes_lossless_rows` 通过。H2903 检查 int64 两端、38 位定点数、负数尾零、NULL、纪元前日历日期和 UTC 正负一微秒，拒绝浮点、缺失时区、日期越界和小数位不符。见 `.artifacts/029-encoding-red.log`。

## 依赖

`cargo tree --locked --offline -i uuid -e features` 确认已有 UUID 1.29.3 及 v4 特性。`cargo tree --locked --offline -p metric-cli -e normal --depth 1` 和 `cargo tree --locked --offline -p metric-api -e normal --prefix none` 确认 CLI 依赖执行库，API 仍无 mysql。部署配置和输出使用已有 Serde，日期转换沿用 Arrow。锁文件只增加 CLI 依赖关系。`cargo deny --frozen check advisories` 离线核对仍因 chrono、chrono-tz、humantime 三项已知停维公告失败，未报告 UUID 或 Serde 停维，见 `.artifacts/029-advisories.log` 和 [001 审计](../001-semantic-compile/dependencies.md)。

## H2901、H2902、H2904 子进程验收

`cargo test --workspace --all-features --locked --test query -- --include-ignored --nocapture --test-threads=1` 通过三项，见 `.artifacts/029-doris.log` 和[六次成功响应](results.jsonl)。`target/debug/metric query --help` 复验显示数据源和两组输入参数。

- 缺少数据源、额外地址及密码参数、混合两种输入、请求夹带目标、超过 256 KiB 均退出 2。即使注入错误查询配置，原 `compile` 仍成功返回计划。
- 未配置数据源退出 1。未知别名、缺少明细依据、已丢失粒度、修改过滤常量及引用未知度量退出 2。上述策略拒绝均未连接本机监听端口。释放监听后有效计划连接失败退出 1。错误输出逐个核对完整 JSON，只有 UUID、错误码、阶段，stdout 为空。
- 本机镜像 `apache/doris:all-in-one-4.1.3`，实际构建 `doris-4.1.3-rc02-7126cf65d96`，UTC `+00:00`，15 秒语句时限，10 行、1024 字节。管理员装载 [014 明细](../014-doris-execution-parity/plan.md)，`metric_reader` 只有 `readonly_lab.sales_detail` 表的查询授权。执行沿用 [028 自动 SQL、参数及协议核对](../028-doris-execution-policy/results.txt)。
- 完整请求文件、完整请求 stdin、分文件查询、分文件查询 stdin 各得到 `[["8.5000","2.006","2"]]`，精确匹配逻辑 schema 和非空计数。空集为 `[[null,null,"0"]]`。将行数、字节上限分别降至 1，得到 `ROW_LIMIT`、`BYTE_LIMIT` 和退出 1，stdout 均为空。恢复后分组结果依次为 `[["1","16.6667"],["2","5.0000"],[null,null]]`。六次调用标识各异。

## 只读与语义回归

- `target/debug/deps/metric_doris-21dd497efe42d38c --ignored --nocapture --test-threads=1` 通过两项，含只读、撤权、漂移、超时、溢出及预算，见 `.artifacts/029-readonly.log`。
- `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 通过，见 `.artifacts/029-parity.log`。原候选适配后 81/81 匹配，含 13 个预期错误。37 项原始协议非空标记差异保留。此回归不扩大 CLI 执行许可。

## 工程门禁

`python3 scripts/check.py` 六个命令退出码均为 0。通过 7 项 Python 测试、30 个切片规格、格式检查、Clippy、208 项 Rust 测试与文档构建。默认忽略的四项容器测试已分别执行通过。见 `.artifacts/029-check.log` 和 `.artifacts/check.log`。`git diff --check` 通过。

## 限制

进程环境和上游保真声明由受信部署方控制。仅开放本机三个 `items` 计划，`query_id` 只用于应用关联。日期、时间点只验证传输编码。未执行远端 CI、远程部署、多引擎或本地补偿。HTTP 查询、主动取消和端到端总时限留给 030。
