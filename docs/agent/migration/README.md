# metric_view 合并进 data_agent（迁移记录）

日期：2026-12-26（P2 合并；P3 门禁与 CI；P4 文档与资产）。分支：`jimmylu/repo-merge-p2`（基于 data_agent `main` 的 `30d3dd7`）。全程本地操作：未推送、未改远端设置、未合入 `main`、未改动 metric_view 仓库。

## 合并方式

1. 只读克隆 metric_view 到临时目录（`git clone --no-hardlinks --no-tags`），源仓库工作区与 `.git` 未被写入。
2. 在临时克隆上用 `git-filter-repo` 重写历史：唯一路径改写是 `README.md -> docs/backend/README.md`；其余路径（`crates/`、`specs/`、`scripts/`、`validation/`、`deploy/`、`docs/`、`Cargo.toml`、`Cargo.lock`、`rust-toolchain.toml`、`about.toml`、`about.md.hbs`、`THIRD_PARTY_LICENSES.md`）保持根位。124 个提交全部保留。
3. `git fetch --no-tags <临时克隆> main` 后 `git merge --allow-unrelated-histories`，在合并提交里解冲突。

因为路径改写会重写全部提交哈希，旧仓库的 SHA 与新仓库不再相同。映射表见 [metric_view_commit_map.tsv](metric_view_commit_map.tsv)（`old` = metric_view 原 SHA，`new` = 本分支上的 SHA）。tag `v0.1.0`(4536982)、`v0.2.0`(8ad7f82) 在 P2 **没有**导入也没有重建；P4 已按映射表在本地重建（见下方“决定摘要”的 tag 策略）。

## 决定摘要（P3/P4 追加）

本次迁移（仓库合并 + 门禁与文档收尾）定下的四件事：

1. **合并方式。** 只读克隆 + `git-filter-repo` 重写 + `git merge --allow-unrelated-histories`，在合并提交里解冲突。两侧历史都完整保留（data_agent 33 个提交、metric_view 124 个提交），不 rebase、不 squash、不改写 data_agent 已有提交。
2. **历史重写。** 唯一路径改写是 `README.md -> docs/backend/README.md`（data_agent 侧同步移到 `docs/agent/README.md`，根 `README.md` 新写为平台总览）。代价是全部提交哈希改变；旧仓库 SHA 与新仓库 SHA 的对应关系只保存在 `metric_view_commit_map.tsv`，不再从别处推断。
3. **tag 策略。** 不导入旧仓库的 tag 对象（它们指向已被重写的提交），而是用映射表查出新 SHA 后**在本地重建附注 tag**，附注写明“历史经 filter-repo 重写，原仓库 jimmylu/metric_view，映射表见 docs/agent/migration/”，并保留原 tagger 与原 tagger 日期。目前只建本地 tag，**未推送**；推送与在新仓库重建 Release 属 P5，需 owner 批准。

   | tag | 原 tag 对象 | 原提交 | 本仓库提交 |
   |---|---|---|---|
   | `v0.1.0` | `4536982459052eeeb0f9786cf910820883cca068` | `e43e3bc123a1ecb2064f4a53754bc25fb9cfb196` | `1df1e909c90ae4133c263fb408718a76f3aac6cd` |
   | `v0.2.0` | `8ad7f8264ea9a0f7e7599a89fb34cb03f5ab6c14` | `4da34ee1cd9c9dc462aa619e6395a6ca193055a7` | `79f9cdcae5028ba155e9e8a10dcf5b97c94c7067` |

4. **Doris 保留为可选后端，可选化另立切片。** 后端的执行引擎仍是 Doris，方向是把它降为可选后端；feature 化、引擎替换与门禁矩阵（`scripts/check.py` 里的 `--all-features`）的调整都是独立切片，不在本次合并与门禁收尾范围内，本次**没有**改 `check.py`。

## 冲突处理

| 项 | 处理 |
|---|---|
| `CLAUDE.md` | metric_view 侧是指向 `AGENTS.md` 的符号链接，data_agent 侧是分支管理约定。保留 data_agent 的普通文件并指向 `AGENTS.md`；开发入口以 `AGENTS.md` 为准。 |
| `LICENSE` | 采用 metric_view 版（Apache-2.0，附录 `Copyright 2026 jimmylu`）；data_agent 的占位模板不再使用。 |
| `README.md` | metric_view 版在历史里移到 `docs/backend/README.md`（相对链接已按新位置修正）；data_agent 版移到 `docs/agent/README.md`；根 `README.md` 重写为平台总览。`docs/README.md` 里指向根 README 的导航改为 `backend/README.md`。 |
| `.gitignore` | 两份规则合并，补 `web/node_modules/`、`web/dist/`；`.claude` 收窄为 `.claude/*` + `!.claude/skills`。 |
| `docs/plans`、`docs/research` | data_agent 的在合并前移到 `docs/agent/plans`、`docs/agent/research`（合并前的独立提交），与 metric_view 根位手册不混放。 |
| `.claude/` | 继续跟踪 metric_view 的 `.claude/skills`（符号链接，指向 `.agents/skills`）与 `.agents/skills`（3 个技能）；本地 Claude 设置仍被 `.claude/*` 忽略。 |
| `specs/` 与 `openspec/` | 共存，边界写在 `AGENTS.md` 的“规格体系边界”。 |

## 未导入

`def/`、`target/`、`.artifacts/`、`validation/backends/raw/`、`.DS_Store`、`untitled.botworld`、`Git.control`、`web/dist`、`data/*.duckdb`、`workspace/`、`vendor/`。已核对 metric_view 全部历史路径（含所有分支）与合并后的索引，这些路径都不在其中。

## 遗留

- Doris 仍是硬依赖；feature 化与门禁矩阵调整另立切片（见“决定摘要”第 4 条）。
- 旧仓库 `jimmylu/metric_view` 的历史链接仍出现在 `specs/*/evidence.md`、`docs/plans/`、`docs/research/` 与 `docs/backend/README.md` 的发布资产链接里：它们记录的是旧仓库上的 CI 运行、PR 与已上传的 Release 资产，改指新仓库会变成死链并篡改证据链，因此保留原地址并在当前文档里标明仓库已并入 `jimmylu/dataagent`。新仓库重建 Release（P5）后再改发布资产链接。
- `docs/PROJECT.md` 的产品边界已由产品负责人与数据架构师于 2026-12-26 会签通过；ADR-007（进程与模式边界）由数据架构师会签并随 PR #7 合入 `main`，产品负责人于 2026-12-26 会签、覆盖决策 1—5，决策 5 以 ADR-009 修订后文本为准。（迁移当时的记录是「均为草案，待会签」，现已过时。）
