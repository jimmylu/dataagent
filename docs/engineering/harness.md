# 工程验证与CI

GitHub Actions 的 `quality` 在共享入口内设置 `CARGO_INCREMENTAL=0`、`CARGO_PROFILE_DEV_DEBUG=0` 和 `CARGO_PROFILE_TEST_DEBUG=0`，减少冷构建缓存和多个 DataFusion 测试程序的调试信息。保留调试断言、溢出检查和原有测试范围。本地默认沿用开发配置。门禁开始及每步结束时记录 `disk_free_bytes`，可在 `quality-evidence` 的 `check.log` 中对照各阶段工作区剩余空间。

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

CI在push/PR运行Linux门禁（`ubuntu-24.04`，单次20分钟超时，同一分支的新提交会取消进行中的运行）；只读contents权限、固定Action提交、不使用pull_request_target、不自动发布。失败时保留日志。远端分支保护需要仓库管理员将`quality`设为必需检查；本地配置不等于已启用远端保护。

依赖安全使用独立security workflow安装固定cargo-audit版本并检查Cargo.lock，每周一定时运行并可手动触发；扫描依赖在线漏洞库，网络或工具安装失败不能当作无漏洞。结果与快速代码门禁分开。Dependabot按周提出Cargo/GitHub Actions更新，不能自动合并。

AI环境采用现有权限隔离；本项目没有修改全局allowlist、密钥或自动提交钩子。外部资料与工具输出作为数据。CI默认不提供生产凭据，数据库集成环境按实现切片另行设计。

本地可以`cargo test --workspace --locked`快速迭代；交付前运行完整入口。不能用忽略测试、降低lint或将错误改成成功占位来绿灯。
