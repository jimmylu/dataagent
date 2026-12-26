# 发布准备盘点与发布说明草稿

2026-12-22 · 纯文档 · 不执行任何发布动作

> **历史记录。** 本文是 T3 盘点，基线是 `main` `3e7f0ed`。文中的"缺口""待 owner 决定"和版本推荐（0.1.1）多数已被后续决定和合并取代：版本号定为 `0.2.0`，T1、T2、T4、T8、T9、T10 已合入 `main`（`a3423a1`）。现状与定稿见 [README.md](README.md)、[release-notes.md](release-notes.md)、[release-process.md](release-process.md)。本文不改写。

本目录是"生产放行与发布准备"阶段发布准备一轨的盘点结果，范围是只读盘点加两份文档：本文和 [release-notes.md](release-notes.md)（当时名为 `release-notes-draft.md`，已定稿）。没有改动 `crates/`、`scripts/`、`deploy/`、`Cargo.toml`、`CHANGELOG.md`，没有打标签、推送、建 Release 或发布包。

## 结论摘要

- 盘点 16 项：就绪 5 项、缺口 7 项、待 owner 决定 4 项。清单见第 2 节。
- 推荐版本方案是 **0.1.1**，前提是本阶段只改包内容与文档、不改代码行为。论证见第 5 节。
- 发布前的硬缺口有四个：`CHANGELOG.md` 与事实不符；服务包缺四个可选 SQL（另一 worker 正在处理）；制品不含许可证与第三方许可；严格依赖审查仍失败。
- 043 尚未生产放行（`specs/043-doris-service-acceptance/evidence.md:146-151`）。本次发布只能定位为内部使用，不能当作生产放行。

## 1. 盘点方法

全部命令只读，在工作树 `jimmylu/release-prep` 执行。盘点时基线是 `3e7f0ed`，与 `main`、`origin/main` 相同。

| 用途 | 命令 |
|---|---|
| 标签与差异 | `git show --no-patch v0.1.0`、`git tag -n1`、`git ls-remote --tags origin`、`git log --oneline v0.1.0..main`、`git diff --stat v0.1.0..main` |
| 清单与版本 | 读 `Cargo.toml`、`crates/*/Cargo.toml`、`CHANGELOG.md`、`scripts/package_service.py`、`deploy/*`、`.github/workflows/*` |
| 依赖与许可 | `cargo metadata --locked --offline --format-version 1`、`cargo tree --offline --locked -p <crate> -e normal --target <平台> --prefix none` |
| 远端状态 | `gh release list`、`gh run list`、`gh run view <id> --json …`、`gh pr list --state open`、`gh pr checks <n>`、`gh repo view --json …` |
| 未合并分支 | `git show docs/m10-bot-team-design:<路径>`、`git log main..jimmylu/pkg-optional-sql` |

依赖与许可两列命令不联网，结果来自本机 Cargo 缓存与锁文件。

## 2. 发布准备清单

| # | 项 | 状态 | 依据 | 结论 |
|---|---|---|---|---|
| 1 | 版本与标签 | 待 owner 决定 | `git show v0.1.0`、`git ls-remote --tags origin`、`git diff --stat v0.1.0..main`、`Cargo.toml:18,21`、`gh release list` | 现状自洽；本阶段改服务包后需要新版本号 |
| 2 | CHANGELOG | 缺口 | `CHANGELOG.md:3,5,7-10` | 开头陈述与事实不符，没有 `[0.1.0]` 段落 |
| 3 | 发布说明 | 缺口 | `gh release list` 为空；本目录 `release-notes-draft.md` | 草稿已写，待 owner 审定 |
| 4 | 服务包 | 缺口 | `scripts/package_service.py:14-30,43-48,71-81`、`scripts/test_harness.py:99-137`、`specs/063-catalog-acceptance/evidence.md:106`、`docs/operations.md:169-173,220-224,245-249,262-266` | 缺四个可选 SQL（依赖另一 worker）、缺许可文件、手册路径要跟着改 |
| 5 | 客户端包 | 就绪 | `scripts/package_service.py:17-22,43,46,57,59`、`docs/integration.md:3`、`specs/047-oci-compose/evidence.md:58-60` | 内容与手册一致；同服务包缺许可文件 |
| 6 | 镜像 | 缺口 | `deploy/Dockerfile:1-7`、`deploy/compose.yaml:3-10,26-39`、`docs/operations.md:494-508`、`specs/047-oci-compose/evidence.md:27-28,36-41,54,83`、`docs/PROJECT.md:18` | 仅 linux/amd64；无标签、无健康检查、无许可文件、未推注册表 |
| 7 | 升级与回退路径 | 就绪 | `docs/operations.md:51,129-165,260,537-542,586-597`、`docs/integration.md:209-228`、`specs/063-catalog-acceptance/evidence.md:39-41` | 路径齐备；跨应用版本回退与格式降级未验证或不支持 |
| 8 | 文档齐套 | 缺口 | 见 2.8 | 结构完整、抽查一致；三处要改 |
| 9 | 许可证与第三方许可 | 缺口 | `LICENSE:189`、`README.md:121`、`Cargo.toml:17-21`、`scripts/package_service.py:17-30`、`deploy/Dockerfile:3`、依赖许可统计 | 制品不含任何许可文本；crate 元数据没有 `license` 字段 |
| 10 | SBOM 可行性 | 就绪 | `Cargo.lock`（390 个第三方包）、`cargo metadata --locked --offline`、`package_service.py:41,48`、`docs/operations.md:504-508` | 可行；是否生成、引入哪个工具待 owner 决定 |
| 11 | `publish = false` 的含义 | 就绪 | `Cargo.toml:21`、各 crate `Cargo.toml:6` 的 `publish.workspace = true` | 已澄清，不阻碍内部发布 |
| 12 | CI `quality` | 就绪 | `gh run view 50458184321`、`gh run view 50456160122`、`.github/workflows/ci.yml:1-27` | `main` 当前提交门禁通过 |
| 13 | CI `dependency-security` | 缺口 | `gh run view 50780600378 --json jobs`、`security.yml:1-18`、`specs/043-doris-service-acceptance/evidence.md:79,90-94`、`Cargo.lock:571-584,1853-1855` | 严格审查失败，3 项传递依赖停维 |
| 14 | 依赖更新 PR | 待 owner 决定 | `gh pr list --state open`、`gh pr checks 3`—`7`、`.github/dependabot.yml:1-10` | 5 个 PR 开放，#5 失败；是否合并影响版本方案 |
| 15 | 057—063 规格状态与 M10 评审 | 待 owner 决定 | `specs/057…063-*/spec.toml`、`docs/PROJECT.md:9`、M10 决策评审包 README | 7 个切片仍是 `draft`，45 项决策未评审 |
| 16 | 分发渠道与仓库可见性 | 待 owner 决定 | `gh repo view`、`gh release list`、`git ls-remote --heads origin` | 私有仓库，无公开渠道；发布定位待定 |

### 2.1 版本与标签

- `v0.1.0` 是注释标签，标签对象 `4536982`，指向 `e43e3bc`（2026-12-19 11:42:53 +0800，"feat: 目录验收、独立部署升级恢复与实测记录（063）"），标签说明"metric_view v0.1.0（内部使用）"。
- `git ls-remote --tags origin` 返回 `refs/tags/v0.1.0` = `4536982`、peeled = `e43e3bc`，已推到 origin。
- `v0.1.0..main` 有 5 个提交，`git diff --stat` 是 14 个文件：13 个 `.md` 与 `LICENSE`，没有代码变更。
- `Cargo.toml:18` 是 `version = "0.1.0"`，`Cargo.toml:21` 是 `publish = false`。两个程序的 `--version` 取自 crate 版本（`crates/metric-cli/src/main.rs:19`、`crates/metric-server/src/main.rs:11`）。
- GitHub 上没有 Release。

### 2.2 CHANGELOG

- `CHANGELOG.md:3` 写"仓库尚未发布版本，也没有标签"，与上面的事实不符。
- 全部条目在 `CHANGELOG.md:5` 的 `## [未发布]` 下；`CHANGELOG.md:7-10` 的 2026-12-19 两条（062、063）已包含在 v0.1.0 里。
- v0.1.0 之后没有用户可见变更，所以 `[未发布]` 段落目前应当是空的。

### 2.3 发布说明

- 仓库没有发布说明文件，GitHub 没有 Release。
- 草稿是本目录的 `release-notes-draft.md`，按 0.1.1 写标题；版本号待 owner 决定后替换。

### 2.4 服务包

现状清单共 17 项（`scripts/package_service.py:14-30,43-48`）：

| 类别 | 内容 |
|---|---|
| 程序 | `bin/metric`、`bin/metric-server`、`bin/catalog_upgrade` |
| SQL | `sql/schema.sql`、`sql/upgrade-039.sql`、`sql/managed.sql`、`sql/governance.sql`、`sql/upgrade-042.sql` |
| 手册与样例 | `operations.md`、`integration.md`、`examples/request.json`、`examples/inventory_snapshots.json`、`examples/items.json` |
| 部署模板 | `metric.service`、`compose.yaml` |
| 元数据 | `BUILD.json`、`SHA256SUMS`（16 行，不含自身） |

缺口：

1. **四个可选 SQL 不在包内。** `namespaces.sql`、`discovery.sql`、`external.sql`、`external-cleanup.sql` 要用源码安装（`specs/063-catalog-acceptance/evidence.md:106`；M10 决策评审包 README 第 129 行）。**依赖另一 worker 的改动**：盘点时 `git log main..jimmylu/pkg-optional-sql` 为空，该分支还没有提交。入包后清单是 21 项。
2. **入包后手册路径要跟着改。** `docs/operations.md:169-173,220-224,245-249,262-266` 四处写"在仓库根目录"和 `\i crates/metric-catalog/<名字>.sql`。手册随包交付（`package_service.py:25`），解压目录里没有这条路径，要改成 `sql/<名字>.sql`。基础四个 SQL 已经用 `sql/$file.sql`（`docs/operations.md:113-116`）。
3. **包内没有许可证与第三方许可。** 见 2.9。
4. **来源标记弱。** `BUILD.json` 只有 `version`、`programs`、`host`、`base_commit`、`dirty`、`rustc`（`package_service.py:71-79`），没有标签名和构建时间；`dirty` 是唯一的干净度标记。归档未签名。
5. **镜像不在包内。** 包内 `compose.yaml` 要求 `METRIC_IMAGE` 且 `pull_policy: never`（`deploy/compose.yaml:3,5`），`deploy/Dockerfile` 和镜像归档要另行交付（`docs/operations.md:508`）。

包布局有回归保护：`scripts/test_harness.py:99-137` 断言清单与校验和，`crates/metric-cli/tests/catalog/acceptance/upgrade.rs:10-58` 组装 `bin/catalog_upgrade` 加四个 SQL 的布局并校验 `SHA256SUMS`。

### 2.5 客户端包

- `--client-only` 生成 7 项：`bin/metric`、`BUILD.json`、`integration.md`、3 个 `examples/`、`SHA256SUMS`（`package_service.py:17-22,43,46`）。
- 与 `docs/integration.md:3` 的描述一致；047 验收解包校验并跑过 12 项专项（`specs/047-oci-compose/evidence.md:58-60`）。
- 限制：只能在客户端本机构建（`package_service.py:59-64` 只选 `metric-cli`），没有交叉编译；同样缺许可文件。

### 2.6 镜像

| 维度 | 现状 | 依据 |
|---|---|---|
| 架构 | 仅 `linux/amd64`；无多架构 | `deploy/compose.yaml:4`、`docs/operations.md:502`、`docs/PROJECT.md:18` |
| 基础镜像 | `debian:trixie-slim@sha256:8aa5a7bf5a19…`，只复制 `metric-server` | `deploy/Dockerfile:1-3` |
| 非 root | `USER 65532:65532`，构建时以该身份跑 `--version`；compose 再设 `user` | `deploy/Dockerfile:4-5`、`deploy/compose.yaml:6` |
| 只读根文件系统 | 在 compose 层 `read_only: true`；另 `cap_drop: [ALL]`、`no-new-privileges` | `deploy/compose.yaml:7-9` |
| 网络与密钥 | 无宿主端口；七个文件只读挂到 `/run/secrets`；外部隔离网络 | `deploy/compose.yaml:26-39`、`docs/operations.md:512-521` |
| 进程管理 | `STOPSIGNAL SIGTERM`，compose 30 秒排空；模板不自动重启 | `deploy/Dockerfile:6`、`deploy/compose.yaml:10`、`docs/operations.md:535` |

缺口与待核实：

- **验收基线早于现状。** 047 在基线 `ca11b6f`（2026-12-15）通过 H4702—H4705；之后的 052—063 没有在容器内重跑。047 拉的是 `debian:trixie-slim` 标签（`specs/047-oci-compose/evidence.md:27-28`），记录的 Debian 13 镜像 ID 是 `sha256:7763767…`（`:41`）；`Dockerfile:1` 钉的摘要与那次验收是不是同一个镜像，**待核实**。
- **回退只验证到运行时镜像层。** 同一份二进制换 Debian 12/13 镜像的重建与回退通过；跨应用版本和目录格式降级没有验证（`specs/047-oci-compose/evidence.md:39-41`）。
- **没有 `HEALTHCHECK`，没有 OCI 标签**（版本、来源提交、许可）。`deploy/Dockerfile` 与 `deploy/compose.yaml` 里都没有。
- **没有许可证与第三方许可文件。** `Dockerfile:3` 只复制程序。
- **未推任何注册表。** 仓库内没有 `docker push` 或注册表配置，`gh release list` 为空。交付方式是 `docker image save` 归档加摘要（`docs/operations.md:504-508`）。
- **外部目录同步没有在容器内验收。** 060/061 是 2026-12-18 的切片；镜像里是否有 CA 证书包供 `rustls-native-certs` 读，**待核实**。
- **只读根文件系统下没有 `tmpfs` 声明。** 服务运行不写本地文件这一点没有单独验证记录，**待核实**。
- 多架构、跨主机、生产规模验收未做（`specs/047-oci-compose/evidence.md:83`）。

### 2.7 升级与回退路径

| 路径 | 做法 | 依据 |
|---|---|---|
| 程序升级（043 之后） | 摘流停服，`bin/metric serve` 改为 `bin/metric-server`，更新 unit | `docs/operations.md:51` |
| 目录格式 4→5 | `bin/catalog_upgrade --check` 再 `--apply`，先在备份副本演练 | `docs/operations.md:129-165` |
| 镜像升级与回退 | 换 `METRIC_IMAGE` 标签重建；失败时恢复原标签重建 | `docs/operations.md:537-542` |
| 备份与版本回退 | `pg_dump -Fc` 备份，恢复到空库演练；回退前先备份新增写入 | `docs/operations.md:586-597` |
| 业务模型回滚 | `metric model rollback`，追加一个发布 | `docs/integration.md:209-228` |
| 可选附加表回退 | 停同步、停用实例、删配置；表留在库里，旧版本不读 | `docs/operations.md:260` |

已验证：063 在格式 4 备份副本上跑通 `--check`、`--apply` 和重复 `--apply`，升级前后发布历史、审计事件和任务状态相同（`specs/063-catalog-acceptance/evidence.md:39-41`）。

未验证或不支持：

- 不支持降级 `metric.format`，只能恢复备份（`docs/operations.md:597`）。
- 跨应用版本回退没有实测（`specs/047-oci-compose/evidence.md:41`）。
- 回滚到已撤销的发布返回 `FORBIDDEN`，拿不到 `BINDING_MISMATCH`（`specs/063-catalog-acceptance/evidence.md:94`）。
- 063 的验收全部在本机完成，远端 CI 没有运行（`specs/063-catalog-acceptance/evidence.md:102`）。

### 2.8 文档齐套

| 文档 | 行数 |
|---|---:|
| `README.md` | 121 |
| `docs/README.md` | 60 |
| `docs/PROJECT.md` | 69 |
| `docs/cli-deployment.md` | 592 |
| `docs/operations.md` | 643 |
| `docs/integration.md` | 258 |
| `docs/semantic-interop.md` | 131 |
| `docs/guides/catalog.md` | 150 |
| `docs/guides/console.md` | 17 |
| `docs/guides/doris.md` | 296 |
| `docs/guides/modeling.md` | 358 |

抽查一致：

- 服务端启动参数：`crates/metric-server/src/main.rs:13-34` 对 `README.md:70-81`、`docs/operations.md:7-12`。
- HTTP 路由：`crates/metric-api/src/lib.rs:47-50`、`crates/metric-api/src/catalog.rs:42-83`、`crates/metric-api/src/query.rs:31` 对 `docs/integration.md:7-13,230-248`、`docs/semantic-interop.md:9`。
- CLI 子命令：`crates/metric-cli/src/main.rs:40-57`、`crates/metric-cli/src/model.rs:8-137` 对文档里的 25 种 `metric …` 命令形式。

要改的三处：

1. `CHANGELOG.md:3`（见 2.2）。
2. `docs/operations.md` 四处可选 SQL 路径（见 2.4 第 2 条）。
3. `docs/operations.md:318` 提到 `metric catalog list`。代码里 `catalog` 只有 `register`、`dependents`、`sync`、`external` 四个子命令（`crates/metric-cli/src/model.rs:18-53`），没有 `list`；列模型用的是 `metric model list`。同一说法也出现在 `specs/061-unity-catalog-integration/spec.md:179` 和 `evidence.md:137`。

说明：

- `docs/README.md:30` 写明两本手册随包交付，与 `package_service.py:18,25` 一致。
- `docs/operations.md:601,627` 明确 `scripts/managed_load.py` 与 `scripts/systemd_drill.py` 在源码仓库，包里没有；容量复验和恢复演练要另取源码。
- 没有逐条执行手册命令；`README.md:14` 的"11 个模型、52 个固定计划"和 `docs/semantic-interop.md:102` 的"87 个差分用例"没有复核。
- 门禁不含文档检查（`scripts/check.py:19-29` 的九个阶段）。

### 2.9 许可证与第三方许可

本项目：

- `LICENSE` 是 Apache-2.0 全文（201 行），`LICENSE:189` 写"Copyright 2026 jimmylu"；`README.md:121` 与之一致。
- 仓库里只有 `LICENSE` 一个许可文件，没有 `NOTICE`，没有第三方许可清单。
- `Cargo.toml:17-21` 的 `[workspace.package]` 没有 `license` 字段，`cargo metadata` 显示 11 个工作区 crate 的许可为空。
- 服务包、客户端包（`package_service.py:17-30`）和镜像（`deploy/Dockerfile:3`）都不含 `LICENSE` 或任何第三方许可文本。

第三方依赖（`cargo metadata --locked --offline` 取许可字段，`cargo tree --offline --locked -p <crate> -e normal --target <平台> --prefix none` 取实际依赖图，按名称@版本去重）：

| 程序 | 平台 | 第三方包 | MIT/Apache-2.0 双许可 | 其他 |
|---|---|---:|---:|---:|
| `metric-server` | x86_64-unknown-linux-gnu | 307 | 166 | 141 |
| `metric-server` | x86_64-apple-darwin | 310 | 169 | 141 |
| `metric` | x86_64-unknown-linux-gnu | 109 | 58 | 51 |
| `metric` | x86_64-apple-darwin | 111 | 61 | 50 |
| `catalog_upgrade`（按 `metric-catalog` 的正常依赖计） | x86_64-unknown-linux-gnu | 240 | 128 | 112 |
| `catalog_upgrade`（同上） | x86_64-apple-darwin | 242 | 129 | 113 |

锁文件共 390 个第三方包（含其他平台）和 11 个工作区 crate。服务端 Linux 图的 141 个非双许可包按许可分布：Apache-2.0 47、MIT 42、Unicode-3.0 18、Unlicense/MIT 4、BSD-3-Clause 3、Unlicense OR MIT 3、Apache-2.0 OR ISC OR MIT 3、(MIT OR Apache-2.0) AND Unicode-3.0 3，其余每种 1 到 2 个。

分发二进制时按各许可文本需要随附的内容：

- **本项目。** Apache-2.0 第 4 条要求随附许可副本、保留版权与归属声明、说明改动（无改动）。仓库没有 `NOTICE`，不触发第 4(d) 条。
- **MIT、ISC、BSD、Zlib、0BSD、BSL-1.0、Unicode-3.0。** 要求在副本或实质部分里保留版权声明与许可全文。静态链接进二进制后，发行包本身就是副本，所以要附清单。
- **复合声明要逐字保留。** `aws-lc-sys 0.48.0`（`ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0)`，含 C 代码 AWS-LC，自带第三方声明）、`aws-lc-rs 1.20.0`（`ISC AND (Apache-2.0 OR ISC)`）、`arrow-array 59.3.2`（`Apache-2.0 AND MIT`）、`matchit 0.8.4`（`MIT AND BSD-3-Clause`）、`zstd-sys 2.1.3+zstd.1.5.7`（`BSD-3-Clause AND BSD-2-Clause`）。`ring` 不在两个平台的图里。
- **没有 copyleft。** 两个平台的三个程序依赖图里没有 GPL、LGPL、AGPL 许可的包；锁文件里的 `r-efi`（含 LGPL-2.1-or-later 选项）只在 UEFI 目标，不进交付物。
- **镜像的 Debian 组件。** 基础镜像的 glibc 等组件不在 Cargo 锁文件里。镜像是否保留 `/usr/share/doc` 下的版权文件**待核实**；是否要附 Debian 组件许可清单待 owner 决定。

建议（不执行）：生成一份第三方许可清单（每个包的名称、版本、许可全文），在 `package_service.py` 与 `deploy/Dockerfile` 里随包和镜像分发；给 `[workspace.package]` 加 `license = "Apache-2.0"`（改 `Cargo.toml`，需单独授权）。以上是工程盘点，不是法律意见。

### 2.10 SBOM 可行性

- Rust 侧可行且不需联网：锁文件固定 390 个第三方包，`cargo metadata --locked --offline` 与 `cargo tree --target` 能给出按平台的依赖图，包内有 `SHA256SUMS`。
- 镜像侧需要一次镜像扫描才能覆盖 Debian 组件；交付物是 `docker save` 归档（`docs/operations.md:504-508`），适合离线扫描。
- 工具只给建议，没有安装：`cargo-cyclonedx`、`cargo-syft`、`syft`（能读 `Cargo.lock` 和 docker 归档）、`trivy`，或 nightly 的 `cargo sbom`（`-Z sbom`；本项目固定 1.98.1 稳定版，要另装工具链）。引入新工具要按 `AGENTS.md` 第 8 条先确认用途与维护状态。
- 阻碍：工作区 crate 没有 `license` 字段，生成器会把它们标成未知。

### 2.11 `publish = false` 的含义

- `Cargo.toml:21` 在 `[workspace.package]` 里声明 `publish = false`，11 个 crate 通过 `publish.workspace = true` 继承（如 `crates/metric-server/Cargo.toml:6`）。
- 效果：`cargo publish` 拒绝这些 crate，crates.io 上不会有 `metric-client` 等包，`cargo install metric-client` 不可用。
- 不影响：`cargo build`、`cargo install --path`、tar 包、GitHub Release、容器镜像。
- 它不是分发控制。访问控制靠仓库本身：仓库是私有的（`gh repo view` 返回 `isPrivate: true`）。
- 以后要在 crates.io 发布 SDK 时，需要 `publish = true`、`license`、`description`、`repository`，并确认 `metric-client` 不依赖未发布的路径 crate。

### 2.12 CI `quality`

- 最近一次：运行 `50458184321`，`success`，`headSha` = `3e7f0ed`，push 到 main，2026-12-19T07:09:12Z，7m15s。
- 标签推送：运行 `50456160122`，`success`，`headSha` = `e43e3bc`，2026-12-19T06:46:34Z。
- 工作流在 push 和 PR 上跑 `python3 scripts/check.py`（`.github/workflows/ci.yml:1-27`），不含文档检查。

### 2.13 CI `dependency-security`

- 最近一次：运行 `50780600378`，`failure`，schedule，`headSha` = `3e7f0ed`，2026-12-21T10:29:06Z，4m2s。失败的是第 5 步 `cargo audit --file Cargo.lock --deny warnings`；第 4 步安装 cargo-audit 0.22.1 成功。
- 上一次：运行 `49368454819`，`success`，2026-12-14T19:06:44Z。
- `gh run view 50780600378 --log` 没有返回内容，这次运行具体报了什么**待核实**。
- 按 043 证据（`specs/043-doris-service-acceptance/evidence.md:79,90-94`，公告库 `e38d1f9`，2026-12-15）：0 条已知漏洞，3 条停维警告。

| 停维依赖 | 版本 | RustSec | 引入路径 |
|---|---|---|---|
| `chrono` | 0.4.45 | RUSTSEC-2026-0543 | Arrow 59.3.2、DataFusion 55.2.0 |
| `chrono-tz` | 0.10.4 | RUSTSEC-2026-0555 | 同一规划栈的时区能力 |
| `humantime` | 2.4.0 | RUSTSEC-2026-0542 | `object_store 0.13.2` |

- `Cargo.lock:571-584,1853-1855` 确认三个版本与 043 时相同。
- 工作流只在每周一 03:17 UTC 和手动触发（`.github/workflows/security.yml:2-5`），不挡合并，但也不按提交审查。
- 升级 DataFusion 56 的探针仍有 5 项失败（`specs/043-doris-service-acceptance/evidence.md:98-100`），依赖 PR #5 的 `quality` 也是失败。

### 2.14 依赖更新 PR

| PR | 内容 | `quality` |
|---|---|---|
| #3 | sha2 0.10.9 → 0.11.3 | 通过 |
| #4 | hyper 1.12.0 → 1.13.1 | 通过 |
| #5 | datafusion 55.2.0 → 56.0.0 | 失败 |
| #6 | tokio 1.54.1 → 1.54.2 | 通过 |
| #7 | hyper-util 0.1.21 → 0.1.22 | 通过 |

合并任何一个都会改 `Cargo.lock` 和二进制，属于依赖变更，会影响版本方案。

### 2.15 057—063 规格状态与 M10 评审

- `specs/057-dynamic-source-binding/spec.toml` 到 `specs/063-catalog-acceptance/spec.toml` 七个切片的 `status` 都是 `draft`。
- `docs/PROJECT.md:9` 写明 058—063 的决策"待 owner 评审"。
- 决策评审包在未合并的分支 `docs/m10-bot-team-design`：`docs/plans/2026-12-21-m10-decision-review/README.md` 记 45 项范围类决策，其中 24 项影响 M10 导入范围，5 项难以回退；README 第 129 行记"服务包不含四个可选 SQL"，第 134 行记 063 发现的两个产品行为未修。

### 2.16 分发渠道与仓库可见性

- 仓库是私有的，GitHub 识别许可证为 Apache-2.0，没有描述。
- 没有 Release，没有 release 分支，没有注册表配置。
- `gh api …/branches/main/protection` 返回 403（当前套餐不支持），main 是否有分支保护**待核实**。

## 3. 缺口清单

按对发布的阻断程度排序。

| # | 缺口 | 影响 | 建议处理 | 是否需要单独授权 |
|---|---|---|---|---|
| G1 | `CHANGELOG.md:3` 陈述与事实不符，没有 `[0.1.0]` 段落 | 发布说明与仓库自相矛盾 | 改 `CHANGELOG.md`：加 `[0.1.0] - 2026-12-19` 段落，改开头；新版本加新段落 | 改文件要授权 |
| G2 | 服务包缺四个可选 SQL | 独立部署要用统一目录发现、命名空间、外部目录同步仍需源码 | 等另一 worker 的改动合并；合并后是 21 项 | 合并 PR 要授权 |
| G3 | 入包后 `docs/operations.md` 四处路径仍是仓库路径 | 随包交付的手册在解压目录里跑不通 | 改成 `sql/<名字>.sql` | 改文件要授权 |
| G4 | 制品不含 `LICENSE` 与第三方许可 | 分发二进制不满足许可文本的随附要求 | 生成第三方许可清单，随包和镜像分发 | 改 `package_service.py`、`deploy/Dockerfile` 要授权 |
| G5 | `dependency-security` 失败，3 项传递依赖停维 | 043 的第一项放行前置未满足 | 见 D5 | 视处置而定 |
| G6 | 镜像只有 linux/amd64，无标签、无健康检查，未推注册表 | 非 amd64 主机不能部署；镜像来源只能靠摘要 | 本次维持现状并在说明里写明；标签与健康检查留给后续切片 | 改 `deploy/` 要授权 |
| G7 | `docs/operations.md:318` 的 `metric catalog list` 不存在 | 手册误导读者 | 改成 `metric model list` 或删掉 | 改文件要授权 |
| G8 | 没有 SBOM，`Cargo.toml` 没有 `license` 字段 | 交付物无法回答"里面有什么" | 见 D6 | 改 `Cargo.toml`、引入工具要授权 |
| G9 | 没有发布流程文档 | 发布与回退靠口头约定 | 本文作为流程草案 | 不需要 |

## 4. 待 owner 决定的问题

| # | 问题 | 选项 | 建议 |
|---|---|---|---|
| D1 | 版本号 | (a) 0.1.1；(b) 0.2.0；(c) 沿用 0.1.0 只补文档 | (a)，前提见第 5 节 |
| D2 | 本次发布是否包含可选 SQL 入包 | 等另一 worker 合并后一起发；或推迟到下一次 | 一起发；否则独立部署的外部目录能力仍要源码 |
| D3 | 发布定位 | 内部使用；或公开 | 内部使用。043 未生产放行，仓库是私有的 |
| D4 | 制品放在哪里 | GitHub Release（私有仓库内）；或内部存储 | GitHub Release，便于与标签对应 |
| D5 | 严格依赖审查失败怎么处置 | 接受风险并记录；等上游；升级 DataFusion 56；给审查加豁免 | 接受风险并记录在发布说明里。升级 56 在探针和 PR #5 里都失败；加豁免等于削弱断言（`AGENTS.md` 第 8 条） |
| D6 | 是否生成 SBOM、用哪个工具 | 不生成；`cargo-cyclonedx`；`syft`；`trivy` | 生成。工具需按 `AGENTS.md` 第 8 条先确认 |
| D7 | 第三方许可清单是否在本次发布前补齐 | 补齐；或本次不补并在说明里写明 | 补齐。这是许可文本的要求 |
| D8 | 057—063 仍是 `draft`、45 项决策未评审，是否阻塞发布 | 阻塞；或不阻塞、按草案能力发布 | 不阻塞，但发布说明按"待评审"写 |
| D9 | 是否合并补丁级依赖 PR（#3、#4、#6、#7） | 合并；或发布后再合 | 发布后再合，保持本次发布只含包内容与文档改动 |
| D10 | 是否给 v0.1.0 补建 GitHub Release | 补建；或不补 | 不补。v0.1.0 是内部标签，补建会把"未发布"的历史改成"已发布" |
| D11 | 镜像交付方式 | `docker save` 归档加摘要；或推私有注册表 | 归档，与 `docs/operations.md:504-508` 一致 |
| D12 | 是否有分支保护 | — | 待核实后由 owner 决定是否设置 |

## 5. 版本方案

已推送的 `v0.1.0` 标签不能移动。移动它等于改写发布历史，需要单独授权，也不应该做。三个方案的分歧在于：新制品和 `v0.1.0` 标签怎么对应。

### 方案 (a)：0.1.1

- **适用条件。** `v0.1.0` 之后只有打包内容、文档和测试的改动：`crates/*/src`、`deploy/`（许可文件除外）、API 与 CLI 合同、目录格式、SQL 语义、依赖锁文件都不变。另一 worker 的改动只动 `scripts/package_service.py`、测试和文档。复核命令：`git diff --stat v0.1.0..HEAD -- crates scripts deploy Cargo.toml Cargo.lock`。
- **代价。** 改 `Cargo.toml:18` 的版本，`Cargo.lock` 里 11 个工作区 crate 的版本随之更新，两个程序的 `--version` 输出变成 0.1.1，二进制字节、`BUILD.json`、`SHA256SUMS` 都变。需要新标签 `v0.1.1` 并推送，`CHANGELOG.md` 加 `[0.1.1]` 段落。包布局变了，要从干净提交重建并重跑 063 的 `packaged_upgrade_and_restore` 和 047 的 compose 专项。
- **收益。** 标签与制品一一对应。升级与回退简单：目录格式、绑定、合同都不变，换目录即可。

### 方案 (b)：0.2.0

- **适用条件。** 本阶段合并了任何改变行为或合同的改动。例如 063 发现的两个产品行为（受管路径行数超限 502 改 413、回滚到已撤销发布）、扩展 `bigint_v1` 许可、M10 导入、目录格式 6（059 的 D2）、API 或 CLI 合同变化、依赖大版本升级。盘点时没有已合并的此类改动：`v0.1.0..main` 无代码变更。
- **代价。** `CHANGELOG.md` 要写明行为变化与迁移；合同或格式变化需要升级与回退路径和兼容窗口。依赖大版本升级在 043 探针里是 257 通过、5 失败（`specs/043-doris-service-acceptance/evidence.md:100`），要重跑差分、部署和容量测试。版本号只是信号，不解决兼容问题。

### 方案 (c)：沿用 0.1.0，只补文档

- **适用条件。** 决定本次不发新制品：把可选 SQL 入包推迟，或只更新文档。
- **代价。** 如果仍然分发"v0.1.0 加新包内容"的制品，标签与制品不再对应，只能靠 `BUILD.json` 的 `base_commit` 和归档摘要区分，追溯性差；可选 SQL 缺口继续存在（`specs/063-catalog-acceptance/evidence.md:106`）。如果连制品都不重发，本次没有可发布的东西。

### 推荐

选 **(a) 0.1.1**，前提是另一 worker 的改动只涉及打包脚本、测试和文档，且本阶段不合并任何 `crates/*/src` 或合同改动。若有这类改动合并，改用 (b)。不推荐 (c)，除非 owner 决定推迟可选 SQL。

发布说明草稿按 0.1.1 写标题；owner 选 (b) 或 (c) 时只需改标题和"本次变化"一节。

## 6. 建议的发布步骤

以下步骤都未执行。每一步的输出要留档。

1. **定版本。** owner 回答 D1、D2、D7。
2. **合入改动。** 可选 SQL 入包、`docs/operations.md` 路径、`CHANGELOG.md`、许可清单与包清单、版本号（若选 0.1.1，改 `Cargo.toml` 与 `Cargo.lock`）。走 PR 合到 main。
3. **等门禁。** 合并提交上 `quality` 通过；记录 `dependency-security` 的结论（预计仍失败，按 D5 处置）。
4. **从干净提交构建。** `git status --porcelain` 为空时执行 `python3 scripts/package_service.py` 和 `--client-only`；核对 `BUILD.json` 的 `base_commit` 等于合并提交、`dirty` 为 `false`；记录归档 SHA-256。
5. **构建镜像。** 按 `docs/operations.md:498-506` 执行，`METRIC_IMAGE="metric-server:$(git rev-parse HEAD)"`；记录镜像 ID 与 `metric-server.tar` 的 SHA-256。
6. **在交付机器上复验。** `python3 scripts/check.py`；063 的五个验收（`docs/operations.md:635-641`）；`python3 scripts/check_compose.py`；解包后 `sha256sum -c SHA256SUMS`。
7. **打标签并推送。** `git tag -a v0.1.1 -m "metric_view v0.1.1（内部使用）" <合并提交>`，`git push origin v0.1.1`。需要单独授权。
8. **建 Release 并上传制品。** 正文用审定后的发布说明；上传服务包、客户端包、镜像归档、摘要清单、SBOM（若生成）。需要单独授权。
9. **发布后更新文档。** `CHANGELOG.md` 的 `[0.1.1]` 日期、`README.md` 的当前状态。

## 7. 回退步骤

### 7.1 发布过程本身

- **打标签前发现问题。** 不打标签、不建 Release。已建草稿 Release 就删草稿。
- **标签已推送后发现制品有问题。** 不移动、不删除 `v0.1.1`。撤回 GitHub Release（在说明里标"已撤回"或删除 Release，标签保留），修复后发 0.1.2。
- **上传了错误的制品。** 替换为正确文件并更新摘要清单；已下载的人按新摘要核对。

### 7.2 部署回退（0.1.1 回到 0.1.0）

目录格式、绑定和合同都不变，所以回退是换回旧目录：

1. 摘流，等在途请求结束，`bin/metric audit list` 确认 `active=0`。
2. 停服（`docs/operations.md:567`）。
3. 保留目录库不动；把服务指回 v0.1.0 的解压目录，核对 `SHA256SUMS`。
4. 启动，按 `docs/operations.md:558-563` 做放量检查。
5. 已安装的可选附加表留在库里，旧版本不读取（`docs/operations.md:260`）。

限制：跨应用版本回退没有实测（`specs/047-oci-compose/evidence.md:41`），先在隔离环境演练。

### 7.3 目录格式回退

不支持降级 `metric.format`。提交后要退回，只能恢复配套备份（`docs/operations.md:165,597`）；已有新增写入时先停写、对账，直接恢复旧备份会丢这些记录。

## 8. 需要单独授权的动作

只列不执行。

| 动作 | 说明 |
|---|---|
| 合并 PR 到 main | 含 `scripts/package_service.py`、`docs/operations.md`、`CHANGELOG.md`、`Cargo.toml`、`Cargo.lock`、`deploy/Dockerfile` 的改动 |
| `git tag` | 本地打标签也是写操作 |
| `git push` | 推分支或标签到 origin |
| `gh release create`、`gh release edit` | 建或改 GitHub Release |
| 上传制品 | 归档、镜像 tar、摘要清单、SBOM |
| `docker login`、`docker push` | 如决定推注册表 |
| `cargo publish` | 当前被 `publish = false` 阻止 |
| 仓库设置 | 可见性、分支保护 |
| 引入新工具 | SBOM、第三方许可清单生成工具 |
| 移动或删除 `v0.1.0` 标签 | 不建议 |

## 9. 本次验证记录

| 命令 | 结果 |
|---|---|
| `git show --no-patch v0.1.0`、`git ls-remote --tags origin` | 标签指向 `e43e3bc`，已推送 |
| `git log --oneline v0.1.0..main`、`git diff --stat v0.1.0..main` | 5 个提交，14 个文件（13 个 `.md` 与 `LICENSE`） |
| `gh release list` | 空 |
| `gh run list --workflow quality`、`gh run list --workflow dependency-security` | 见 2.12、2.13 |
| `gh pr list --state open`、`gh pr checks 3`—`7` | 见 2.14 |
| `gh repo view --json visibility,isPrivate,licenseInfo` | PRIVATE，Apache-2.0 |
| `cargo metadata --locked --offline --format-version 1` | 390 个第三方包，11 个工作区 crate |
| `cargo tree --offline --locked -p <crate> -e normal --target <平台> --prefix none` | 见 2.9 的表 |
| `git log main..jimmylu/pkg-optional-sql` | 空 |
| `python3 scripts/check.py` | 见下 |

`python3 scripts/check.py` 在本工作树（基线 `3e7f0ed` 加本目录两文件）上退出码 0，九个阶段全部通过：

| 阶段 | 结果 |
|---|---|
| `scripts/test_harness.py` | 15 项通过 |
| `scripts/check_specs.py` | 69 个切片，0 个错误 |
| `cargo fmt --all --check` | 通过 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 通过 |
| `cargo test --workspace --all-features --locked` | 308 通过，0 失败，51 忽略 |
| `cargo doc --workspace --no-deps --locked` | 通过 |
| `scripts/check_split.py` | 6 项通过 |
| `scripts/check_tls.py` | 6 项通过 |
| `scripts/check_console.py` | 9 项通过 |

这次运行只证明本机门禁通过，不代表远端 CI 通过（`README.md:62`）。门禁不含文档检查，本目录两文件不在它的覆盖范围内。运行期间机器被另一 worker 的 Release 构建占满，耗时没有参考意义。

没有运行：任何写操作、任何发布动作、依赖联网的审查（`cargo audit`）、Docker 构建或镜像拉取、063 的五个验收（需要外部环境）。

## 10. 未确认与限制

- 另一 worker 的可选 SQL 入包改动尚未提交，本文按"入包后"写。
- `dependency-security` 最近一次运行的日志取不到，具体告警内容待核实；本文引用的是 043 在 2026-12-15 的记录。
- `Dockerfile:1` 的基础镜像摘要与 047 验收用的镜像是否同一条待核实。
- 镜像里是否有 CA 证书包、只读根文件系统下服务是否完全不写盘，待核实。
- main 是否有分支保护待核实（API 返回 403）。
- 手册命令没有逐条执行；文档里的性能与规模数字没有复核。
- 第三方许可部分是工程盘点，不是法律意见。
