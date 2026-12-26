# 015 验收记录

2026-12-14，本机 Rust 1.98.1、DataFusion 55.2.0、Arrow 59.3.2。沿用 `Cargo.lock`、PG 方言与原 profile。

## 本地验收

- 基线 `cargo test --workspace --all-features --locked` 通过 137 项，忽略 1 项 Docker 集成。
- `cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test doris_sql_emitter --test compile --test doris_execution_parity -- decimal_arithmetic checks_local_oracle` 在实现前四个目标均失败。PG 解析成功，绑定仍要求 int64。旧版 CLI 运行 `target/debug/metric compile --request crates/metric-cli/tests/fixtures/decimal_arithmetic.json` 在首个维度返回 `TYPE_ERROR`，退出 2。
- H1501—H1503 运行 `cargo test --workspace --all-features --locked --test sql_source -- decimal_arithmetic`，3 项通过。两种来源的 1.005 各乘 1、2，折后分组键为 0.85，销售额 3.015，每行减 0.01 后合计 2.995。实际计划验证 38 位正负边界、越界后抵消仍失败、SUM 宽累加抵消成功、最终超界失败、NULL 与空集。
- H1504、H1506 重跑上述四目标命令并移除测试名过滤，103 项通过。报告保留输入、宽类型与结果，区分行运算及 ROUND。检查零扫描和参数绑定。Router 与四种 CLI 输入对照[同一请求](../../crates/metric-cli/tests/fixtures/decimal_arithmetic.json)，Decimal 除法返回定义阶段类型错误。
- `python3 scripts/check.py` 六项通过，包括 7 项工程测试、16 个切片规格、格式、Clippy、142 项 Rust 测试和文档。默认忽略的 1 项集成测试单独执行。

## H1505 真实差分

`DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture`。临时本机镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，时区 `+00:00`，超时 15 秒。固定输入见 [014](../014-doris-execution-parity/plan.md)。使用自动生成的参数化 SQL，Decimal 参数按十进制文本传输。原始记录见 [results.txt](results.txt)。

首次本地错误断言预期 `precision`，实测为 `Overflowing`。修正后首次远端运行正确返回乘法溢出，驱动未识别 1105 中的 `[E-255]Arithmetic overflow`。按错误类型、乘法和目标 Decimal 精度识别后，16 例适配后全部匹配，其中 7 例核对执行错误。分组原价与折后合计为 5.017 和 4.26445，另两组分别为 NULL 与零。异位加减得到 -0.995、0.015、0.016 和 NULL。预算、超时和取消断言通过。

原始协议仍有 4 例缺少计数非空标记。未单独重跑严格原始协议模式。Doris 原生算术与显式转换仅验证这些输入，未穷尽高精度缩位及累加边界，结论保留 `Unverified`。生产执行和本地补偿未启用，原始数据损失仍阻断候选。未运行独立 HTTP 进程、Spark、Druid、Presto 或远端 CI。
