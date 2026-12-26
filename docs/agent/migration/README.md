# metric_view 合并进 data_agent（P2 迁移记录）

日期：2026-12-26。分支：`jimmylu/repo-merge-p2`（基于 data_agent `main` 的 `30d3dd7`）。全程本地操作：未推送、未改远端设置、未合入 `main`、未改动 metric_view 仓库。

## 合并方式

1. 只读克隆 metric_view 到临时目录（`git clone --no-hardlinks --no-tags`），源仓库工作区与 `.git` 未被写入。
2. 在临时克隆上用 `git-filter-repo` 重写历史：唯一路径改写是 `README.md -> docs/backend/README.md`；其余路径（`crates/`、`specs/`、`scripts/`、`validation/`、`deploy/`、`docs/`、`Cargo.toml`、`Cargo.lock`、`rust-toolchain.toml`、`about.toml`、`about.md.hbs`、`THIRD_PARTY_LICENSES.md`）保持根位。124 个提交全部保留。
3. `git fetch --no-tags <临时克隆> main` 后 `git merge --allow-unrelated-histories`，在合并提交里解冲突。

因为路径改写会重写全部提交哈希，旧仓库的 SHA 与新仓库不再相同。映射表见 [metric_view_commit_map.tsv](metric_view_commit_map.tsv)（`old` = metric_view 原 SHA，`new` = 本分支上的 SHA）。tag `v0.1.0`(4536982)、`v0.2.0`(8ad7f82) 本次**没有**导入也没有重建；重建时用映射表查新 SHA，属于 P4。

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

- Doris 仍是硬依赖；可选化、引擎替换、CI workflow 改动、tag 重建都是后续切片。
- `docs/PROJECT.md` 写“不建设 Web 前端”，与本仓库的 `web/` 冲突，需要 owner 决定如何重写边界（方案 §8-2）。
- 旧仓库 `jimmylu/metric_view` 的 release 链接仍出现在 `docs/backend/README.md` 等文档里，统一改新仓库链接属于 P4。
