# Proposal

## Why

CLI 现在是开发工具：`ask`、`evaluate` 等命令跑一次就退出，输出是整段文本，只适合测试和调试。后端已经具备路由、流式执行和按用户授权的能力，但用户没有一个可以持续对话的入口。现在把 CLI 做成产品级入口：进入后是交互会话，回答实时流式输出。

## What Changes

- 裸 `genie` 进入交互首页，选择 Genie One 或某个 Genie Agent；`genie one`、`genie agent` 两个子命令直达对应会话。
- 会话是多轮对话并保留上下文；模型文本逐字流式输出；执行 SQL 时显示 SQL 和结果表。
- `genie one` 会话在路由决定的瞬间显示命中的 Genie Agent，随后流式输出该 agent 的执行过程和回答。
- `genie agent` 会话默认使用 Chat mode，会话内用 `/mode` 在 Chat 与 Agent 两种模式之间切换。
- 会话内提供基础命令（`/help`、`/exit`、`/clear`、`/mode`、`/agents`）；Ctrl-C 取消当前轮次而不退出，Ctrl-D 退出。
- 现有开发命令 `seed`、`agents`、`ask`、`evaluate`、`serve` 保留，行为不变。
- 不在范围内：Web 界面、会话落盘持久化、真实身份认证。

## Capabilities

### New Capabilities
- `cli-session`: 交互式 CLI 会话。覆盖入口选择（首页与直达子命令）、多轮对话与上下文、流式输出（模型文本与工具事件）、Genie One 命中 agent 的显示、Chat 与 Agent 模式切换、会话内命令与中断处理。

### Modified Capabilities

无。项目当前没有已有 spec。

## Impact

- 代码：`src/genie/cli.py` 增加入口与子命令；新增会话模块（会话循环、事件渲染）；`src/genie/runtime/` 与 `src/genie/one/` 如需补充流式辅助则只做增量，不改变现有行为；新增对应测试；更新 README。
- 依赖：可能新增一个终端渲染库，在 design 中确定。
- HTTP API 不变。
