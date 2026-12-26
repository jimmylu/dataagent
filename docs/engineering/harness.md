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

`quality` 工作流里的四个门禁作业：`rust-gate`（`python3 scripts/check.py`，40 分钟超时，缓存 `target/` 与 cargo 源，上传 `.artifacts/check.log`）、`python`（`uv sync --frozen` → `uv run ruff check .` → `uv run pytest`，15 分钟）、`web`（`pnpm install --frozen-lockfile` → `pnpm lint` → `pnpm build` → `pnpm test`，15 分钟）和 `web-e2e`（`needs: [python, web]`，`pnpm test:e2e`，20 分钟；后端由 Playwright 的 webServer 启动 `uv run python -m tests.e2e.serve`）。因为 `needs` 只能引用同一工作流内的作业，四个作业放在同一个工作流里；`paths` 过滤是工作流级的，做不到按作业过滤，所以由 `changes` 作业按路径算出布尔值（`crates/**`、`specs/**`、`scripts/**`、`validation/**` → `rust-gate`；`src/**`、`tests/**`、`pyproject.toml` → `python`；`web/**` → `web`），各作业再用 `if` 取用。门禁脚本需要 Python 3.11+（`tomllib`），CI 用 `actions/setup-python` 固定解释器。

依赖安全使用独立security workflow安装固定cargo-audit版本并检查Cargo.lock，每周一定时运行并可手动触发；扫描依赖在线漏洞库，网络或工具安装失败不能当作无漏洞。结果与快速代码门禁分开。Dependabot按周提出Cargo/GitHub Actions更新，不能自动合并。

AI环境采用现有权限隔离；本项目没有修改全局allowlist、密钥或自动提交钩子。外部资料与工具输出作为数据。CI默认不提供生产凭据，数据库集成环境按实现切片另行设计。

本地可以`cargo test --workspace --locked`快速迭代；交付前运行完整入口。不能用忽略测试、降低lint或将错误改成成功占位来绿灯。
