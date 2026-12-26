# 016 验收记录

2026-12-14，本机 Cargo 1.98.1、DataFusion 55.2.0、Arrow 59.3.2。沿用 `Cargo.lock`、PG 方言和原 profile。

## 本地

- 基线 `cargo test --workspace --all-features --locked` 通过 142 项，默认忽略 1 项 Docker 集成。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/decimal_ratios.json` 在实现前返回 `TYPE_ERROR/definition`，拒绝 `decimal(23,3) / decimal(22,3)`。
- `cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test doris_sql_emitter --test compile --test doris_execution_parity -- decimal_ratios checks_local_oracle` 在实现前四个目标均失败，包含整数除以 AVG 以及满精度 SUM 的比例。实现后首次重跑通过 5 项。
- H1601、H1602 运行 `cargo test --workspace --all-features --locked --test sql_source -- decimal_ratios`，最初 2 项通过。按销售额和成本分别为 (3,2)、(7,2) 的两组得到 0.333333、0.714286，抵消和全空组均为 NULL。全局从原始聚合重算得到 0.600000，过滤后全局空集返回 NULL。实际执行覆盖正负中点、相邻值、极小分母、不同小数位及越界。
- H1603、H1605 同一[毛利率请求](../../crates/metric-cli/tests/fixtures/decimal_ratios.json) 核对 Ratio 阶段、输入、宽类型、结果和约束，SQL 只生成两个 SUM。Router 与四种 CLI 输入核对 `decimal(38,6)` 及行级除法的 `TYPE_ERROR`。

## 全量门禁

首次 `python3 scripts/check.py` 在旧 CLI 组合测试中遇到 `AVG(quantity)` 分母返回 200、旧预期为 422。改为核对成功类型，并用 `AVG(quantity) + COUNT(*)` 保留错型拒绝断言。复跑六项通过，包括 7 项工程测试、17 个切片规格、格式、Clippy、147 项 Rust 测试和文档。H1602 增补的 `decimal_ratios_scale_before_division` 验证跨 38 位小数的扩位溢出、NULL 和零分母短路。默认忽略的 1 项集成测试单独执行。

## H1604 本机 Doris

执行 `DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture`。临时镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，时区 `+00:00`，超时 15 秒。沿用 [014 数据](../014-doris-execution-parity/plan.md)。见[自动 SQL、参数、类型、实际值及错误](results.txt)。

候选使用 `enable_decimal256=true` 和严格转换。分子扩为 `DECIMAL(44,max(6,sa))`，保留输入小数位及完整整数范围，除以 `NULLIF` 保护的分母后回转 `DECIMAL(38,6)`。首次运行只有商越界未匹配，Doris 返回 1105 和 `[E-255]Arithmetic overflow when converting value`。驱动补充 Decimal 转到 `(38,6)` 的该类错误识别，并增加略低于中点的 `1 / 2000001`。

复验 19 例适配后均匹配，含 8 例预期执行错误。分组比例 0.399841、NULL、NULL，全局 0.600159。负中点得 -0.000001，中点下方得 0.000000。预算、超时和取消检查通过。原始协议仍有 4 例缺少计数非空标记，未单独要求严格原始协议匹配。

只验证上述自动改写和原生运算的组合。未穷尽 Doris 极端精度、缩位和累加范围。报告保留 `Unverified`，无生产执行或本地补偿。必要数据丢失仍阻断候选。未运行独立 HTTP 进程、Spark、Druid、Presto 或远端 CI。
