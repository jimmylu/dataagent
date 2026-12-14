# 017 验收记录

2026-12-14，本机 Cargo 1.98.1、DataFusion 55.2.0、Arrow 59.3.2。沿用锁定依赖、PG 方言和现有 profile。

## 本地

- 基线 `cargo test --workspace --all-features --locked` 通过 147 项，忽略 1 项 Docker 集成。旧 CLI `target/debug/metric compile --request crates/metric-cli/tests/fixtures/aggregate_scalars.json` 在定义绑定阶段拒绝外层 ROUND。
- `cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test compile --test doris_sql_emitter --test doris_execution_parity -- aggregate_scalars checks_local_oracle` 首次四个目标均失败。PG 解析已通过，绑定拒绝 ROUND 和 CASE。实现后首次复跑通过 6 项。
- H1701—H1703 `cargo test --workspace --all-features --locked --test sql_source -- aggregate_scalars` 首次发现 `COUNT(*) / 100` 的 NULLIF 在执行计划中被消去，实际结果非空。非零整数常量分母改为直接除，保留分子可空性。两种来源输入 1.005、2.005、NULL，最大单笔占比 66.61%，合计后舍入为 3.01，逐笔舍入后合计为 3.02。另核对空集、未命中分支、全 NULL、零分母、错误路径和受检溢出。
- H1704 `cargo test --workspace --all-features --locked --test doris_sql_emitter -- aggregate_scalars`。复现并修正 `ROUND(MAX(amount),2)` 将 MAX 结果误报为 Decimal256 的问题，宽转换属于外层计算。复验 2 项通过，包括类型、参数顺序、复用、真实 NULL 和错误元数据的拒绝。全量门禁另检查生产零扫描和 `Unverified`。
- H1705 [同一请求](../../crates/metric-cli/tests/fixtures/aggregate_scalars.json) 通过 Router 和四种 CLI 入口。COALESCE 输出为非空 `decimal(22,2)`，兜底值 `0.001` 无法精确表示，返回 `TYPE_ERROR/definition`。

`python3 scripts/check.py` 六项通过，含 7 项工程测试、18 个切片规格、格式、Clippy、153 项 Rust 测试和文档构建。默认忽略的 1 项 Docker 集成已单独执行。

## H1706 本机 Doris

执行 `DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture`。临时镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，时区 `+00:00`，查询超时 15 秒。复用 [014 明细与过滤](../014-doris-execution-parity/plan.md)。[原始记录](results.txt) 包含自动 SQL、参数、类型、值和错误。

分组首行得到 60.02、3.01 和 3.011。全局空集为 NULL、0.00 和 NULL。首次执行分组与空集均缺少 COALESCE 非空标记，其他值和精度匹配。复现 `ColumnMismatch` 后增加限定修复。只对直接输出且末参数为非空数值常量的聚合后 COALESCE，按绑定位置恢复非空性并核验所有行。保留直接计数原规则。

最终 22 例适配后全部匹配，包含 9 个执行错误。新增整数溢出为 1105 的 `[INVALID_ARGUMENT]` BIGINT 越界。预算、超时和取消检查通过。原始协议仍有 4 个计数和 2 个 COALESCE 用例的差异。未另跑 `DORIS_STRICT_WIRE=1`。只验证上述原生函数和定点改写组合，未穷尽嵌套分支及极值，未提升后端证据等级。生产执行和本地补偿未启用，原始数据丢失仍阻断候选。未运行独立 HTTP 进程、Spark、Druid、Presto 或远端 CI。
