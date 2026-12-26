# 031 验收记录

基线 `236ca66`。在 `crates/metric-cli` 运行 `../../target/debug/deps/query-44db4b02ce58ca98 --quiet`，在仓库根运行 `target/debug/deps/metric_doris-d186d4b3237157dc --quiet`、`target/debug/deps/doris_execution_parity-14e112da87ae932d --quiet`。分别通过 4、7、11 项，默认忽略 6 项容器测试。

## 环境和失败复现

2026-12-14，Darwin，Rust 1.98.1，DataFusion 55.2.0，mysql 28.0.4。仅使用现有 `apache/doris:all-in-one-4.1.3` 临时容器，单 FE、单 BE，构建 `doris-4.1.3-rc02-7126cf65d96`。每次验证 UTC、15 秒查询时限、无行截断、关闭物化视图和近似去重改写。管理员仅用于建表装载、授权、故障注入与核实会话，入口使用 `metric_reader`。

- `cargo test --workspace --all-features --locked --lib calendar_wire_contract` 在实现前报 `UnsupportedType`。等待 Cargo 锁期间尝试单独 `rustc --test`，先遇到 DataFusion 库正在重建，随后遇到 Serde 构件不匹配，未将其计入测试结果。正式验证使用 Cargo 统一解析的依赖。
- `cargo test --workspace --all-features --locked --test query --test doris_execution_parity business_policy_and_compile` 和在 `crates/metric-cli` 下执行的 `../../target/debug/deps/query-44db4b02ce58ca98 --ignored business_session_recovery --nocapture` 均在旧服务启动时得到 `Error: Configuration`。CLI 使用新增 `model` 时返回 `SOURCE_CONFIGURATION`。见 `.artifacts/031-calendar-red.log`、`.artifacts/031-red.log` 和 `.artifacts/031-recovery-red.log`。

## 专项验证

`TZ=Pacific/Auckland cargo test --workspace --all-features --locked --lib --test query --test doris_execution_parity -- --include-ignored business calendar_wire_contract rejects_invalid_inputs --test-threads=1 --nocapture` 通过 6 项。见 `.artifacts/031-business.log`。

- H3101 修改支付过滤常量、切换逻辑表、缺失支付列依据、未知模型均拒绝。真实 `metric compile` 与已启用查询的 `POST /v1/compile` 返回相同计划，绑定端口未接受连接。沿用原有零扫描测试。
- H3102 验证日期、纪元前一微秒、纽约时区绑定和无时区拒绝。DATE 协议长度 10、小数位 0，闰日加一位计数恰好 11 字节，10 字节报超限。拒绝非法闰日、零日期、夹带时间的日期。原 `week_start` 现可解码为日期，原拒绝测试改用 `day_start` 时间戳输出，仍断言 `UnsupportedType` 和零连接。
- H3103 从[订单与广告明细及手算值](../../crates/test-support/oracle/business.rs)、[日历样本](../../crates/test-support/oracle/calendar.rs)及[夏令时事件](../../crates/test-support/oracle.rs)构造同一批 Arrow 数据。先对照 DataFusion，再用真实 CLI 和 HTTP 执行异名 DUP 表上的自动 SQL。两入口各有 21 项完整成功和 2 项预期溢出。订单全局 GMV 46.01、净销售额 29.01、去重订单 3、用户 2，广告曝光 1250、点击 21、CTR 0.0168。纽约春秋分别 3、4 个事件，重复小时计 2，NULL 组计 0。两项溢出分别返回 CLI 退出 1 和 HTTP 502，错误为 `OVERFLOW/execute`，无行或服务端原文。
- H3104 两次成功请求后 `SHOW PROCESSLIST` 显示唯一且相同的只读连接号。关闭空闲连接后下一请求成功，连接号变化。将订单表换为异构明细后复用请求返回 `SCHEMA_MISMATCH/execute`，只读连接归零。恢复原表后同一服务再次成功查询。

## 独立差分

`TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 通过，81 例适配后匹配，其中 13 个预期错误。保留 37 例 `WIRE_MISMATCH`，其中本切片有 5 个订单和 11 个时间请求。Doris 协议将计数列标为可空，仍由原 `validate_result` 验证实际值和非空约束。未启用 `DORIS_STRICT_WIRE`。见 `.artifacts/031-parity.log` 和原始[业务 SQL 与参数](../020-business-metric-parity/results.txt)、[时间 SQL 与参数](../026-temporal-filter/results.txt)。

## 工程门禁

`python3 scripts/check.py` 六项全部退出 0。7 项 Python 测试、32 个切片的规格检查、格式、Clippy、212 项 Rust 测试和文档构建通过。见 `.artifacts/031-check.log`。门禁包含新增的时间边界偏移一微秒拒绝和已损失时间列拒绝，未启动数据库。另用 `git diff --check` 和本机脚本核对改动文档的相对链接及四个内置模板与独立测试模板的一致性。

显式释放预处理语句后，复用门禁生成的测试二进制逐项运行默认忽略的容器测试。

- 在 `crates/metric-cli` 运行 `TZ=Pacific/Auckland ../../target/debug/deps/query-44db4b02ce58ca98 --ignored --test-threads=1 --nocapture`，4 项通过。`.artifacts/031-query.log` 中有 23 个 `CLI HTTP MATCH`。按用例名保存 [21 份 CLI 成功响应](results.jsonl)，HTTP 逐项核对相同 schema 和行及各自的 UUID。两项溢出单独核对错误。原 030 的取消、断连、超限和会话截断保护也通过。
- 在仓库根运行 `target/debug/deps/metric_doris-d186d4b3237157dc --ignored --test-threads=1 --nocapture`，3 项通过，含独占连接取消、权限与物理表漂移、只读执行及预算，见 `.artifacts/031-doris.log`。加上 014 的独立差分，共 8 项容器测试通过。

## 边界

未改变 SQL 生成或通用后端等级，无本地补偿、降精度或自动重试业务 SQL。部署方须独立核实明细、精度与 UTC 存储。连接复用限新增业务绑定，同一绑定至多保留一个空闲连接，原 `items` 仍使用短连接。未覆盖并发 DDL、网络分区、跨进程恢复、其他构建或时区数据库。未运行远端 CI、部署、多节点、其他引擎或独立依赖审计。未新增依赖，[既有停维风险](../001-semantic-compile/dependencies.md)仍保留。
