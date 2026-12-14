# 018 验收记录

2026-12-14，Cargo 1.98.1、DataFusion 55.2.0、Arrow 59.3.2，沿用锁定依赖和 PG 方言。

## 本地

- `cargo test --workspace --all-features --locked` 基线 153 项通过，默认忽略 1 项 Docker 集成。
- `cargo test --workspace --all-features --locked --test sql_source derived_measures` 在实现前 3 项失败。解析成功，旧定义绑定将合法的 `MEASURE(profit)` 和 `MEASURE(base)` 归为 `UNSUPPORTED_SYNTAX`。
- `cargo test --workspace --all-features --locked --test sql_source --test doris_sql_emitter --test compile --test doris_execution_parity` 通过 119 项，忽略 1 项集成。补充多层重复引用和聚合血缘断言后，`cargo test --workspace --all-features --locked --test sql_source --test doris_sql_emitter derived_measures` 4 项通过。
- H1801 两种来源共用 016 数据。四组毛利率依次为 33.33%、71.43%、NULL、NULL。全局重算 60.00%，空集返回 NULL，CASE 和 COALESCE 兜底得到 0。未选的溢出度量不执行。
- H1802—H1803 自环和间接环定位到闭环字段，未选定义中的未知名、错型、非法调用均按索引拒绝。展开深度 64 通过、65 拒绝。128 节点的基础度量引用 32 次通过、33 次拒绝。每层引用上层两次，第 9 层触发累计限制。输出预算独立校验。
- H1804 两个 SUM 各生成一次，均关联 `profit` 和 `margin`。生产扫描为零。成本列已损失时两种策略都拒绝候选。未提升 `Unverified`。
- H1805 Router 和四种 CLI 输入核对成功结果与环错误。`target/debug/metric compile --request crates/metric-cli/tests/fixtures/derived_measures.json` 输出可空 `decimal(23,3)` 利润和 `decimal(38,2)` 毛利率。首次辅助检查取错 `plan` 字段，按实际 `logical_plan.text` 复核，仅两个 SUM，无 MEASURE 残留。

`python3 scripts/check.py` 六项通过，含 7 项工程测试、19 个切片规格、格式、Clippy、158 项 Rust 测试和文档构建。默认忽略的 1 项 Docker 集成单独执行。

## H1806 本机 Doris

`DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture` 通过。临时镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，时区 `+00:00`，查询超时 15 秒。使用 [014 固定输入](../014-doris-execution-parity/plan.md)，[原始记录](results.txt) 保存新增自动 SQL、参数、类型、结果和错误。

适配后 26 例匹配，含 10 个预期执行错误。新增 4 例无原始协议差异。分组利润 2.006、NULL、1.005，百分比 39.98、NULL、NULL。全局利润 3.011，百分比 60.02。空集两列均为 NULL。溢出在 DataFusion 报算术错误，Doris 报 1105 的 BIGINT 越界。行数、字节、超时和取消检查通过。

原始协议仍有 4 个计数用例和 2 个 COALESCE 用例缺少非空标记，沿用已有适配，未另跑 `DORIS_STRICT_WIRE=1`。仅验证固定构建上的自动改写候选。未启用生产执行、原生直通或本地补偿。未运行独立 HTTP 进程、Spark、Druid、Presto 或远端 CI。
