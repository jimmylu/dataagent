# 027 验收记录

2026-12-14，基线 `ecc8c14`。本机 Darwin、Rust 1.98.1、DataFusion 55.2.0、mysql 28.0.4。沿用 [014 的驱动审查](../014-doris-execution-parity/decision.md)。新增 workspace 成员 `metric-doris`，锁文件没有新增第三方包。`cargo tree --locked --offline -p metric-api -p metric-cli -e normal --prefix none` 核对两个入口均未引入 mysql 或执行库。

## 基线与失败

- `cargo test --workspace --all-features --locked --test doris_sql_emitter --test doris_execution_parity` 通过 33 项，默认忽略 Docker 1 项。
- `cargo test --workspace --all-features --locked -p metric-doris --lib` 在实现前因缺少 `Limits`、`LocalReader` 和解码接口编译失败。实现后 3 项离线测试通过。
- `target/debug/deps/metric_doris-21dd497efe42d38c --ignored --nocapture` 首次执行得到 13.7500。手写测试装载把第三行数量 7 误写成 1。已删除重复数据，改为共用 [014 明细和装载代码](../../crates/test-support/doris.rs)，修正计划中的手算过程，保留原验收值 8.5000。`cargo test --workspace --all-features --locked --lib --test doris_execution_parity` 后再次运行同一 Docker 命令通过。
- `cargo test --workspace --all-features --locked --lib -- rejects_invalid_inputs` 补测日期输出，首次得到 `Connection`。将类型校验提前到连接前，复验得到 `UnsupportedType`，本机监听端没有收到连接。

## H2701—H2703

`cargo test --workspace --all-features --locked --lib -- --include-ignored --nocapture` 中 027 的 3 项离线测试和 1 项容器测试通过。

- 配置、策略、非 UTC 目标、已知必要列损失和不支持的输出类型均在连接前拒绝。连接失败的公开错误不包含测试密码。
- 预处理参数按顺序得到整数 7 和定点文本 `1.010`。负数、38 位整数部分和类型化空参数通过，错误小数位、超出精度、指数形式和非数字被拒绝。Decimal 无浮点中转。
- 两个 NULL 和整数 0 在恰好 1 行 3 字节时可接受。多一行或少一个字节分别报 `RowLimit`、`ByteLimit`。错误行宽、无符号值、计数实际为 NULL 和小数位漂移均被拒绝。

## H2704—H2705

本机 Docker 镜像 `apache/doris:all-in-one-4.1.3`，测试管理员核对 `SHOW BACKENDS` 构建 `doris-4.1.3-rc02-7126cf65d96`。使用临时库 `readonly_lab` 和仅授予该库 `SELECT_PRIV` 的 `metric_reader`。插入空集的写权限探针被服务器拒绝。每条查询使用新连接并回读 `+00:00` 和 15 秒查询超时。见[完整请求](../../crates/metric-doris/src/items.json)与[自动 SQL、参数、原始协议和类型化结果](results.txt)。

| 场景 | 手算与只读执行结果 |
|---|---|
| 全局 | 价格 `85 / 10 = 8.5000`，金额 `1.005 + 2.006 - 1.005 = 2.006`，去重人数 2 |
| `category > 100` | 价格和金额均为 NULL，人数 0 |
| 分类升序 | 类别 1、2、NULL 的价格分别为 16.6667、5.0000、NULL |

价格保留 `decimal(23,4)`，金额保留 `decimal(22,3)`。人数的协议列缺少非空标记，按 013 校验实际值后恢复。行数和字节超限不返回部分结果。把 BIGINT 分类误声明为 Decimal 时拒绝实际协议。超出 BIGINT 和行级除零分别报 `Overflow`、`DivideByZero`。独立控制探针 `SELECT SLEEP(8)` 在 1 秒会话超时下报 `Timeout`，不计作业务查询。异常后重查全局结果一致，`SHOW PROCESSLIST` 无残留读取连接。测试后核对临时容器已释放。

`TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 复验原差分驱动，81 例适配后匹配，含 13 个预期错误，37 例原始非空标记差异保留。该驱动独立执行 DataFusion 与 Doris，覆盖范围与新读取器分别计数。

## 工程门禁

`python3 scripts/check.py` 六项命令均退出 0。7 项 Python 工程测试、28 个切片规格、格式、严格 Clippy、202 项 Rust 测试、严格 rustdoc 均通过。默认忽略的两项 Docker 测试已单独通过。`cargo fmt --all --check`、`git diff --check`、`python3.14 scripts/check_specs.py` 均通过。另用 Python 对照原始输出、占位符数量、语义 profile、共用明细与文档链接。

## 限制

只验证回环地址的固定测试库、整数和 Decimal。字节上限按值的文本长度计算，不代表网络或进程内存上限。同步驱动在丢弃结果时可能继续读取剩余行。未验证端到端总时限、主动取消新读取器、连接池、TLS、其他构建、严格原始协议、外部数据库或远端 CI。测试快照与数据由夹具保证，生产许可仍为 `Unverified`。无本地补偿，未开放 API 或 CLI 执行。
