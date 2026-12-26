# 030 验收记录

基线 `2c326b8`。本机复跑 029 的 `metric_api-e234c851bf403946` 与 `query-48282f7dc07bd801` 测试二进制，共四项通过，一项 Docker 测试默认忽略。

2026-12-14，Darwin，Rust 1.98.1，DataFusion 55.2.0，mysql 28.0.4。本机 Docker 使用已有镜像 `apache/doris:all-in-one-4.1.3`。实际构建 `doris-4.1.3-rc02-7126cf65d96`，UTC，单 FE、单 BE。只有测试夹具使用管理员准备临时库和核对进程。

## 基线与失败复现

- `target/debug/metric serve --enable-query --bind 127.0.0.1:0` 在 029 报未知选项。`rustc --edition=2024 --test --emit metadata` 复用 029 依赖检查 `metric-doris` 新测试，报 E0425 和 E0599，缺少控制句柄和取消状态。
- 首轮 `cargo test --workspace --all-features --locked --test query -- http::` 重编译时遇到尚未完成的 `QueryResponse` 导出。单独链接测试也一度缺少正在重建的 DataFusion rlib。补齐共用响应后，`cargo test --workspace --locked --all-features --lib --test query -- --include-ignored http:: cancels_only_owned_connection --test-threads=1 --nocapture` 的三个 HTTP 测试在接入路由前均因 `--enable-query` 不可用而失败。见 `.artifacts/030-control.log`。
- 本机 `SHOW VARIABLES LIKE '%limit%'` 查到 `sql_select_limit`、`default_order_by_limit`。临时库设为 1 后 `SELECT number FROM numbers("number"="3") ORDER BY number` 只返回 0。`cargo test --workspace --all-features --locked --test query -- --ignored --nocapture http_queries_local_doris` 复现 HTTP 200 却只有 `[["1","16.6667"]]`。见 `.artifacts/030-limit-red.log`。修复后共享只读会话先核对两个值，拒绝可能静默截断的设置。测试分别改变、恢复两个全局值并复查完整三行。
- 转发夹具首次报 `WouldBlock`，显式切换接受的 socket 到阻塞模式后，在服务端连接清理期间立即检查曾看到一条只读连接。改为最多等待两秒，仍要求实际连接数归零。`.artifacts/030-proxy.log` 记录修复后真实断连和控制失败测试。

## 验收方法

- H3001、H3002 使用真实 `metric serve` 子进程和回环 TCP。`cargo test --workspace --locked --all-features --test query -- http::` 的两个普通测试通过。用暂停握手的监听器占满两个名额，检查重复标识、取消受理、断连、两秒总时限、清理期占位和恢复。504 只证明客户端等待结束。
- H3003 的 `target/debug/deps/metric_doris-d186d4b3237157dc --ignored --nocapture cancels_only_owned_connection` 通过。先观察 `SELECT SLEEP(8)` 在运行，再用同账号终止独占连接，六秒内核实目标从进程表消失，另一连接可继续查询。该 SQL 仅用于控制探针。
- H3004 在 [014 明细](../014-doris-execution-parity/plan.md) 上执行 [028 自动 SQL 和参数](../028-doris-execution-policy/results.txt)。与真实 CLI 逐项对照逻辑列、NULL 和定点字符串，见[实测响应](results.jsonl)。全局价格 8.5000、金额 2.006、人数 2，空集 NULL、NULL、0，分组价格 16.6667、5.0000、NULL。行数和字节预算失败均无部分行。测试转发器在会话初始化阶段暂停独占连接，检查断连触发控制连接、连接清零，以及控制连接失败后拒绝新任务。

## 回归

- `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 通过。`.artifacts/030-parity.log` 中适配后 81/81 匹配，包含 13 个预期错误。保留 37 例原始非空标记差异。未改变 SQL 生成、计数适配或执行许可。
- `python3 scripts/check.py` 第一次在新会话元组的格式检查处失败，改用 `Settings` 类型别名。第二次 `rejects_invalid_inputs` 发现类型检查晚于连接，日期请求得到 `Connection`。恢复在 `Conn::new` 前完成 `Output::new` 和参数检查，保留原 `UnsupportedType` 和零连接断言。
- 组合运行 `cargo test --workspace --all-features --locked --lib --test query --test doris_execution_parity -- --ignored --nocapture --test-threads=1` 触发重复编译，主动中止该次重复构建，改用门禁生成的测试二进制。手动运行 `query` 的工作目录为 `crates/metric-cli`。
- 修复后 `target/debug/deps/metric_doris-d186d4b3237157dc rejects_invalid_inputs` 通过。`python3 scripts/check.py` 六项全部退出 0，含 7 项 Python 测试、31 个切片的规格检查、格式、Clippy、210 项 Rust 测试及文档构建。见 `.artifacts/030-final.log`。六项默认忽略的 Docker 测试均已单独通过。
- `target/debug/deps/metric_doris-d186d4b3237157dc --include-ignored --test-threads=1` 通过 10 项，含三个容器测试，见 `.artifacts/030-verified-doris.log`。`../../target/debug/deps/query-44db4b02ce58ca98 --include-ignored --test-threads=1 --nocapture` 通过六项，含两个容器测试，见 `.artifacts/030-verified-query.log`。真实 HTTP 在受控暂停期间分别验证断连、DELETE 后原 POST 返回 409 和控制通道故障后拒绝新查询。另一个容器测试为独立的 014 差分。

## 依赖与边界

`cargo tree --locked --offline -i sha2 --depth 2` 确认已有 mysql_common 使用 SHA-256。令牌只保留 SHA-256 摘要，UUID 校验、Serde 编码和 Tokio 时间控制均使用已锁定版本。`cargo tree --offline -p metric-api --depth 1` 更新锁文件中的工作区依赖关系，未增加第三方包。独立的 `cargo deny --frozen check advisories` 仍报告 chrono、chrono-tz、humantime 三项停维，见 `.artifacts/030-advisories.log` 和 [001 依赖记录](../001-semantic-compile/dependencies.md)。

未运行远端 CI、远程部署、多节点或其他引擎。仅限一个本机令牌和 028 三个计划。未验证进程崩溃、FE 重启、网络分区下的跨进程清理。建立连接和获取会话身份前仍受驱动连接与读写时限约束，HTTP 超时后清理可继续占用名额。控制连接按账号、连接号、来源地址及登录时间核对目标。未确认时关闭查询准入，原离线编译仍可使用。
