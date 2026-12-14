# 033 验收记录

032 基线 `98fa79a`。`target/debug/deps/doris_execution_parity-14e112da87ae932d --quiet` 通过 14 项，忽略 1 项容器测试。

## 环境和失败复现

2026-12-14，Darwin，Rust 1.98.1，DataFusion 55.2.0。使用本机 `apache/doris:all-in-one-4.1.3` 临时容器，单 FE、单 BE，构建 `doris-4.1.3-rc02-7126cf65d96`。宿主测试使用 `TZ=Pacific/Auckland`，Doris 会话 `+00:00`，超时 15 秒。按纽约业务日处理 UTC 微秒明细。

- 实现前 `target/debug/metric compile --request crates/metric-doris/src/models/activity_events.json` 退出 2，报 `UNSUPPORTED_SYNTAX/query_bind`，路径 `/query`，旧编译器拒绝 SELECT 项。见 `.artifacts/033-baseline.log`。
- `cargo test --workspace --locked --all-features --no-fail-fast --test doris_execution_parity --test compile --test query -- to_date` 首次编译发现共用测试助手检查会话需要可变引用，修复后再次运行，三个编译器专项通过。分文件 CLI 测试仍使用固定模型名，报 `UNKNOWN_RELATION`，改为使用请求中的 `metric_view.name`。见 `.artifacts/033-red.log` 和 `.artifacts/033-focus.log`。

## 编译及候选

- H3301 `target/debug/deps/doris_execution_parity-14e112da87ae932d to_date` 通过 3 项。使用[十行明细与手算矩阵](../../crates/test-support/oracle/to_date.rs)。纽约 2023 年末最后一微秒仍计入 12 月，累计 30，下一微秒重置为 5，零点击时转化率为 NULL。2 月 1 日 GMV 全 NULL，当月 NULL，年累计 20。闰日合并两行 GMV 30，年累计 50，月和年转化率分别为 `3/10 = 0.3000`、`5/14 ≈ 0.3571`。3 月 2 日缺行，3 月 3 日月累计 10、年累计 60。模型过滤排除 1 月 15 日的 99，单查该日为空。见 `.artifacts/033-local.log`。
- H3302 修正测试助手后，全量门禁中 `to_date_compile_contract` 通过。HTTP 与 CLI 的完整请求文件、完整请求标准输入、分文件及分文件配合 SQL 标准输入结果一致。覆盖非法参数、混用比较、倒置日期、HAVING、缺少别名和 COUNT。另用 `target/debug/metric compile --request -` 检查无 WHERE、仅下界、SELECT 来源、月分组及 AVG，均退出 2 并报 `INVALID_QUERY/query_bind`。
- H3303 同一物理表扫描一次，三个日 SUM 派生六个累计窗口。月、年各自单独请求并重复引用时，每个候选只有一个窗口。验证日期参数顺序、首日所在月或年的起点、窗口输出血缘、排序和 LIMIT。逐列标记时间、授权条件、金额、转化数和点击数损失，均拒绝为 `DataLoss`。单窗口形状只离线测试。

## Doris 差分

H3304 `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 首次容器未在就绪期限内启动。原样重试通过，89 例匹配，其中 13 个预期错误。保留 37 例既有 `WIRE_MISMATCH`，计数列等非空约束仍由 `validate_result` 检验。四个新增计划无原始协议差异。未启用 `DORIS_STRICT_WIRE`。见 `.artifacts/033-parity.log`、`.artifacts/033-parity-retry.log` 和[自动 SQL、参数及行对照](results.txt)。

H3305 在 `crates/metric-cli` 执行 `TZ=Pacific/Auckland ../../target/debug/deps/query-44db4b02ce58ca98 --ignored --test-threads=1 --nocapture`，6 项通过。31 个 `CLI HTTP MATCH` 包含[四个累计请求的 CLI 实测结果](results.jsonl)，HTTP 逐项核对有序 schema、行及查询 ID。将 2 月 1 日提前到 1 月 31 日，两入口均返回 `UNVERIFIED_COMBINATION`，未建立只读会话。见 `.artifacts/033-query.log`。

## 工程门禁

`python3 scripts/check.py` 六项命令均退出 0。7 项 Python 测试、34 个切片规格、格式、Clippy、220 项 Rust 测试和文档构建通过。见 `.artifacts/033-check.log`。另运行 `python3.14 scripts/check_specs.py`、`git diff --check`，并用本地脚本核对改动文档相对链接及新增文件空白。

`target/debug/deps/metric_doris-d186d4b3237157dc --ignored --test-threads=1 --nocapture` 通过 3 项，见 `.artifacts/033-doris.log`。加上 H3304 严格差分和 H3305 查询回归，常规门禁忽略的 10 项容器测试均已单独通过。临时容器已清理。

## 边界

采用原生日历分区窗口，改写为先按日汇总再累计并重算派生度量，无本地补偿。通用后端保持 `Unverified`，执行限 `activity_events` 的四个固定计划。未验证其他构建、多节点、其他引擎或远端 CI，未部署。未新增依赖，未跑独立审计，[既有停维风险](../001-semantic-compile/dependencies.md)仍保留。
