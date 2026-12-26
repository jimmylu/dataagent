# v0.2.0 发布流程

2026-12-22 · 定稿 · 第 1—9 步已执行（v0.2.0 已发布），第 10 步部分完成

本流程对应 `jimmylu/release-prep` 分支上的 v0.2.0 定稿，步骤按 owner 已作出的决定写：

- **D3 内部使用。** 发布定位是内部使用；043 未生产放行，仓库是私有的。
- **D4 制品放 GitHub Release。** 私有仓库 `jimmylu/metric_view` 的 Release。
- **D9 补丁级依赖 PR 发布后再合。** dependabot 的补丁级 PR 不进本次发布；DataFusion 56 升级是发布后独立切片。
- **D10 不补建 v0.1.0 的 Release。** `v0.1.0` 保持为注释标签，不移动、不删除。
- **D11 镜像用 `docker save` 归档加摘要。** 不推注册表。

标 **【外部写 · 需 owner 单独授权】** 的步骤是外部写操作，本文档只写步骤，不执行。其余步骤是本机操作，同样没有执行。

## 0. 前置

| # | 条件 | 现状 |
|---|---|---|
| 0.1 | 发布定稿分支合入 `main` | 已合入 `main` 并推送到 origin（`c2c691e`，2026-12-22，owner 授权）。`jimmylu/release-prep`（合并提交 `fbb62f1`）含版本号 `0.2.0`、`CHANGELOG.md`、发布说明与文档对齐；之后 T7 验收记录（`14a55fb`）、T7b 客户端包修复与文档出入修正（`dea5944`）、P1 的 owner 决定（`3ef447b`）也已合入。下文的"合并提交"指发布时 `main` 的头 |
| 0.2 | 合并提交上 `python3 scripts/check.py` 通过 | T7 在 `cd89963` 上、T7b 在修复后的工作树上各通过一次；协调者在合入 T7b 之后的 `main` 上再跑一次，九步退出码均为 0（`cargo test` 309 通过、0 失败、51 忽略）。之后只改了发布说明与本文件两处文档，不涉及代码与脚本 |
| 0.3 | 远端 `quality` 对合并提交通过 | 通过。运行 50987822613（push，`c2c691e`，2026-12-22 06:11—06:18 UTC）。本文件再次更新后推送会触发新的运行，发布前以最新一次为准 |
| 0.4 | 远端 `dependency-security` 的结论 | 通过。运行 50987883972（手动触发，`c2c691e`）：`cargo audit --file Cargo.lock --deny unsound` 扫描 401 个依赖，3 条停维警告逐条打印（chrono、chrono-tz、humantime），0 条漏洞 |
| 0.5 | `crates/metric-cli/tests/cli.rs:7` 的版本断言 | 已改为 `metric 0.2.0`（只改版本字符串，断言强度不变，产品代码不动；协调者批准的对"不改 `crates/`"约束的例外，仅此一行）。改后重跑该测试通过，见 [evidence.md](evidence.md) |

## 1. 版本与锁文件（已在分支上完成）

1. 根 `Cargo.toml` 的 `[workspace.package] version = "0.2.0"`；`publish = false` 与 `license = "Apache-2.0"` 不变。
2. `cargo update --workspace --offline` 同步 `Cargo.lock` 里 11 个工作区成员的版本；第三方依赖版本不变。
3. `cargo metadata --locked --offline --format-version 1 --no-deps` 退出码 0。
4. `THIRD_PARTY_LICENSES.md` 不需要重新生成：锁文件只改了工作区成员版本，第三方包集合不变。

命令与结果见 [evidence.md](evidence.md)。

## 2. 合入 `main` 【外部写 · 需 owner 单独授权】（已执行 2026-12-22）

1. 把 `jimmylu/release-prep` 合入 `main`（PR 或本地合并），推送 `main` 到 origin。已执行：发布定稿、T7 验收记录、T7b 修复、P1 的 owner 决定都已合入本地 `main`，owner 授权后推送到 origin（`c2c691e`）。
2. 合并提交上跑 `python3 scripts/check.py`（T7）。已执行，退出码 0。
3. 核对远端 `quality` 与 `dependency-security` 对该提交的结果。已执行：两个工作流都通过（见第 0.3、0.4 行）。

## 3. 从干净提交构建制品（已执行 2026-12-22）

构建环境：服务包和 Linux 客户端包要在 Linux amd64 上打（`docs/operations.md` 的"在目标操作系统和 CPU 架构的构建机上运行"）。构建环境的 glibc 须兼容 Compose 专项里较老的运行时镜像（Debian 12 bookworm，glibc 2.36）：在 Debian 13 trixie 上编出的程序需要 `GLIBC_2.38`，在 bookworm 运行时上会报 `version 'GLIBC_2.38' not found`，`scripts/check_compose.py` 的回退路径随之失败。本次用 `rust:1.98-slim-bookworm`（rustc 1.98.1，与 `rust-toolchain.toml` 一致）加 git、python3 的临时容器构建，复用本机已缓存的依赖，全程离线。

1. `git status --porcelain` 为空，核对 `git rev-parse HEAD` 等于合并提交。
2. 服务包：`python3 scripts/package_service.py`，得到 `.artifacts/metric-<系统>-<架构>.tar.gz`。
3. 客户端包：`python3 scripts/package_service.py --client-only`，得到 `.artifacts/metric-cli-<系统>-<架构>.tar.gz`。macOS 客户端包在 macOS 上打。
4. 两个包都解包到空目录，执行 `sha256sum -c SHA256SUMS`（macOS 用 `shasum -a 256 -c SHA256SUMS`），逐项 `OK`。
5. 核对 `BUILD.json` 的 `version` 为 `metric 0.2.0`、`base_commit` 等于合并提交、`dirty` 为 `false`。
6. 核对包内有 `LICENSE`、`THIRD_PARTY_LICENSES.md` 和 `sql/` 下的四个可选 SQL。
7. 记录两个归档的 SHA-256，写成摘要清单 `SHA256SUMS.txt`。

## 4. 构建镜像并归档（已执行 2026-12-22）

在 Linux amd64 构建机按 `docs/operations.md:496-506` 执行。本次实际值：镜像 `metric-server:4da34ee`，镜像 ID `sha256:cbed15add28b424aaf36a2caee313200c1ca106bcf47c4cf14db7ba37ce6bb81`，`metric-server.tar` 的 SHA-256 为 `dfdcd72dfc5053628dc7e00f335b5d8e8be1aa43149c502e1b479891dbf45ab3`。

1. `export METRIC_IMAGE="metric-server:$(git rev-parse HEAD)"`
2. `cargo build --locked --release --target x86_64-unknown-linux-gnu -p metric-server -p metric-cli`（同一目录下的 Linux 客户端 `metric` 供 `scripts/check_compose.py` 的专项使用）
3. `docker build --platform linux/amd64 -f deploy/Dockerfile -t "$METRIC_IMAGE" .`（上下文是仓库根目录）
4. `docker image inspect "$METRIC_IMAGE" --format '{{.Id}} {{.Config.User}} {{.Architecture}}'`
5. `docker image save -o metric-server.tar "$METRIC_IMAGE"`
6. `sha256sum metric-server.tar deploy/compose.yaml`
7. `docker run --rm --network none "$METRIC_IMAGE" --version`，应输出 `metric-server 0.2.0`；核对镜像内 `/usr/share/licenses/metric/` 有两份许可文件。
8. 把镜像 ID 与 `metric-server.tar` 的 SHA-256 追加到摘要清单。

## 5. 在交付机器上复验（本次执行了第 1—4 项）

本次实际结果：第 1 项本地在合入 T7b 之后的 `main` 上通过，远端 `quality` 在 `4da34ee` 上通过，发布执行阶段没有重跑；第 2 项用 bookworm 产物通过（2 项，98.6 秒）；第 3、4 项在 `debian:bookworm-slim` 容器里对服务包核验通过。第 5 项（063 的五个验收）在 T7 阶段基于 `cd89963` 的服务包跑过，发布执行阶段没有重跑。

1. `python3 scripts/check.py`（T7）。
2. `python3 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v`（目录参数是必需的，缺了会在读取参数时退出 1）。
3. 解包后 `sha256sum -c SHA256SUMS`；`bin/metric-server --version` 与 `bin/metric --version` 输出 `0.2.0`。
4. 启动包内 `bin/metric-server`（监听 127.0.0.1:8080）并设 `METRIC_CATALOG_ADDR=127.0.0.1:8080`（不带 scheme），再执行 `bin/metric compile --request examples/request.json`，确认 `output_schema` 只有可空 `int64` 列 `total`。
5. 063 的五个验收（`docs/operations.md:634-644`），需要外部环境。

## 6. 打注释标签 【外部写 · 需 owner 单独授权】（已执行 2026-12-22）

1. `git tag -a v0.2.0 -m "metric_view v0.2.0（内部使用）" <合并提交>`。已执行：标签对象 `8ad7f826`，指向 `4da34ee`。
2. `git show --no-patch v0.2.0`，核对指向合并提交。已核对。
3. 不移动、不删除 `v0.1.0`。未动。

## 7. 推送 【外部写 · 需 owner 单独授权】（已执行 2026-12-22）

1. `git push origin main`。已执行：origin/main 等于 `4da34ee`，远端 `quality` 运行 50990580221 通过。
2. `git push origin v0.2.0`。已执行。
3. `git ls-remote --tags origin`，核对 `refs/tags/v0.2.0`。已核对。

## 8. 建 GitHub Release 【外部写 · 需 owner 单独授权】（已执行 2026-12-22）

1. 复制 [release-notes.md](release-notes.md)，删除开头的状态行，作为 Release 正文。已执行。
2. 先建草稿：`gh release create v0.2.0 --draft --title "metric_view v0.2.0（内部使用）" --notes-file <正文文件> --target <合并提交>`。已执行。
3. 核对标题、目标提交与正文。已核对：标题"metric_view v0.2.0（内部使用）"，目标 `4da34ee`，正文 173 行。
4. 上传制品后发布：`gh release edit v0.2.0 --draft=false`。已执行：发布于 2026-12-22 07:59:37 UTC。

## 9. 上传制品 【外部写 · 需 owner 单独授权】（已执行 2026-12-22）

1. `gh release upload v0.2.0 <服务包> <客户端包> metric-server.tar deploy/compose.yaml SHA256SUMS.txt`。已执行：上传 `metric-linux-x86_64.tar.gz`、`metric-cli-linux-x86_64.tar.gz`、`metric-cli-darwin-x86_64.tar.gz`、`metric-server.tar`、`compose.yaml`、`SHA256SUMS.txt` 共 6 个资产。
2. 不上传 SBOM（本次不生成）；镜像不推注册表。
3. 下载回本地核对摘要清单与 Release 里的文件一致。已执行：6 个资产下载到空目录，`shasum -a 256 -c SHA256SUMS.txt` 5 项全部 `OK`。

## 10. 发布后

1. `README.md` 的"当前状态"补上 `v0.2.0` 标签与 Release 链接。已执行。
2. 本目录 `release-notes.md` 的状态行改为已发布并注明标签提交。已执行。
3. dependabot 的补丁级依赖 PR 发布后再合（D9）。待办：当前有 5 个 dependabot PR（#3—#7），其中 #6（tokio 1.54.2）的 `quality` 运行失败。
4. DataFusion 56 升级作为独立切片启动；ADR-006 的复审最早 2027-03-22。待办。

## 回退

**发布过程本身**

- 打标签前发现问题：不打标签、不建 Release；已建草稿 Release 就删草稿。
- 标签已推送后发现制品有问题：不移动、不删除 `v0.2.0`。撤回 GitHub Release（在说明里标"已撤回"或删除 Release，标签保留），修复后发 `0.2.1`。
- 上传了错误的制品：替换为正确文件并更新摘要清单；已下载的人按新摘要核对。

**部署回退（v0.2.0 回到 v0.1.0）**

目录格式、绑定和其余合同不变，所以回退是换回旧目录：

1. 摘流，等在途请求结束，`bin/metric audit list` 确认 `active=0`。
2. 停服。
3. 目录库不动；把服务指回 v0.1.0 的解压目录，核对 `SHA256SUMS`。
4. 启动，按 `docs/operations.md` 第 5 节做放量检查。
5. 已安装的可选附加表留在库里，旧版本不读取。

限制：跨应用版本回退没有实测，先在隔离环境演练。回退后受管路径的行数、字节超限回到 502 `BACKEND_FAILED`、CLI 退出 1。

**目录格式回退**

不支持降级 `metric.format`。提交后要退回，只能恢复配套备份；已有新增写入时先停写、对账，直接恢复旧备份会丢这些记录。
