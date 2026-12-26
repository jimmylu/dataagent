# 工程验证与CI

GitHub Actions 的 `quality` 工作流在共享入口内设置 `CARGO_INCREMENTAL=0`、`CARGO_PROFILE_DEV_DEBUG=0` 和 `CARGO_PROFILE_TEST_DEBUG=0`，减少冷构建缓存和多个 DataFusion 测试程序的调试信息。保留调试断言、溢出检查和原有测试范围。本地默认沿用开发配置。门禁开始及每步结束时记录 `disk_free_bytes`，可在 `rust-gate-evidence` 的 `check.log` 中对照各阶段工作区剩余空间。

`python3 scripts/check.py` 是本地与 CI 共用入口，按顺序执行以下步骤，任一步失败即停止并返回其退出码：

1. `scripts/test_harness.py`：Python harness 自检。
2. `scripts/check_specs.py`：规格结构和验收映射。
3. `cargo fmt --all --check`。
4. `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`。
5. `cargo test --workspace --all-features --locked`。
6. `cargo doc --workspace --no-deps --locked`，带 `RUSTDOCFLAGS=-D warnings`。
7. `scripts/check_split.py`：构建工作区程序，验证客户端依赖树、回环 HTTP 和进程退出。
8. `scripts/check_tls.py`：用 OpenSSL 生成临时证书，验证双向 TLS 和业务授权。
9. `scripts/check_console.py`：通过伪终端验证 SQL 控制台。

全部输出保存到 `.artifacts/check.log`（忽略提交）。

CI在push/PR运行 Linux 门禁（`ubuntu-24.04`），同一分支的新提交会取消进行中的运行；只读contents权限、固定Action提交、不使用pull_request_target、不自动发布。失败时保留日志。远端分支保护需要仓库管理员将对应作业设为必需检查；本地配置不等于已启用远端保护。

`quality` 工作流里的门禁作业：`rust-gate`（`python3 scripts/check.py`，40 分钟超时，缓存 `target/` 与 cargo 源，上传 `.artifacts/check.log`）、`python`（`uv sync --frozen` → `uv run ruff check .` → `uv run pytest`，25 分钟）、`web`（`pnpm install --frozen-lockfile` → `pnpm lint` → `pnpm build` → `pnpm test`，15 分钟）、`web-e2e`（`needs: [changes, python, web]`，`pnpm test:e2e`，20 分钟；后端由 Playwright 的 webServer 启动 `uv run python -m tests.e2e.serve`）和 `semantic`（见下）。因为 `needs` 只能引用同一工作流内的作业，这些作业放在同一个工作流里；`paths` 过滤是工作流级的，做不到按作业过滤，所以由 `changes` 作业按路径算出布尔值，各作业再用 `if` 取用。过滤口径：

| 作业 | 触发路径 |
|---|---|
| `rust-gate` | `crates/**`、`specs/**`、`scripts/**`、`validation/**`、`deploy/**`、`Cargo.toml`、`Cargo.lock`、`rust-toolchain.toml`、`about.toml` |
| `python` | `src/**`、`tests/**`、`agents/**`、`config/**`、`pyproject.toml`、`uv.lock`、`.python-version` |
| `web` | `web/**` |
| `semantic` | `docs/**`、`openspec/**`、`specs/**` |

`.python-version` 必须在 `python` 的过滤口径内：`python` 与 `web-e2e` 都用 `python-version-file: .python-version` 装解释器。`web-e2e` 自己搭 Python 环境（`setup-python` + `setup-uv` + `uv sync --frozen`），所以它的 `if` 只要求 `web` 成功、`python` 成功或被跳过：只改 `web/**` 时 `python` 作业被路径过滤跳过，`web-e2e` 仍然运行，且不会因此把全量 `uv run pytest` 拉进来。门禁脚本需要 Python 3.11+（`tomllib`），CI 用 `actions/setup-python` 固定解释器。

`python` 作业的 `timeout-minutes` 从 15 提到 25：本地 `uv run pytest` 实测 18 分 36 秒（555 passed、2 skipped），15 分钟会误杀；调超时不改变任何检查内容，最终值等两周 durations 基线采完后按 p95 定。

`semantic` 是独立的语义维度，只跑仓库里已经存在的确定性检查，不拖全量 Rust 门禁：改动落在 `specs/**` 时跑 `python3 scripts/check_specs.py`（规格结构、验收 ID 与测试映射），落在 `docs/**` 时只跑 `python3 scripts/test_harness.py HarnessTests.test_service_package HarnessTests.test_client_package`（经 `scripts/package_service.py` 覆盖 `docs/operations.md` 与 `docs/integration.md` 的打包契约）。这两项只用标准库，**不需要 Rust 工具链、也不触发编译**：`test_harness.py` 里唯一需要 `rustc` 的是 `test_build_info_lists_only_present_programs`（`scripts/package_service.py:67` 调 `rustc --version`），所以本作业不装 `rust-toolchain.toml` 固定的工具链，避免"快作业"变成隐性安装或重编译；`test_harness.py` 其余 16 项仍由 `rust-gate` 第一阶段覆盖。`openspec/**` 目前没有现成校验脚本，`docs/**` 里除上述两份之外的文档也没有确定性检查（例如相对链接检查）；`changes` 作业会算出 `semantic_checks`，一个可执行检查都没有时 `semantic` 作业直接跳过（显示为 skipped，不是通过）并在 `changes` 日志写明原因，作业通过时也会在日志与 step summary 里写明未覆盖维度。语义规则集的可执行口径在 `crates/`（`rust-gate`）与 `validation/`（跨引擎探针，尚未进门禁），本批不重复纳入 `semantic`。
改动落在 `specs/**` 时还会跑 `python3 scripts/check_ignored_tests.py`：校验 `specs/ignored-tests.toml` 的 `#[ignore]` 登记清单与源码标注一一对应（原因分类取自受控枚举、属性文本逐字一致、模块路径与 `mod`/`#[path]` 声明一致、日期与证据必须配对），只用标准库、秒级完成，不装任何依赖，也不执行任何测试；清单口径见 `docs/engineering/ignored-tests.md`。`semantic` 作业的覆盖范围摘要（step summary）同步写明这三项已执行的检查与未覆盖维度。

`semantic` 快作业的 `python-version` 固定为 `3.12`（`actions/setup-python` 写死），**它不是项目解释器**：项目 `pyproject.toml` 的 `requires-python = ">=3.14"`，`.python-version` 是 `3.14`。本作业当前只跑 `scripts/check_specs.py`、`scripts/test_harness.py` 的两项打包契约（`test_service_package`、`test_client_package`，经 `scripts/package_service.py`，纯标准库）和 `scripts/check_ignored_tests.py`，这三项**都不解析仓库 Python 源码**：`check_specs.py` 只读 `specs/` 的 TOML 与文本，`check_ignored_tests.py` 只扫 `crates/` 的 `*.rs`，两项打包契约只执行纯标准库的 `scripts/package_service.py`，都不对 `src/`、`tests/` 做 `ast`/`compile` 之类按语法树取信息的扫描，所以 3.12 无碍。一旦将来在快作业里加任何 Python 源码扫描，必须改用项目解释器：`uv run` 执行、版本从 `pyproject.toml` 读，**不在 workflow 里写死版本号**；并且「解析器版本低于 `requires-python`」与「文件无法解析」同样判失败——低版本会静默降级到文本回退，等于给门禁开盲区。本轮只补说明，不改 `python-version`。

`durations` 作业（`needs` 全部作业，`if: always()`，`continue-on-error: true`）只采集与归档本次运行各作业的耗时，不设阈值：读取 Actions 自身的运行与作业记录，写出 `.artifacts/durations/durations.json` 与 step summary 表格，并上传 `ci-durations` artifact（保留 90 天，受仓库 artifact 保留策略约束），用于先攒两周基线。它是**非阻断**的：采集失败（例如 fork PR 的 `GITHUB_TOKEN` 拿不到 `actions: read`、或 API 限流）不影响门禁结论，但必须显式可见——失败时 step summary 与 artifact 里的 `durations.json` 都写明「采集失败，数据缺失」，不允许静默变成全绿。被跳过（skipped）的作业也进记录，耗时记为 `null` 并在表格里显示「跳过」（API 对跳过作业返回的起止时间几乎为 0，不能当真实耗时）；`per_page=100` 远大于当前作业数，若接口 `total_count` 大于取到的条数会在摘要里写明采集不完整。

依赖安全使用独立security workflow安装固定cargo-audit版本并检查Cargo.lock，每周一定时运行并可手动触发；扫描依赖在线漏洞库，网络或工具安装失败不能当作无漏洞。结果与快速代码门禁分开。Dependabot按周提出Cargo/GitHub Actions更新，不能自动合并。

`quality` 工作流也支持手动触发（`workflow_dispatch`）：手动触发时没有可比基线，`changes` 作业走"无基线"分支，全部门禁运行（`rust-gate`、`python`、`web`、`web-e2e`，以及 `semantic` 的全部现成检查）。这用于验证 #16 里未被自动触发覆盖的两个缺陷修复——只改 `web/**` 时 `web-e2e` 仍然运行、改 `.python-version` 时 `python` 作业会运行——以及 `python` 作业 25 分钟超时是否够用。

AI环境采用现有权限隔离；本项目没有修改全局allowlist、密钥或自动提交钩子。外部资料与工具输出作为数据。CI默认不提供生产凭据，数据库集成环境按实现切片另行设计。

本地可以`cargo test --workspace --locked`快速迭代；交付前运行完整入口。不能用忽略测试、降低lint或将错误改成成功占位来绿灯。
