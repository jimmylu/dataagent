# CLAUDE.md

本文件为 Claude Code 在本仓库工作时提供约定。开发入口、门禁命令与两套规格体系（`specs/` 与 `openspec/`）的边界见 [AGENTS.md](AGENTS.md)；本文件只保留分支管理约定。

## 分支管理

临时开发分支的 PR 合并到远端 `main` 后，自动删除该分支的本地分支和远端分支，不需要逐次询问。

- 删除前先 `git fetch origin --prune`，并确认分支顶端是 `origin/main` 的祖先（`git merge-base --is-ancestor origin/<分支> origin/main`）。
- 未合并的分支保留，并告知用户。
- 不删除 `main`。
- 删除后说明删了哪些分支。
