# 012 本地验证记录

基线 `3b32b5f`。Darwin x86_64，Rust 1.98.1，DataFusion 55.2.0。以下分开记录规划与实施期间的验证。

## 既有计划与样例

- 读取 `validation/backends/report.json` 和 `validation/backends/run.py`，核对 Doris 服务构建号、会话时区、整数除法、NULL 排序和去重探针。范围见[决策](decision.md)。未复跑容器。
- 用 `target/debug/metric compile --request crates/metric-cli/tests/fixtures/<name>.json` 依次运行 `arithmetic_dimension`、`decimal_semantics`、`average_measures`、`composite_measures` 和 `dimension_only`，均退出 0。观察到行级 `checked_div`、ROUND 的缩位转换、AVG 的扩精转换、三个共享或独立的 SUM 和无度量分组。
- 用 `python3.14` 读取现有 JSON 并调用 `target/debug/metric compile --request -`，10 个变体均退出 0 且 `diagnostics` 为空。包括纯维度加消费过滤及 LIMIT，SUM 和 AVG 各改用 `decimal(38,38)`，利润升序、降序、降序显式 NULL 末尾三种排序，表名来源的分组与全局单价，整数精确去重及取消选择该度量。全局单价为可空 `decimal(23,4)`，38 位 SUM 和 AVG 均为可空 `decimal(38,38)`。

- 另用同一命令检查 011 SQL 来源的全局单价，保留和去掉 `filter: cost >= 0` 均编译成功。两个来源投影均包含 `items.cost`，只有前者在过滤阶段消费成本。两者输出 schema 相同。此对照用于设计依赖追踪测试。

## 规划阶段本地检查

`python3.14 scripts/check_specs.py` 检查 13 个切片，0 个错误。`python3 scripts/check.py` 六项命令退出码均为 0，记录在 `.artifacts/check.log` 与 `.artifacts/012-design-check.log`。

- `python3.14 scripts/test_harness.py` 通过 7 项，切片规格复检通过。
- `cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过。
- `cargo test --workspace --all-features --locked` 通过 116 项既有 Rust 测试。`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` 通过。
- `git diff --check` 通过。`git diff --exit-code HEAD -- crates Cargo.toml Cargo.lock scripts` 确认规划阶段未修改实现、依赖和门禁脚本。

## 实施与专项回归

- `cargo test --workspace --all-features --locked` 建立基线，116 项通过。新增测试后先用 `rustc --test --edition=2024 --emit=metadata` 链接基线库，随后 `cargo test -p metric-compiler --locked --test backend_capabilities` 确认 E0432 和 E0599，缺少 `metric_compiler::backend` 模块及 `assess_backend` 方法。见 `.artifacts/012-baseline.log`、`.artifacts/012-red.log`。
- 实现后用 `rustc` 直接链接本地依赖运行测试，再用 Cargo 复核。上述集成测试命令通过 7 项，`cargo test -p metric-compiler --locked --lib backend::tests` 通过 1 项，`cargo test -p metric-compiler --locked --test sql_source` 通过 68 项。见 `.artifacts/012-first.log`、`.artifacts/012-unit.log`、`.artifacts/012-source.log`。
- 追加边界后 `cargo test -p metric-compiler --locked --test backend_capabilities distinguishes_lost_inputs` 复现 Druid 误用 Doris 近似去重限制，实际 `Unsupported`，预期 `Unverified`。将限制放入构建与会话匹配分支，补充本地候选的读取前提。`cargo test -p metric-compiler --locked --test backend_capabilities --lib` 通过 8 项。再加重复输出与零分母后集成测试仍通过 7 项。见 `.artifacts/012-local-red.log`、`.artifacts/012-extra.log`、`.artifacts/012-repeat.log`。
- `cargo test -p metric-cli --locked --test compile` 通过 14 项，`cargo test -p metric-api --locked` 通过 8 项。见 `.artifacts/012-cli.log`、`.artifacts/012-api.log`。

## 验收结果

使用[计划中的夹具与输入](plan.md)、原始 PG 方言和 `SEMANTIC_PROFILE`。测试位置见[映射](spec.toml)。

| ID | 观察结果 |
|---|---|
| H1201 | 表名和 SQL 来源的报告重复生成一致。原计划、完整编译响应和空诊断不变，扫描为 0。未知度量仍报 `INVALID_MEASURE/query_bind`，路径 `/query`。 |
| H1202 | 交换 catalog 两表顺序后仍定位正确的 JOIN 键。三层过滤依次依赖 posted、amount、amount。右表 region 经 LEFT JOIN 可空。纯维度查询无 SUM，去掉 region 后该列失真不影响判断，JOIN 键丢失仍阻断。 |
| H1203 | 行级受检除法标注向零截断、溢出和除零错误。销售额 SUM 和乘法关联 profit、price。只选两次单价时两个 SUM 均共享，修改未选利润表达式不影响报告。定点比例有零分母返回 NULL 和中点远离零条件。 |
| H1204 | `decimal(22,3)` 的 ROUND、SUM、AVG 输出分别为 `(22,2)`、`(32,3)`、`(26,7)`，后两者的内部输入为 Decimal256(76,3) 和 (76,4)。`decimal(38,38)` 的 SUM、AVG 保留原精度。整数 AVG 输出 `(23,4)`。 |
| H1205 | 匹配构建和时区才出现探针提示。对可空整数升序 NULL 末尾提示 `null_sort`，其他三种排序变体无该提示。构建不符、设置缺失、时区不匹配、其他引擎均未套用。 |
| H1206 | 精确去重只有近似远端算法时，纯远端无法满足，允许本地且明细可读时保留候选，结论仍未验证。确认原始键、金额或行数已丢失时为数据损失。只查单价时保留成本过滤仍需要成本列。 |
| H1207 | 测试专用证据覆盖六种归并结论及两种策略。操作均通过而组合未验证时不放行。未知算子、数据损失与有损算法的原因同时保留。 |
| H1208 | 用 `compile_with_source` 注入 011 内存数据，评估前后均在 DataFusion 执行原计划。分组结果 `(1,37,16.6667)`、`(2,25,5.0000)`，全局单价 8.5000，分母相减为零时单价 NULL。 |

## 交叉检查与真实入口

用 `rustc --edition=2024 -L dependency=target/debug/deps --extern metric_compiler=target/debug/deps/libmetric_compiler-6bca427ff4729ca1.rlib` 从标准输入构建临时程序。运行 `.artifacts/012-matrix crates/metric-cli/tests/fixtures/*.json`，跳过单独的 `catalog.json`。12 个完整请求分别组合 3 个引擎、2 种策略、3 种数据前提。每组重复评估，两次报告一致。216 组均无未知算子或未知来源。前提未知和已知保真的 144 组均未验证，明细粒度丢失的 72 组均报告数据损失。无已验证的远端操作。

用 `python3.14` 启动 `target/debug/metric serve --bind 127.0.0.1:0`，监听 `127.0.0.1:58336`。`/healthz` 与 `/readyz` 返回 200，就绪能力仅 `compile`。逐项对比 `POST /v1/compile` 和 `target/debug/metric compile --request -` 的 JSON、输出流和退出码。12 个请求均 HTTP 200、CLI 0，诊断为空。011 分母改为裸列、AVG 和未知列 SUM 分别为 `UNSUPPORTED_SYNTAX`、`TYPE_ERROR`、`UNKNOWN_FIELD`，均 HTTP 422、CLI 2。SIGINT 后服务退出 0。

## 长表达式和组合边界

全量检查重建依赖期间，临时 `rustc` 程序首次链接工作区库时缺少三个 DataFusion rlib。改用专项测试的 `--extern metric_compiler=target/debug/deps/libmetric_compiler-b506bb4b27c65b82.rlib` 成功构建 `.artifacts/012-boundary`。沿用 011 夹具，将查询改为 `SELECT MEASURE(profit) AS profit FROM sales_metrics`，替换利润表达式。编译后在独立线程按上述 Doris 配置评估，四例均为 `Unverified`，无未知算子或来源。

| 表达式 | 输出类型 | 明细条数 |
|---|---|---:|
| `SUM(price)` 后连接 62 次 `+ SUM(price)` | int64 | 70 |
| `SUM(price)` 后连接 62 次 `/ COUNT(*)` | decimal(38,19) | 71 |
| `AVG(price) - (SUM(price) / COUNT(*))` | decimal(24,4) | 12 |
| `COUNT(DISTINCT CASE WHEN cost >= 0 THEN price END)` | int64 | 10 |

## 实施阶段本地门禁

`python3 scripts/check.py` 通过，`.artifacts/check.log` 六项命令均退出 0，另存 `.artifacts/012-check.log`。`python3.14 scripts/test_harness.py` 通过 7 项，`python3.14 scripts/check_specs.py` 检查 13 个切片，0 个错误。`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --all-features --locked`、`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` 全部通过。Rust 测试从 116 项增加到 124 项。未新增依赖。

转为 `implemented` 后复跑 `python3.14 scripts/check_specs.py`、`git diff --check`、`git diff --exit-code HEAD -- Cargo.toml Cargo.lock`，均通过。用 `python3.14` 对照门禁日志确认 8 项映射均有执行通过记录，8 份变更文档中的 118 个本地链接目标存在，未检查页内锚点。

## 验证边界

本轮验证本地规划、能力判断和内存执行。原生、改写和本地路径的肯定结论只用测试证据验证归并。数据损失通过显式输入模拟。未运行自动 SQL 生成、真实远端读取与补偿、Doris、Druid、PrestoDB 或 Spark 执行差分、远端 CI、独立依赖审计和性能基准。
