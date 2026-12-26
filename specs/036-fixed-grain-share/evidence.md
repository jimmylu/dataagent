# 036 验收记录

基线 `ec9eb0c`，2026-12-15，Darwin、Rust 1.98.1、DataFusion 55.2.0。`git ls-remote origin refs/heads/main` 和 `gh run view 49416584180 --json status,conclusion,headSha,number` 确认 035a 已推送，Quality #45 通过。036 未运行远端 CI。

## 基线和失败复现

`target/debug/deps/doris_execution_parity-14e112da87ae932d --quiet` 在基线通过 21 项，忽略容器测试 1 项。旧编译器运行 `target/debug/metric compile --request crates/metric-doris/src/models/store_lines.json` 退出 2，返回 `UNSUPPORTED_SYNTAX/query_bind`，路径 `/query`。

首次专项构建遇到模式匹配错误，修正后手算值匹配，`fixed_mean` 的 SQL 断言仍失败。AVG 逻辑输出为 `decimal(16,6)`，Doris 累加输入扩精为 `DECIMAL(38,7)`，测试改为分别核对。见 `.artifacts/036-red.log` 和 `.artifacts/036-focused.log`。

首次本机严格差分的四个新增计划均返回 `ColumnMismatch(1)`。`.artifacts/036-parity.log` 中 `store_id` 的原始标记为 `ColumnFlags(0x0)`。源表与输出合同均保留非空要求，发射器按[计划中的位置规则](plan.md)识别可补全的列。

## 业务语义

- H3601 [手算明细](../../crates/test-support/oracle/fixed.rs) 中，模型过滤排除未支付的 80，WHERE 排除门店 91 的 90。区域 1 的门店销售额为 30 和 60，占比分别为 `0.333333` 和 `0.666667`。按明细重算区域加权单价为 `11.250000`，买家精确去重为 3。另查零分母、全 NULL、NULL 区域、空集、单店过滤、最终截断、单独 FIXED 和不同分支的 COUNT 与 AVG。
- H3602 HTTP 和四种 CLI 编译入口核对输出合同和错误路径。另用 `target/debug/metric compile --request -` 检查无 WHERE、限定名、HAVING、未知维度、DISTINCT、派生度量占比、非法位置和缺失别名。
- H3603 两侧基于相同明细分别聚合，以 `<=>` 连接。按分支绑定 `[1,90,1,90]`，区域 SUM 在总额、占比和加权单价之间复用。逐列注入数据损失或仅支持近似去重时拒绝发射。调换投影顺序、列名、协议可空标记及注入意外 NULL 都有独立断言。

`cargo test --workspace --locked --all-features --no-fail-fast --test doris_execution_parity --test compile --test query -- fixed_grain` 通过 3 项，容器测试 1 项单独运行。见 `.artifacts/036-green.log`。

## Doris 与双入口

H3604 `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 通过。使用本机临时镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，会话 `+00:00`，查询超时 15 秒。102 例匹配，含 13 个预期错误，另测预算、超时与取消。50 例原始协议缺少非空标记。四个新增计划的 `store_id` 和 `regional_buyers` 均缺少该标记，校验后匹配。见[自动 SQL、参数、结果及原始协议](results.txt)。

用 Python 对照 `.artifacts/035a-parity.log` 和 `.artifacts/036-strict.log`，排除 `fixed_` 后其余 98 条 `local=`、SQL 与参数的同行记录完全相同，排序后用换行符连接的 SHA-256 为 `7eb0e780866ee07a624af51dd6f7343dbfcd89596d07425fafb02d74cb25625f`。原有 `WIRE_MISMATCH` 和 `MATCH` 记录也相同。

H3605 在 `crates/metric-cli` 运行 `TZ=Pacific/Auckland ../../target/debug/deps/query-44db4b02ce58ca98 --ignored --test-threads=1 --nocapture`。新增的 `fixed_all`、`fixed_limit`、`fixed_filtered` 和 `fixed_empty` 分别返回 7、1、1 和 0 行。CLI 和 HTTP 均核对完整 schema、值与行序，见[实测 CLI 响应](results.jsonl)。将 `store_id < 90` 改成 `store_id < 89`，两个入口均返回 `UNVERIFIED_COMBINATION`，未建立只读会话。

双入口套件通过 9 项，共 44 个业务计划匹配。用 Python 按用例名对照 `.artifacts/035a-query.log` 和 `.artifacts/036-query.log` 的 `checking` 后响应，去除随机 `query_id` 后，原有 38 条成功响应完全一致。`orders_overflow` 与 `ads_overflow` 仍按预期报错。

## 工程门禁与限制

首次 `python3 scripts/check.py` 与协议修复重叠。修复后重新运行同一命令，六阶段均退出 0。8 项 Python、38 个切片的规格检查、格式、Clippy、232 项 Rust 测试和文档构建通过，见 `.artifacts/036-final.log`。`git diff --check` 和 `python3.14 scripts/check_specs.py` 通过。

`TZ=Pacific/Auckland target/debug/deps/metric_doris-d186d4b3237157dc --ignored --test-threads=1 --nocapture` 通过 3 项，覆盖取消、许可计划和只读查询，见 `.artifacts/036-doris.log`。连同严格差分 1 项和双入口 9 项，门禁跳过的 13 项容器测试全部单独通过。结束时 `docker ps` 为空。

只验证本机构建与许可计划。Doris 直接执行两次聚合，自动 SQL 用 `<=>` 和受检 Decimal 比例改写，无本地补偿。通用推送保持 `Unverified`。未启用 `DORIS_STRICT_WIRE`，未测其他构建、多节点、其他引擎和大规模性能，未运行独立依赖审计，未发布或部署。
