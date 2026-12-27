# 文档导航

本页按用途列出仓库文档。当前事实以 `main` 的代码和下列手册为准；规格、计划和验证文档是历史记录，不删除、不改写。

## 先读

| 文档 | 读者 | 内容 |
|---|---|---|
| [../README.md](../README.md) | 所有人 | 仓库总览：两层能力、各层入口与门禁 |
| [agent/README.md](agent/README.md) | 所有人 | 平台与智能体层（Genie）简介、快速开始、产品面 |
| [backend/README.md](backend/README.md) | 所有人 | 后端简介、特性、快速开始、构建与测试、配置 |
| [PROJECT.md](PROJECT.md) | 所有人 | 当前产品边界、各切片状态与已知限制 |
| [cli-deployment.md](cli-deployment.md) | 首次部署 | 单机教程：编译、打包、建库、发布并查一次库存 |

## 平台与智能体层（`docs/agent/`）

| 文档 | 内容 |
|---|---|
| [agent/README.md](agent/README.md) | Genie 平台总览：Genie Agents / Genie One / Genie Code、SQL guard、命令与配置 |
| [agent/configurable-subagent.md](agent/configurable-subagent.md) | 配置式 subagent 技术说明 |
| [agent/plans/](agent/plans/) | Genie 设计与实现计划 |
| [agent/research/](agent/research/) | 选型与调研记录（Databricks Genie、Deep Agents、Embabel 等） |
| [agent/migration/](agent/migration/) | metric_view 并入 data_agent 的迁移记录与提交映射表 |
| [agent/architecture/architecture-draft.md](agent/architecture/architecture-draft.md) | 应用与代码架构现状调研草案（基线 `origin/jimmylu/repo-merge-p2` @ `a81280f`，已随 PR #7 合入；只读调研产物） |
| [../openspec/specs/](../openspec/specs/) | 平台与智能体层的能力规格（genie-chat、genie-code、sql-workspace、dashboards、data-catalog、agent-builder、governance、platform-api、web-shell、cli-session） |
| [../web/README.md](../web/README.md) | Web 前端：环境、命令、开发代理与构建产物 |

## 语义层后端（`docs/backend/`）

| 文档 | 内容 |
|---|---|
| [backend/README.md](backend/README.md) | 原 metric_view 仓库根 README：简介、特性、快速开始、构建与测试、配置 |

## 使用指南

| 文档 | 内容 | 对应规格 |
|---|---|---|
| [guides/console.md](guides/console.md) | SQL 控制台、单次 SQL、目录浏览与命名空间 | 047a、047b、055、056 |
| [guides/catalog.md](guides/catalog.md) | 模型目录、血缘与变更检查、发布与回滚、治理与审计、DDL 与退役 | 038—042、052—063 |
| [guides/modeling.md](guides/modeling.md) | 模型定义与消费查询的写法 | 001—011、015—026 |
| [guides/doris.md](guides/doris.md) | 后端能力评估、Doris SQL、执行许可、查询入口与本机验证 | 012—014、027—037 |

## 部署与接入

| 文档 | 内容 |
|---|---|
| [operations.md](operations.md) | 部署边界、数据库准备、配置、容器与 systemd、监控、备份、升级与恢复 |
| [integration.md](integration.md) | 后端自身的 HTTP、CLI 与 Rust SDK 接入合同（不是平台与后端之间的跨层合同；跨层合同尚未存在） |
| [semantic-interop.md](semantic-interop.md) | 外部语义定义的互操作支持矩阵 |

`operations.md` 和 `integration.md` 随服务包和客户端包交付，改动会进入交付物。

## 工程

| 文档 | 内容 |
|---|---|
| [engineering/sdd.md](engineering/sdd.md) | 规格驱动开发流程与切片文件 |
| [engineering/rust.md](engineering/rust.md) | Rust 实现约束 |
| [engineering/semantic-tests.md](engineering/semantic-tests.md) | 语义变更的验收要求 |
| [engineering/harness.md](engineering/harness.md) | 本地与 CI 门禁 |
| [../CONTRIBUTING.md](../CONTRIBUTING.md) | 贡献流程、代码边界、验证命令 |
| [../AGENTS.md](../AGENTS.md) | 给编码 Agent 的开发入口 |

## 决策与历史

| 位置 | 内容 |
|---|---|
| [decisions/](decisions/) | ADR-001—005：M9 统一目录的架构决策记录，owner 于 2026-12-22 接受；ADR-006：三项停维传递依赖的书面风险例外与审查闸门（owner 于 2026-12-22 批准）；ADR-007：进程与模式边界（数据架构师随 PR #7 合入 `main`；产品负责人 2026-12-26 会签，覆盖决策 1—5；决策 5 以 ADR-009 修订后文本为准）；ADR-008：动作归属与动作注册表边界（已会签：产品负责人与数据架构师，2026-12-26；决策 1 动作归属由 owner 裁定）；ADR-009：口径冲突检测、提示方式、名称映射与版本协商（草案，数据架构师主笔，待产品负责人、安全与治理工程师、评测与质量工程师、Rust 平台后端工程师会签；文件 docs/decisions/009-conflict-detection-and-version-negotiation.md，随 ADR-009 PR 合入；合入顺序 #13 → #17） |
| [plans/](plans/) | 设计与迭代计划、M6 架构复盘、M7 资产治理、M9 统一目录 |
| [research/](research/) | 选型与调研记录 |
| [blog/](blog/) | [Rust 代码阅读指引](blog/rust-code-reading-guide.md)、[对象校验说明](blog/serde-object-only.md) |
| [../specs/](../specs/) | 000—063 切片：`spec.md`、`plan.md`、`spec.toml`、`tasks.md`、`evidence.md` |
| [../validation/](../validation/) | 历史验证探针与原始结果 |
| [../metric_view_research.md](../metric_view_research.md) | Spark metric view 的早期调研 |
| [../CHANGELOG.md](../CHANGELOG.md) | `main` 上已合并的变更 |

## 约定

- 文档只写 `main` 已合并的内容；未合并的改动留在分支或 PR。
- 发现手册与代码不符时，以代码为准改手册。规格、计划和验证文档保持原样，差异在手册和变更记录中说明。
- 相对路径以所在文件的位置为准；命令默认从仓库根目录运行。
