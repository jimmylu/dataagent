# 035 验收记录

基线 `dd993c2`，2026-12-14，Darwin、Rust 1.98.1、DataFusion 55.2.0。本机临时容器 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，会话 `+00:00`，查询超时 15 秒。

## 编译与手算

`python3 scripts/check.py` 六阶段退出 0，8 项 Python、36 个规格、格式、Clippy、226 项 Rust 和文档通过。12 项容器测试单独运行。见 `.artifacts/035-check.log`。

`target/debug/deps/doris_execution_parity-14e112da87ae932d --quiet` 基线通过 19 项，忽略 1 项容器测试。实现前 `target/debug/metric compile --request crates/metric-doris/src/models/store_sales.json` 退出 2，返回 `INVALID_MEASURE/query_bind`，成功断言失败。

`cargo test --workspace --locked --all-features --no-fail-fast --test doris_execution_parity --test compile --test query -- ranking` 等待构建，实际执行时已经包含实现，3 项通过，1 项容器测试忽略。

- H3501 [手算明细](../../crates/test-support/oracle/ranking.rs) 与 DataFusion 一致。区域 1 销售额 50、30、30、20、NULL 对应名次 1、2、2、4、5。Top 2 保留三行。HAVING 去除 50 后，两个 30 并列第一，20 为连续排名第二。另覆盖全局 NULL 并列、LIMIT、空集及隐藏排序度量。
- H3502 HTTP 与四种 CLI 编译入口核对非空 int64 和错误路径。用 `target/debug/metric compile --request -` 另查重复排名、分区未分组、非整数阈值、10000 上界与限定名。走查发现将 `PARTITION BY region` 替换成 `PARTITION BY MEASURE(gmv)` 时，`INVALID_MEASURE` 断言失败，实际为 `INVALID_QUERY`。补入合同测试，先统计合法度量位置，再校验排名窗口。
- H3503 聚合复用一次 SUM，血缘指向分区和金额。模型、明细、名次的参数依次为 1、90、2。逐列注入数据损失均拒绝，排名实际为 NULL 也拒绝。

## Doris 与双入口

H3504 `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 通过 98 例，包括 13 个预期错误。46 例原始协议缺少非空标记，含全部 5 个排名计划。经逐行校验后匹配，见[自动 SQL、绑定参数与协议差异](results.txt)。Doris 原生执行窗口，外层过滤排名，无本地补偿。

H3505 在 `crates/metric-cli` 运行 `TZ=Pacific/Auckland ../../target/debug/deps/query-44db4b02ce58ca98 --ignored --test-threads=1 --nocapture`。40 个业务计划双入口结果相同，含[五个门店计划](results.jsonl)。N 改为 1 时，两个入口均在建立只读会话前拒绝。

`TZ=Pacific/Auckland target/debug/deps/metric_doris-d186d4b3237157dc --ignored --test-threads=1 --nocapture` 通过 3 项。双入口通过 8 项，严格差分通过 1 项，临时容器已清理。容器套件使用修正分区报错优先级前的构建。修正后在 `crates/metric-cli` 运行 `../../target/debug/deps/compile-f782d4879788750f ranking_compile_contract --nocapture` 通过。

通用推送保持 `Unverified`。未启用 `DORIS_STRICT_WIRE`，未测试其他构建、多节点、其他引擎和大规模排序性能。未发布、部署或重跑独立依赖审计。
