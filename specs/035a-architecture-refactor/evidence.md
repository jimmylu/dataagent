# 035a 验收记录

基线 `8878f93`，Darwin、Rust 1.98.1、DataFusion 55.2.0。035 的远端 Quality #44 已通过，结论仅适用于该提交。

## 走查结果

`git diff 0b19e97...8878f93 -- crates` 和各模块调用关系见[走查与设计](plan.md)。`metric-compiler/src/lib.rs` 从 505 行减少到 218 行。外部入口、响应和错误类型留在 crate 根。私有 `planner` 管理源表、聚合去重、计划生成和输出合同检查。`query::Analysis` 汇总查询所需的比较分支、历史范围和排名限制。累计和滚动共用借用日期表达式的 `BusinessDays`。Doris 复用窗口表达式分类结果来定位排名列。

## 行为基线

`cargo test --workspace --locked --all-features --test analysis` 首次通过 2 项。H3512 把单宽度与双宽度的完整参数作等值比较，双宽度的条件聚合多绑定一次时区。修正测试后在原生产代码上通过 3 项，重构后重跑同样通过。见 `.artifacts/035a-baseline.log`、`.artifacts/035a-before.log` 和 `.artifacts/035a-after.log`。

- H3511 覆盖四种分析与普通度量共用、12 种混用顺序、重复排名及月粒度限制。
- H3512 同一组度量调换投影顺序，完整参数一致。单独或同时展示较长窗口时，2024-03-01 的 30 日历史起于 2 月 1 日，YTD 起于 1 月 1 日。物理表引用次数分别为 2 和 1。
- H3513 将连续排名放在第一列，协议可空但实际非空时通过。实际 NULL 返回 `UnexpectedNull`，修改日期列可空性返回 `ColumnMismatch(1)`。

## H3514 严格差分和双入口

使用 `apache/doris:all-in-one-4.1.3` 本机临时容器，构建 `doris-4.1.3-rc02-7126cf65d96`，会话 `+00:00`。容器测试串行执行，结束后 `docker ps` 为空。

- `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 通过 1 项，98 例全部匹配，含 13 例预期错误。用 Python 分别排序并比较 `.artifacts/035-parity.log` 和 `.artifacts/035a-parity.log` 中的 `local=` 与 `sql=` 同行记录、`WIRE_MISMATCH` 记录和 `MATCH` 记录。98 条自动 SQL、参数与本地结果记录逐条相同，按换行符连接后的 SHA-256 为 `7eb0e780866ee07a624af51dd6f7343dbfcd89596d07425fafb02d74cb25625f`。46 条协议非空标记差异相同。
- 在 `crates/metric-cli` 运行 `TZ=Pacific/Auckland ../../target/debug/deps/query-44db4b02ce58ca98 --ignored --test-threads=1 --nocapture` 通过 8 项。按 `checking` 后的用例名比较 `.artifacts/035-query.log` 和 `.artifacts/035a-query.log`，38 条结果去除随机 `query_id` 后完全相同。`orders_overflow` 和 `ads_overflow` 两条预期错误均有双入口匹配记录。
- `TZ=Pacific/Auckland target/debug/deps/metric_doris-d186d4b3237157dc --ignored --test-threads=1 --nocapture` 通过 3 项，见 `.artifacts/035a-doris.log`。

`python3 scripts/check.py` 六阶段均退出 0，8 项 Python、37 份规格、格式、Clippy、229 项 Rust 和文档通过。门禁忽略的 12 项容器测试已全部单独通过。见 `.artifacts/035a-check.log`。

保留[原有 Doris 实测范围](../035-ranking-top-n/evidence.md)和通用 `Unverified` 结论。未启用 `DORIS_STRICT_WIRE`，未验证其他引擎、构建、多节点或性能。035a 未运行远端 CI，未发布、部署或执行独立依赖审计。
