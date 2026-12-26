# 037 验收记录

基线 `5e19489`，2026-12-15，Darwin、Rust 1.98.1、DataFusion 55.2.0。036 已推送，Quality #46 通过。

## 基线和专项验证

`target/debug/deps/doris_execution_parity-14e112da87ae932d --quiet` 在基线通过 23 项，忽略容器测试 1 项。实现前运行 `target/debug/metric compile --request crates/metric-doris/src/models/inventory_snapshots.json` 退出 2，返回 `UNSUPPORTED_SYNTAX/query_bind`，路径 `/query`。`cargo test --workspace --all-features --locked --test compile -- closing_sum_compile_contract` 的构建与实现重叠，实际通过，旧编译器的结果用于确认缺口。

`cargo test --workspace --locked --all-features --no-fail-fast --test doris_execution_parity --test compile --test query -- closing_sum` 通过 5 项，含两个测试程序各自运行的分片状态测试。忽略的双入口测试单独运行。见 `.artifacts/037-focused.log`。

- H3701 [12 行明细](../../crates/test-support/oracle/closing.rs) 分别按 1 至 12 行分片，逆序合并各实体末日状态。闰日同仓两行合计 7 件，未审批快照不参与。区域 1 合计 12 件、余额 `12.60`，区域 2 末日全 NULL，NULL 区域有 2 件、余额 `-1.25`。全局 14 件、余额 `11.35`。手算与 DataFusion 对照还覆盖提前截止、两种空集和无 WHERE 按仓库分组。
- H3702 HTTP 和 CLI 编译合同核对类型、可空性、限定名、别名和非法组合。另用 `target/debug/metric compile --request -` 验证关系别名和 LIMIT 可编译。混用不同实体或日期维度、使用月粒度或混入普通度量返回 `INVALID_QUERY`，引用隐藏列 `approved` 返回 `UNKNOWN_FIELD`，均定位 `query_bind` 的 `/query`。
- H3703 自动 SQL 只引用一次物理表，两个 SUM 共用一个 MAX 窗口。窗口在明细阶段依赖区域、仓库和日期，绑定顺序为审批值、起始日、排他上界。逐列注入信息丢失或丢失明细粒度均返回 `DataLoss`。

## Doris 与双入口

H3704 `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 通过。临时镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，会话 `+00:00`。107 例匹配，含 13 个预期错误，另测超时和取消。50 个旧用例的原始协议缺少非空标记。新增 5 例的原始协议均匹配，见[自动 SQL、参数与结果](results.txt)。

用 Python 对照 `.artifacts/036-strict.log` 和 `.artifacts/037-strict.log`，排除 `closing_` 后按行排序。原有 102 条 `local=` 连同 SQL 和参数、102 条 `MATCH`、50 条 `WIRE_MISMATCH` 完全一致。

H3705 在 `crates/metric-cli` 运行 `TZ=Pacific/Auckland ../../target/debug/deps/query-44db4b02ce58ca98 --ignored --test-threads=1 --nocapture`，10 项通过，49 个业务计划匹配。五个新增计划分别返回 3、1、3、1、0 行，见[实测 CLI 响应](results.jsonl)。将上界改为 `2024-03-04` 时 CLI 与 HTTP 均拒绝执行。对照 `.artifacts/036-query.log` 和 `.artifacts/037-query.log`，按名称匹配并移除随机 `query_id`，原有 42 条成功响应完全一致。

## 工程门禁与验证边界

`python3 scripts/check.py` 六阶段均退出 0。8 项 Python 测试、39 个切片规格、格式、Clippy、237 项 Rust 测试及文档构建通过，见 `.artifacts/037-check.log`。`TZ=Pacific/Auckland target/debug/deps/metric_doris-d186d4b3237157dc --ignored --test-threads=1 --nocapture` 通过 3 项，见 `.artifacts/037-doris.log`。连同严格差分和 CLI/HTTP，共 14 项默认忽略的测试全部单独通过。

`git diff --check`、`git diff --cached --check`、`cargo fmt --all --check` 和 `python3.14 scripts/check_specs.py` 通过。提交前未运行 037 远端 CI 或独立依赖审计。

只验证本机固定构建和许可计划。Doris 原生窗口后过滤并重聚合，无本地补偿。分片状态仅作测试对照。通用推送保持 `Unverified`。未启用 `DORIS_STRICT_WIRE`，未测其他构建、多节点、其他引擎、大规模性能或自动预聚合匹配，未发布或部署。
