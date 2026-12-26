# 发布准备定稿（T5）

2026-12-22 · 文档与版本号 · 不执行任何发布动作

本目录是"生产放行与发布准备"阶段发布准备一轨的定稿。T3 盘点（[inventory.md](inventory.md)）基于 `main` `3e7f0ed`；本轮在 `main` `a3423a1` 之上定稿，版本号改为 `0.2.0`。`main` 已推送到 origin；`v0.2.0` 已于 2026-12-22 打标签、建 GitHub Release 并上传 6 个资产；镜像没有推注册表。

## 文件

| 文件 | 内容 | 状态 |
|---|---|---|
| [release-notes.md](release-notes.md) | v0.2.0 发布说明：变化、特性、已知限制、安装校验、升级与回退、安全说明、许可证 | 定稿，未发布 |
| [release-process.md](release-process.md) | 发布步骤与回退；每步标出需 owner 单独授权的外部写操作 | 定稿，未执行 |
| [evidence.md](evidence.md) | 本轮实际运行的命令、结果与未运行项 | — |
| [inventory.md](inventory.md) | T3 盘点：16 项清单、版本方案论证、升级回退步骤、需授权动作 | 历史记录，不改写 |

## 与 T3 盘点的差异

| T3 盘点项 | T3 结论（基线 `3e7f0ed`） | 现状 |
|---|---|---|
| 1 版本与标签 | 待 owner 决定，推荐 0.1.1 | owner 定为 `0.2.0`；根 `Cargo.toml` 与 `Cargo.lock` 的 11 个成员已改，锁文件一致。`v0.1.0` 不动，不补建 Release（D10） |
| 2 CHANGELOG | 缺口：开头与事实不符，没有 `[0.1.0]` 段 | 已加 `[0.1.0] - 2026-12-19` 与 `[0.2.0] - 2026-12-22` 两段，开头改写 |
| 3 发布说明 | 草稿 | 定稿为 `release-notes.md`，按 0.2.0 写 |
| 4 服务包 | 缺四个可选 SQL、缺许可文件、手册路径要改 | T4 已把四个可选 SQL 入包并改手册路径；T10 已加两份许可文件 |
| 5 客户端包 | 就绪，缺许可文件 | T10 已加两份许可文件 |
| 6 镜像 | 仅 linux/amd64；无标签、无健康检查、无许可文件、未推注册表 | T10 已加许可文件并把构建上下文改为仓库根目录；其余维持，写进已知限制 |
| 7 升级与回退 | 就绪；跨版本回退未验证 | 不变；`release-process.md` 补上回退步骤 |
| 8 文档齐套 | 三处要改 | `docs/operations.md:318` 的 `metric catalog list` 已改为 `metric model list`；`README.md` 闸门文字改为 `--deny unsound`；`docs/README.md` 补 ADR-006；`docs/cli-deployment.md` 两处版本输出改为 0.2.0；043、063 规格文字对齐 |
| 9 许可证与第三方许可 | 缺口 | T10 已补 `license` 字段与 `THIRD_PARTY_LICENSES.md` |
| 10 SBOM | 可行，是否生成待定 | 本次不生成（D6） |
| 11 `publish = false` | 就绪 | 不变 |
| 12 CI `quality` | `main` 当前提交通过 | 2026-12-22 推送后通过（运行 50987822613，`c2c691e`） |
| 13 CI `dependency-security` | 严格审查失败 | T8 已改闸门为 `--deny unsound`；本机实测退出码 0；2026-12-22 手动触发后远端通过（运行 50987883972，`c2c691e`） |
| 14 依赖更新 PR | 待 owner 决定 | 补丁级 PR 发布后再合（D9）；DataFusion 56 是发布后独立切片 |
| 15 057—063 状态 | 7 个 `draft`，45 项决策未评审 | T1 已转 058—063 为 `implemented`，057 仍 `draft` |
| 16 分发渠道 | 待 owner 决定 | 内部使用，制品放 GitHub Release（D3、D4） |
| G9 没有发布流程文档 | 盘点本文作为草案 | 新增 `release-process.md` |

## 仍需 owner 决定

- 独立查询路径的行数、字节超限是否也改为 413（现为 502 `ROW_LIMIT` / `BYTE_LIMIT`、CLI 退出 1）。
- 目标主机与全规模演练的执行窗口（生产放行一轨）。

已执行（2026-12-22，owner 授权）：合入 `main`、推送、打标签 `v0.2.0`、建 GitHub Release、上传 6 个资产并发布。镜像没有推注册表。
