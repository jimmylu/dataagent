# 验证记录

验证按 H5801 至 H5804 分开记录。规格保持 `draft`，E1—E6 待 owner 评审。

## 环境

- 工作区 `/Users/jimmylu/Documents/oppotunities/metric_view`，分支 `main`，基线 `fefc539`（057）。
- Doris 由测试夹具启动的临时容器，构建 `doris-4.1.3-rc02-7126cf65d96`。PostgreSQL 为 `initdb` 临时实例，目录格式 5。本机已有的 `metric-lab-*` 容器未使用、未改动。
- 按 owner 指示以单条提交直接推送到 `origin/main`，未开 PR。远端 CI 在推送后才触发，其结果不在本文件记录范围内。

## H5801 `table_evolution`

- 命令：`cargo test --locked -p metric-catalog --lib table_evolution`，结果通过 1 项。
- 差异：删列 `removed`、增列 `added`、原生类型变化只标 `physical` 且输出不含原生类型文本；`ordinal` 按两版共有列的相对名次判定，删列不使后续列报移动；类型、可空、物理属性和次序同时变化时 `attributes` 为 `nullable`、`ordinal`、`physical`、`type`；表模型变化置 `table_changed`；两版相同时无变化。缺 `columns`、缺字段、重名列返回 `Unavailable`。
- 影响：无对照时只返回到达的列 `bucket`、`buyer`、`qty`。删 `buyer` 判 `breaking`，原因 `model` / `invalid_model`，受影响路径 `measure/buyers` 与 `query/reach`。只增列判 `review`，原因 `source/rows` / `source_changed`，无受影响路径。`qty` 改为 `decimal(12,2)` 判 `breaking`，原因 `measure/units` / `contract_changed`，受影响 `measure/units` 与 `query/regional`。带 `filter: buyer > 0` 的模型删列后，过滤使全部维度、度量、`model/filter` 和两个登记查询受影响。来源序号越界返回 `Unavailable`。
- 变异核对，逐项改动后重跑该测试，六项均失败，改动已还原：仅次序变化计入影响、不追溯登记查询、模型失效判为 `review`、忽略物理属性、按绝对位置判定次序、过滤不作为追溯根。
- RED：实现前该测试无法编译（`store::managed::evolution` 模块与 `Snapshot::impact` 不存在），未单独保留编译失败输出。
- 测试编写中的一处修正：`delta.changes.to_string()` 与 `Vec<Value>` 类型不符，改为 `json!(delta.changes).to_string()`，断言含义不变。

## H5802 `dependents_visibility`

- 命令：`cargo test --locked -p metric-cli --test catalog dependents_visibility -- --ignored --nocapture --test-threads=1`，结果通过 1 项，单次约 37 秒。
- 环境：临时 PostgreSQL，不需要 Doris。表 `local.default.inventory_snapshots`（来源 `stock`）有两个版本，版本 2 多一列 `batch`。模型为 `inventory_metrics`、`hidden_metrics` 和 33 个 `bulk_NN`，`inventory_metrics` 有发布 1 至 3，其中发布 1 已撤销。
- 格式 5 之前请求返回 404。
- 可见性：只授权 `inventory_metrics` 的身份得到的 `dependents` 与预期逐字段相等，没有数量或提示字段。审计身份看到两个模型。`--model` 只返回指定模型。没有来源引用权的身份得到空列表。
- 版本授权：既不能读模型定义也没有 `history` 的身份查最新版本得到空列表，显式指定最新版本同样成功，查旧版本或对照旧版本返回 404。
- 404：跨工作区、以指标视图的 UUID 或名称为目标、不存在的表、不存在的 `version` 或 `compare`、撤掉 `describe` 之后。
- 对照：版本 1 对 2 报 `added` `batch`，版本 2 对 1 报 `removed` `batch`，两个方向都判 `review`（`source/rows` / `source_changed`），无受影响路径，响应与预期逐字段相等。
- 发布状态：发布 1 `revoked`、发布 2 `superseded`、发布 3 `current`。退役后的模型不再列出。
- 上限：覆盖 33 个模型的身份返回 413 `RESOURCE_LIMIT`，加 `--model bulk_07` 后返回该模型。
- 400：绕过 CLI 直接发 HTTP 的 8 种查询串（`version=0`、`version=abc`、空值、`version=1&compare=1`、`compare=2` 等于默认的最新版本、未知参数、重复参数、非法模型名）和两段名目标 `a.b`。无效令牌返回 401。
- 只读与审计：全部请求之后表版本仍是 2 个、发布仍是 3 个；被 413 拒绝的请求在 `metric.events` 留有 `action='read'`、`outcome='RESOURCE_LIMIT'` 的记录。
- 变异核对，逐项改动后重跑该测试，四项均失败，改动已还原：忽略 `access.read`、跳过旧版本的 `history` 校验、不排除退役模型、无权读取模型时报错而不是省略。
- RED：该测试在入口实现之后编写，首次运行即通过，没有观察到失败，把关能力以上述变异核对为准。

## H5803 `evolution_lifecycle`

- 命令：`cargo test --locked -p metric-cli --test catalog evolution_lifecycle -- --ignored --nocapture --test-threads=1`，结果通过 1 项，单次约 56 秒。
- 环境：测试夹具启动的临时 Doris 容器与临时 PostgreSQL。
- 数据：`readonly_lab.sale_detail(bucket,qty,buyer)` 三行 `(1,2,10)`、`(1,3,10)`、`(2,NULL,11)`。CLI 注册后创建并发布 `sales_metrics` 与 `buyer_metrics`，绑定号 7。`regional` 结果 `1→5/2`、`2→NULL/0`，`reach` 结果 `1→1`、`2→1`，与手算一致。
- 删列：`ALTER TABLE sale_detail DROP COLUMN buyer` 后，两个旧发布的查询都返回 `POLICY_BLOCKED`，包括没有用到 `buyer` 的 `sales_metrics`。
- 并发刷新：两个线程同时以 `expected_version=1` 刷新，一个成功、一个 `CONFLICT`，目录里版本 2 只有一行，同一幂等键回放得到相同响应。
- 差异与影响：`dependents sales --version 1 --compare 2` 与预期逐字段相等。`changes` 为 `buyer` `removed`，`table_changed` 为假。`buyer_metrics` 判 `breaking`（`invalid_model`），受影响 `measure/buyers` 与 `query/reach`，发布 1 `current`。`sales_metrics` 判 `review`，无受影响路径。
- 不静默切换：部署新增来源版本 2 的绑定号 8 后，旧发布查询仍被拒。`buyer_metrics` 改用版本 2 保存返回 `INVALID_MODEL`。`sales_metrics` 版本 2 未复核发布返回 `REVIEW_REQUIRED`，复核后发布 2，查询结果与手算一致。
- 依赖随发布更新：版本 1 的依赖里 `sales_metrics` 发布 1 变为 `superseded`，版本 2 的依赖显示发布 2 `current`。
- 回放与回滚：指定 `"publication":1` 的历史回放和回滚到发布 1 都返回 `POLICY_BLOCKED`，发布历史不变，当前发布仍可查询。从部署移除旧绑定后回滚返回 `BINDING_MISMATCH`，当前发布仍可查询。
- RED：该测试在入口实现之后编写，首次运行即通过，没有观察到失败。删列后旧发布被拒、并发刷新、回放和回滚的行为来自 054、057 既有实现，本切片只补验收，没有改这些路径。

## H5804 `dependents_cli`

- 命令：`cargo test --locked -p metric-cli --test catalog dependents_cli`，结果通过 1 项，不需要外部服务。
- `metric catalog dependents --help` 列出 `--version`、`--compare`、`--model`。
- 十组非法输入（缺目标、两段名、大写名、全零 UUID、`--version 0`、`--compare 0`、非数字版本、`compare` 等于 `version`、非法模型名、未知参数）退出码 2 且输出 `INVALID_REQUEST`。测试监听的本地端口没有收到连接，说明拒绝发生在发请求之前。
- RED：把 `crates/metric-cli/src/model.rs` 临时还原到 `fefc539` 后该测试失败（没有 `dependents` 子命令），恢复后通过。

## 本地门禁

- `python3 scripts/check.py` 退出码 0，九个阶段全部 `exit=0`（`.artifacts/check.log`）：`test_harness.py` 15 项、`check_specs.py`、`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --all-features --locked`、`cargo doc --workspace --no-deps --locked`、`check_split.py` 6 项、`check_tls.py` 6 项、`check_console.py` 9 项。
- `scripts/check_specs.py` 检查 64 个切片，0 个错误。四条映射的 `pending` 已改为 `false`，规格保持 `draft`。本文件写完后单独重跑该脚本，结果相同。
- `cargo test --workspace --all-features --locked` 全部通过、0 失败。`metric-catalog` 单元测试 16 项通过（含 `table_evolution`）。`metric-cli` 目录测试该次运行 9 项通过、23 项忽略，`dependents_cli` 在通过之列；`dependents_visibility` 与 `evolution_lifecycle` 属于忽略项，按上文命令单独运行。
- 门禁运行期间代码与文档没有再改动，之后只修改了本文件。
- 直接运行 `python3 scripts/check_specs.py` 会因默认 `python3` 缺少 `tomllib` 而失败，`scripts/check.py` 会自动改用 `python3.14` 执行。

## 限制

- 判定只覆盖模型定义和登记查询，不覆盖临时 SQL。不可读模型静默省略，低权限身份的空列表不代表没有依赖（E2）。
- 单次至多 32 个依赖版本，不分页（E6）。字段级依赖不持久化，每次从固定快照重算，占用一个规划并发名额。
- 同名重建后的身份变化、控制台 `SHOW DEPENDENTS`、以指标视图为目标和传递依赖不在本切片。
- 未做规模与耗时测量，未在长期运行的部署上验证。

## 2026-12-22 决策落地

- owner 于 2026-12-22 按推荐批准 E1—E6；`spec.toml` 状态由 `draft` 改为 `implemented`。状态核对的依据是以上各节记录的实际命令与结果，本次没有重跑 H5801—H5804。
- 命令：`python3 scripts/check_specs.py`（Python 3.12.5），结果：`规格检查: 69个切片，0个错误`，退出码 0。
- 未运行：完整门禁 `python3 scripts/check.py` 由验收官统一运行，本次没有运行。
