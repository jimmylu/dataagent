# T5 发布定稿验证记录

环境：macOS 15.7.7，x86_64；Python 3.12.5；rustc 1.98.1、cargo 1.98.1。命令都在工作树 `jimmylu/release-prep` 根目录执行。基线是 `main` `a3423a1`。

## 命令与结果

| 步骤 | 命令 | 结果 |
|---|---|---|
| 同步 | `git rebase main` | 无冲突；`111870c` 在 `a3423a1` 之上 |
| 版本 | 根 `Cargo.toml` 的 `[workspace.package] version = "0.2.0"` | `publish = false` 与 `license = "Apache-2.0"` 未动 |
| 锁文件 | `cargo update --workspace --offline` | `Locking 11 packages to latest compatible versions` |
| 锁文件差异 | `git diff --stat Cargo.lock Cargo.toml` | `Cargo.lock` 11 增 11 删，只有 `version = "0.1.0"` → `version = "0.2.0"`；`Cargo.toml` 1 行 |
| 锁文件一致 | `cargo metadata --locked --offline --format-version 1 --no-deps` | 退出码 0；11 个成员都是 `0.2.0`、`Apache-2.0`、`publish=[]` |
| 工作区编译 | `cargo check --locked --workspace --offline` | 退出码 0 |
| 版本断言（改前） | `cargo test --locked --offline -p metric-cli --test cli version_is_available_without_a_server` | 失败，退出码 101：`crates/metric-cli/tests/cli.rs:7` 断言 `metric 0.1.0` |
| 版本断言（改后） | 同上 | 通过，1 项，退出码 0 |
| 规格检查 | `python3 scripts/check_specs.py` | `规格检查: 69个切片，0个错误`，退出码 0 |
| 脚本测试 | `python3 scripts/test_harness.py` | 17 项通过，0.365 s，退出码 0 |
| CLI 子命令核实 | `target/debug/metric catalog --help`、`target/debug/metric model list --help` | `catalog` 只有 `register`、`dependents`、`sync`、`external`；`model list` 存在 |

## 对任务约束的例外

任务约束是"不改 `crates/` 下的源码"。版本号升到 `0.2.0` 后 `crates/metric-cli/tests/cli.rs:7` 的断言失败，经协调者批准，由 T5 把这一行改为 `starts_with("metric 0.2.0")`：只改版本字符串，断言强度不变，产品代码不动。例外仅限这一个测试文件里的这一行，其他 `crates/` 文件没有改。

## 锁文件与第三方许可清单

`Cargo.lock` 只改了 11 个工作区成员的版本，第三方包的名称与版本集合不变（完整 metadata 仍是 390 个第三方包），所以 `THIRD_PARTY_LICENSES.md` 不需要重新生成。

## 未运行

- `python3 scripts/check.py`（完整门禁），由 T7 验收统一执行。
- `cargo test --workspace --all-features --locked` 全量测试；本轮只跑了上面那一个测试。
- `cargo fmt --all --check`、`cargo clippy`。
- 打包（`scripts/package_service.py`）、镜像构建、`scripts/check_compose.py`、`cargo audit`。
- 远端 CI（分支未推送）。
- 任何外部写操作：`git push`、`git tag`、`gh release`、上传制品、`docker push`。

## 限制

- 发布说明与流程文档里的行号引用只复核了本轮改动涉及的：`docs/operations.md:318,496-506,634-644`、`README.md:14`、`specs/043-doris-service-acceptance/evidence.md:3,98-100,146-151`、`specs/063-catalog-acceptance/evidence.md:92,94,102`。043、063 的 evidence 只在文末追加或原行替换，行号不变。
- `docs/operations.md:318` 的修正只核实了命令是否存在，没有在真实外部目录环境里执行。
- `docs/cli-deployment.md` 两处 `0.1.0` 改为 `0.2.0` 后，没有按该文档重新走一遍部署。
- `specs/061-unity-catalog-integration/` 的 `spec.md` 与 `evidence.md` 里也有 `metric catalog list`，本轮按任务范围只改了 `docs/operations.md`，没有改 061。
- `docs/decisions/006-unmaintained-dependency-exception.md:3` 仍写研究文档"分支 `jimmylu/deps-recheck`，提交 `255c655`，尚未合并"；该文档现已在 `main`。本轮没有改 ADR，043 evidence 末尾已加注记。
