# Design

## Context

现有 CLI（`src/genie/cli.py`）是一组一次性命令：`ask` 同步调用后打印最终回答和 artifacts，`evaluate` 跑基准，`seed` / `serve` 是运维命令。动机见 proposal。

后端已有可复用的部分：`build_agent`（Chat 与 Agent 两种模式）、`build_router`（Genie One，子 agent 是编译后的 Genie Agent）、`GenieContext`（记录每次查询的 SQL 与结果）。API 层的 SSE 已经在消费 `compiled.stream(stream_mode="messages")`，但它只处理路由层和子 agent 的最终文本，没有区分事件来源。

写本设计前实测了路由加子 agent 的流式事件（脚本化假模型）：

- `router.stream(..., stream_mode=["messages", "updates"], subgraphs=True)` 产出 `(namespace, mode, data)`。
- 路由层事件的 `namespace` 为空，子 agent 事件带 `tools:<id>` 命名空间。
- 路由决定委派时先发出一条带 `task` 工具调用的消息，之后子 agent 才开始执行。
- 子 agent 的 AI 消息、`run_sql` 的结果消息都会流式传出来；`updates` 模式在模型节点结束时给出完整的 AI 消息。

约束：Python 3.14 + uv；不改变 HTTP API 和现有命令；模型只能通过 guard 后的 SQL 工具访问数据。

## Goals / Non-Goals

**Goals:**

- 一个与入口无关的会话循环，Genie One 与 Genie Agent 共用。
- 事件到终端输出只有一层映射，可以脱离终端单独测试。
- 测试不调用真实模型。

**Non-Goals:**

- 会话落盘与跨进程恢复。
- 认证与会话内切换用户。
- 全屏 TUI、命令历史与自动补全。
- 长会话的自动摘要。

## Decisions

### 会话分层

会话循环、事件提取、终端渲染三层分开：

```text
用户输入 ──▶ Session（入口、agent、模式、历史、身份）
               │  每轮调用 agent/router 的 stream
               ▼
            stream 适配：LangGraph 事件 ──▶ 会话事件
               ▼
            renderer：会话事件 ──▶ 终端输出
```

理由：渲染层可以喂事件列表做纯函数测试，会话循环可以用假模型加假输入流测试。备选方案是把渲染写进循环，测不了。

### 流式来源

直接消费 `stream(stream_mode=["messages", "updates"], subgraphs=True)`。

- `messages` 提供模型文本的增量分片，用于逐字输出。
- `updates` 在模型节点结束时提供完整的 AI 消息，用于识别工具调用（`task`、`run_sql` 等），不需要拼接分片的工具参数。

理由：实测证明子 agent 的事件会带命名空间传出来，能区分路由与子 agent，且委派消息先于子 agent 执行。备选方案：一是非流式调用、只显示最终回答，不满足流式与即时显示命中的要求；二是在工具里用 `stream_writer` 发自定义事件，要改工具签名，侵入后端。

### 事件映射

| 来源 | 事件 | 终端输出 |
|---|---|---|
| 路由层 | 带 `task` 调用的 AI 消息 | 立即显示命中的 agent 名称 |
| 路由层 | 带 `task` 调用但目标 agent 不在可访问列表里的 AI 消息 | 显示无法委派的说明（该 agent 不存在或无权访问）；委派不会发生，也不会有查询 |
| 子 agent 或 agent | AI 文本分片 | 逐字输出 |
| 子 agent 或 agent | 带 SQL 工具调用的 AI 消息 | 显示该次调用的 SQL |
| 子 agent 或 agent | SQL 工具的结果消息 | 结果表；内容为错误时显示错误 |
| 路由层 | 最终 AI 文本 | 逐字输出 |

文本只取自 `messages` 分片，`updates` 只用于工具调用识别，避免同一段文本打印两次。

### 渲染库

使用 `rich`：表格、SQL 代码块、状态提示都由它处理。

理由：产品级输出需要表格与高亮；手工对齐在中文宽度下容易出错。备选方案是纯文本手工对齐，维护成本高。

非 TTY（管道、CI）下关闭颜色与动态效果，保证输出可读。

### 会话历史

会话自己维护消息历史，每轮把完整历史加本轮问题传给 agent，不使用 checkpointer。

理由：Chat 与 Agent 是两个编译后的图，共享同一个 checkpointer 与 `thread_id` 会互相覆盖状态；自己维护历史才能在 `/mode` 切换后保留上下文，`/clear` 也只是清空列表。备选方案是依赖 checkpointer，跨模式切换不可靠。

### 模式切换

会话只保存当前模式变量，Chat 与 Agent 两个编译后的 agent 各构建一次并复用；`/mode` 在下一轮生效。

### Genie One 会话

每轮调用路由的 `stream`。路由层的委派事件显示命中的 agent；子 agent 的事件按上表显示执行过程；路由的最终文本作为回答。路由的历史保留在会话里，子 agent 每轮由路由重新委派，与现有 API 行为一致。

### 身份

`--user` 是 `genie`、`genie one`、`genie agent` 的公共选项，默认 `alice`。整个会话复用同一个 `GenieContext`，每轮开始时清空它的 artifacts。

### 测试策略

- 渲染层：事件列表进、输出文本出。
- 流适配层：脚本化假模型产生的流事件进、会话事件出。
- 会话循环：注入输入流与假模型，覆盖多轮、`/mode`、`/clear`、Ctrl-C、单轮失败、启动失败。

## Risks / Trade-offs

- [真实模型下工具调用参数是分片到达的] → 只从 `updates` 的完整消息里取工具调用，不解析分片。
- [同一段文本可能从两个模式各出现一次] → 文本只认 `messages` 分片；用假模型加断言锁定。
- [rich 在非 TTY 下的输出] → 检测到非 TTY 时关闭颜色与动态效果。
- [长会话上下文不断增长] → 提供 `/clear`；自动摘要留到后续。
- [流式生成中途按 Ctrl-C] → 在消费流的循环里捕获 `KeyboardInterrupt`，回到输入提示。

## Migration Plan

无数据迁移。回滚方式是删除会话模块并还原 `cli.py`。裸 `genie` 从「显示帮助」变为「进入首页」是有意变更。

## Open Questions

- 命令历史与自动补全（`prompt_toolkit`）：可以后加，不影响 spec。
- 会话保存到磁盘：spec 之外，留到后续需求。
