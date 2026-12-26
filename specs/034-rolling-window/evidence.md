# 034 验收记录

2026-12-14，基线 `a9d23a4`。Darwin、Rust 1.98.1、DataFusion 55.2.0。本机 `apache/doris:all-in-one-4.1.3` 临时容器，构建 `doris-4.1.3-rc02-7126cf65d96`，会话 `+00:00`，查询超时 15 秒。容器测试进程使用 `TZ=Pacific/Auckland`，业务时区为纽约。

## 离线验证

基线 `target/debug/deps/doris_execution_parity-14e112da87ae932d --quiet` 通过 17 项，忽略 1 项容器测试。实现前运行 `target/debug/metric compile --request crates/metric-doris/src/models/rolling_events.json` 退出 2，`UNSUPPORTED_SYNTAX/query_bind` 定位 `/query`，成功编译断言失败。见 `.artifacts/034-baseline.log`。

`cargo test --workspace --locked --all-features --no-fail-fast --test doris_execution_parity --test compile --test query -- rolling` 等锁并重编依赖，实际运行时已经包含实现，3 项通过，1 项容器测试忽略。见 `.artifacts/034-red.log`。

- H3401 [手算明细](../../crates/test-support/oracle/rolling.rs) 与 DataFusion 结果相同。3 月 10 日包含 3 月 4 日与 2 月 10 日两个窗口下界，近 7 日与 30 日销售额为 15、28，去重人数为 2、4。次日移出端点，分别为 18、25 和 2、3。秋季两次 01:30 的同一用户只计一次。全 NULL 日金额为 NULL、人数为 0。未获准的 3 月 9 日单查为空。
- H3402 HTTP 与四种 CLI 编译入口对照通过。覆盖错误参数、比较及累计混用、空区间、下界溢出、别名、无上界、HAVING 和普通 COUNT。另用 `target/debug/metric compile --request -` 验证原始 DATE、整数金额和仅去重可编译，AVG、月粒度、SQL 来源和无日期条件均报 `INVALID_QUERY/query_bind`。
- H3403 两次扫描绑定同一物理表，日期及时区按出现顺序绑定。仅查 7 日时验证历史起点、重复引用、日期血缘、排序和 LIMIT。四列逐列注入数据损失均拒绝，近似去重目标拒绝。单窗口形状仅离线验证。

## 双入口和工程验证

H3405 在 `crates/metric-cli` 执行 `TZ=Pacific/Auckland ../../target/debug/deps/query-44db4b02ce58ca98 --ignored --test-threads=1 --nocapture`。35 个业务计划双入口匹配，含[四个新增请求](results.jsonl)。展示下界从 3 月 9 日提前到 8 日，两入口均报 `UNVERIFIED_COMBINATION`，未建立只读会话。

`python3 scripts/check.py` 六阶段退出 0，7 项 Python、35 个规格、格式、Clippy、223 项 Rust 和文档通过。加入 [H007 构建空间回归](../000-harness/evidence.md) 后重跑通过，Python 增至 8 项。见 `.artifacts/034-check.log` 和 `.artifacts/034-final.log`。

`TZ=Pacific/Auckland target/debug/deps/metric_doris-d186d4b3237157dc --ignored --test-threads=1 --nocapture` 通过 3 项，双入口通过 7 项，严格差分通过 1 项。常规门禁忽略的 11 项均已单独通过。见 `.artifacts/034-doris.log` 和 `.artifacts/034-query.log`。

范围连接和条件聚合由编译计划改写，Doris 原生执行 SUM、COUNT DISTINCT，无本地补偿。通用后端保持 `Unverified`。未验证大规模范围连接性能、多节点、其他构建或其他引擎。未发布、未部署，未重跑独立依赖审计。

## Doris 严格差分

H3404 `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 前两次在建表时报告无可用磁盘，未执行差分。临时容器采样 `SHOW BACKENDS` 显示初始化时 `TotalCapacity` 为 0，`AvailCapacity` 为 1 B。测试助手在原期限内同时等待后端存活和总容量大于零。重新构建后严格差分通过 93 例，含 13 个预期错误。41 例原始协议缺少非空标记，含本次四个计划的两列计数，经 `validate_result` 逐行验证后匹配。未启用 `DORIS_STRICT_WIRE`。见 `.artifacts/034-strict.log` 和[自动 SQL、参数与协议对照](results.txt)。
