# Deep Agents 能力核查（事实调研）

- 调研对象：`vendor/deepagents/`（LangChain 的 Deep Agents，Python 多包仓库）的源码与仓库内文档。
- 调研日期：2026-12-24。
- 方法：只依据源码与仓库内文档（README.md、AGENTS.md、ARCHITECTURE.md、THREAT_MODEL.md、DEVELOPMENT.md、各 libs 的 README/CHANGELOG/pyproject、源码 docstring、测试）。不引用记忆或二手资料，不给建议或结论。
- 出处格式：`相对仓库根目录的路径:行号`。无法从源码确认的一律写「未在源码中确认」。
- 对照背景：Databricks Genie 类数据 AI 助手（按用户身份的数据授权、语义层、NL→SQL 复合系统、多步 Agent mode、benchmarks + LLM judge、Conversation API / SSE、MCP）。

---

## 1. 版本与许可

### 1.1 各包版本、许可证、Python 版本

| 包 | 版本 | 许可 | requires-python | 成熟度标记 | 出处 |
|---|---|---|---|---|---|
| `deepagents`（SDK） | 0.7.56 | MIT | `>=3.11,<4.0` | `Development Status :: 4 - Beta` | `vendor/deepagents/libs/deepagents/pyproject.toml:2-3`、`:7-8`、`:11` |
| `deepagents-code` | 0.2.30 | MIT | `>=3.14,<3.15` | Beta | `vendor/deepagents/libs/code/pyproject.toml:6-7`、`:10`、`:13`、`:16` |
| `deepagents-acp` | 0.1.1 | MIT | `>=3.11,<4.0` | `3 - Alpha` | `vendor/deepagents/libs/acp/pyproject.toml:6-7`、`:10-11`、`:18` |
| `deepagents-talon` | 0.1.3 | MIT | `>=3.14,<3.15` | `3 - Alpha` | `vendor/deepagents/libs/talon/pyproject.toml:6-7`、`:10-11`、`:14` |
| `deepagents-evals` | 0.0.1 | MIT | `>=3.14,<3.15` | `3 - Alpha` | `vendor/deepagents/libs/evals/pyproject.toml:2-3`、`:6-7`、`:10` |
| `langchain-daytona` | 0.0.10 | MIT | `>=3.11,<4.0` | — | `vendor/deepagents/libs/partners/daytona/pyproject.toml:8`、`:22-23` |
| `langchain-modal` | 0.0.9 | MIT | `>=3.11,<4.0` | — | `vendor/deepagents/libs/partners/modal/pyproject.toml:8`、`:22-23` |
| `langchain-runloop` | 0.0.8 | MIT | `>=3.11,<4.0` | — | `vendor/deepagents/libs/partners/runloop/pyproject.toml:8`、`:22-23` |
| `langchain-vercel-sandbox` | 0.0.3 | MIT | `>=3.11,<4.0` | — | `vendor/deepagents/libs/partners/vercel/pyproject.toml:8`、`:22-23` |
| `langchain-quickjs` | 0.4.3 | MIT | `>=3.11,<4.0` | `3 - Alpha` | `vendor/deepagents/libs/partners/quickjs/pyproject.toml:8`、`:12`、`:21-22` |

- 仓库根 LICENSE 文件存在：`vendor/deepagents/LICENSE`；`vendor/deepagents/libs/deepagents/LICENSE`。
- monorepo 说明「each package independently versioned」：`vendor/deepagents/libs/README.md:6`；包清单表：`vendor/deepagents/libs/README.md:21-28`。
- SDK 最新 changelog 条目为 0.7.56（2026-12-23）：`vendor/deepagents/libs/deepagents/CHANGELOG.md:5-14`。

### 1.2 关键依赖

- SDK 声明依赖：`langchain>=1.7.1,<2.0.0`、`langchain-core>=1.9.6,<2.0.0`、`langchain-anthropic>=1.9.3,<2.0.0`、`langchain-google-genai>=4.4.3,<5.0.0`、`langgraph>=1.3.6,<2.0.0`、`langsmith>=0.18.2`、`packaging>=23.2`、`wcmatch>=11.0`（`vendor/deepagents/libs/deepagents/pyproject.toml:22-31`）。
- 可选依赖：`aws`（langchain-aws）、`quickjs`（langchain-quickjs）、`video`（av、pillow）（`vendor/deepagents/libs/deepagents/pyproject.toml:33-36`）。
- lock 文件解析出的实际版本：`langchain 1.7.1`（`vendor/deepagents/libs/deepagents/uv.lock:1045-1046`）、`langchain-core 1.9.6`（`:1088-1089`）、`langchain-anthropic 1.9.3`（`:1059-1060`）、`langgraph 1.3.6`（`:1192-1193`）、`langsmith 0.18.2`（`:1251-1252`）。
- `deepagents-code` 精确钉住 SDK 版本 `deepagents==0.7.56`（`vendor/deepagents/libs/code/pyproject.toml:28`）。

### 1.3 README 对定位与成熟度的描述（原文）

- 定位：「Deep Agents is an open source agent harness — an opinionated agent that runs out of the box. Extend, override, or replace any piece.」（`vendor/deepagents/README.md:24`；同 `vendor/deepagents/libs/deepagents/README.md:21`）
- 四条原则原文（`vendor/deepagents/README.md:26-31`）：
  - 「**Opinionated** — defaults tuned for long-horizon, multi-step work」
  - 「**Extensible** — override or replace any piece without forking」
  - 「**Model-agnostic** — works with any LLM that supports tool calling: frontier, open-weight, or local」
  - 「**Production-ready** — built on LangGraph (streaming, persistence, checkpointing) with first-class tracing, evaluation, and deployment via LangSmith」
- 与 LangChain / LangGraph 的关系：「LangGraph is the graph runtime. LangChain's `create_agent` is a minimal agent harness on top of it. Deep Agents is a more opinionated harness on top of `create_agent` — same building blocks, but with filesystem, sub-agents, context management, and skills bundled in.」（`vendor/deepagents/README.md:74`）
- 生产可用性自述：「**Can I use this in production?** Yes! Deep Agents is built on LangGraph, designed for production agent deployments.」（`vendor/deepagents/README.md:80-82`）
- 灵感来源：「Inspired by Claude Code: an attempt to identify what makes it general-purpose, and push that further.」（`vendor/deepagents/README.md:111`）
- pyproject 描述：「Production-ready, extensible agent harness with a built-in filesystem and context management, sub-agent delegation, skills, and long-term memory.」（`vendor/deepagents/libs/deepagents/pyproject.toml:5`）
- 安全立场：「Deep Agents follows a "trust the LLM" model. The agent can do anything its tools allow. Enforce boundaries at the tool/sandbox level, not by expecting the model to self-police.」（`vendor/deepagents/README.md:115`；同 `vendor/deepagents/libs/deepagents/README.md:95`）
- 版本/发布策略只给外链（`vendor/deepagents/README.md:103-104`），仓库内未附策略正文。

---

## 2. 核心编程模型

### 2.1 `create_deep_agent` 做了什么

- 签名（全部参数）：`model, tools, *, system_prompt, middleware, subagents, skills, memory, permissions, backend, interrupt_on, response_format, state_schema, context_schema, checkpointer, store, debug, name, cache`，返回 `CompiledStateGraph`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:330-350`）。
- 组装步骤（架构文档原文）：「1. Resolves the requested chat model and any provider or harness profile that applies to it, 2. Resolves the backend used by filesystem, skills, memory, and `execute` behavior, 3. Assembles the main-agent middleware stack, 4. Builds the default general-purpose subagent and any caller-provided subagents, 5. Composes the system prompt (from caller instructions, SDK defaults, and profile text), and 6. Calls LangChain's `create_agent(...)` to produce the runnable agent graph.」（`vendor/deepagents/libs/ARCHITECTURE.md:38-45`）
- 实现最终调用 `create_agent(...)` 并 `.with_config({"recursion_limit": 9_999, "metadata": {"ls_integration": "deepagents", ...}})`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:1131-1153`）。
- 默认 backend 为 `StateBackend()`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:774`）。
- 系统提示拼装顺序 `USER` → `BASE` → `SUFFIX`；`system_prompt=None` 且无 profile 时「the model receives no system message」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:404-423`、`:777-790`）。
- 默认 state schema 为 `DeepAgentState`，其 `messages` 用 `DeltaChannel` reducer「to reduce checkpoint growth from O(N²) to O(N)」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:77-80`、`:1143`）。
- 公开导出（`vendor/deepagents/libs/deepagents/deepagents/__init__.py:24-47`）。

### 2.2 内置工具清单

- docstring 原文：「By default, this agent has access to the following tools: `ls`, `read_file`, `write_file`, `edit_file`, `glob`, `grep`: file operations / `execute`: run shell commands / `task`: call subagents」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:353-357`）。
- 文件系统工具名全集（可传给 `FilesystemMiddleware(tools=...)` 的白名单）：`ls, read_file, write_file, edit_file, delete, glob, grep, execute`（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:1726-1727`）。
- `execute` 仅在 backend 实现 `SandboxBackendProtocol` 时可用：「The `execute` tool allows running shell commands if the backend implements `SandboxBackendProtocol`. For non-sandbox backends, the `execute` tool will return an error message.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:359-361`）；运行时按 backend 能力移除 `execute` / `delete`（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:3197-3221`、`:3502-3519`）。
- 异步子 agent 工具（仅当传入 `AsyncSubAgent` 时）：`start_async_task`（`vendor/deepagents/libs/deepagents/deepagents/middleware/async_subagents.py:944-945`）、`check_async_task`（`:1144-1147`）、`update_async_task`（`:1299-1301`），以及 `cancel_async_task` / `list_async_tasks` 的入参 schema（`:286`、`:292`）。
- 可选的 `compact_conversation` 工具由 `SummarizationToolMiddleware` 提供（不在默认栈中）：`vendor/deepagents/libs/deepagents/deepagents/middleware/summarization.py:10-14`。
- **`write_todos`（待办/计划工具）已不在默认栈中**。CHANGELOG 原文：「`create_deep_agent` no longer includes `TodoListMiddleware` by default, the `write_todos` tool, `todos` state channel, and todo-planning prompt are now absent. Pass `middleware=[TodoListMiddleware()]` to restore them on the main agent; add it to each `SubAgent`'s middleware to restore them there.」（`vendor/deepagents/libs/deepagents/CHANGELOG.md:568`）。`TodoListMiddleware` 来自 `langchain.agents.middleware`，只有 Codex harness profile 显式加回：「Includes `TodoListMiddleware` (the `write_todos` tool) since the Codex system prompt references reconciling TODO/plan items via `write_todos`; the SDK no longer provides it by default.」（`vendor/deepagents/libs/deepagents/deepagents/profiles/harness/_openai_codex.py:19`、`:72-77`）。
- 文档与代码不一致：`THREAT_MODEL.md` 的架构图与 TB1 说明仍把 `TodoList` 列为默认中间件（`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:56`、`:160`），但 `graph.py` 的实际栈中没有它（`vendor/deepagents/libs/deepagents/deepagents/graph.py:1025-1094`）。

### 2.3 agent loop 如何驱动

- 三层结构：「Deep Agents opinionated harness: defaults, middleware, backends, profiles / LangChain agent abstraction: model + tools + middleware -> agent loop / LangGraph runtime: state, checkpoints, streaming, interrupts」（`vendor/deepagents/libs/ARCHITECTURE.md:16-20`）。
- 「Deep Agents is an opinionated harness *on top of* `create_agent()`. It does not introduce a new runtime.」（`vendor/deepagents/libs/ARCHITECTURE.md:26`）
- 执行期：「On each turn, LangGraph drives the agent loop. The model receives a message history, a system prompt, and a set of tools. It may respond directly or request tool calls. Tool results are appended to state, and the loop continues until the model produces a final response.」（`vendor/deepagents/libs/ARCHITECTURE.md:51`）
- 中间件能做的事（原文列举）：「Adding or removing tools from the current model request / Injecting filesystem, memory, skills, subagent, or human-in-the-loop instructions into the final system prompt / Summarizing/compacting or offloading message history as context grows / Storing typed values in graph state for later middleware or tools / Enforcing filesystem permissions before a (built-in) filesystem tool runs.」（`vendor/deepagents/libs/ARCHITECTURE.md:53-59`）
- 中间件 vs 普通工具的区别：「A callable passed through `tools=` is different: it is only invoked after the model *chooses to use* that tool. It cannot rewrite the tool list or prompt before the model call.」（`vendor/deepagents/libs/ARCHITECTURE.md:61`；更详细说明见 `vendor/deepagents/libs/deepagents/deepagents/middleware/__init__.py:15-48`）

### 2.4 「计划」是 todo 清单还是真正的规划器

- 源码中**没有**任何规划器（planner）实现：未在源码中确认。`deepagents/` 下与 todo 相关的只有 profile 对 `TodoListMiddleware` 的引用（`vendor/deepagents/libs/deepagents/deepagents/profiles/harness/_openai_codex.py:19`、`:72-77`；`vendor/deepagents/libs/deepagents/deepagents/profiles/harness/_nvidia_nemotron_3_ultra.py:378`）。
- 架构文档把「planning」列为 base scaffolding 的能力之一（`vendor/deepagents/libs/ARCHITECTURE.md:69`），但默认栈里对应的 `TodoListMiddleware` 已被移除（见 2.2）。
- 剩下的「计划」能力是提示词层面的：遗留的 base prompt 里有「Understand first / Act / Verify」等行为准则（`vendor/deepagents/libs/deepagents/deepagents/graph.py:83-125`，该常量本身已弃用，见 16 节）；Codex profile 的 system prompt suffix 里有「Plan Hygiene」段落要求用 `write_todos` 对账（`vendor/deepagents/libs/deepagents/deepagents/profiles/harness/_openai_codex.py:62-65`）。
- 若要 todo 清单，需自行 `middleware=[TodoListMiddleware()]`（`vendor/deepagents/libs/deepagents/CHANGELOG.md:568`）；单测覆盖见 `vendor/deepagents/libs/deepagents/tests/unit_tests/test_todo_middleware.py:1-53`。

### 2.5 中间件架构：扩展与覆盖

- 默认栈顺序（docstring 原文列举）：
  - Base stack：`FilesystemMiddleware` → `SubAgentMiddleware`（若有 inline subagent）→ `SummarizationMiddleware` → `PatchToolCallsMiddleware` → `AsyncSubAgentMiddleware`（若提供异步 subagent）；「*User middleware is inserted here.*」
  - Tail stack：harness profile `extra_middleware` → `SkillsMiddleware`（若 `skills`）→ `ToolSearchMiddleware`（若传入）→ Anthropic/Bedrock/Fireworks prompt caching → `MemoryMiddleware`（若 `memory`）→ `HumanInTheLoopMiddleware`（若 `interrupt_on`）→ `UnsupportedContentMiddleware` → `ModelRefusalMiddleware` → `_ToolExclusionMiddleware`（若 profile 有 `excluded_tools`）
  - 出处：`vendor/deepagents/libs/deepagents/deepagents/graph.py:424-474`；实际装配代码 `vendor/deepagents/libs/deepagents/deepagents/graph.py:1024-1111`。
- 按名字覆盖：「If its `.name` matches a name still present in `base`: replace in-place, preserving stack order. Otherwise: a brand-new entry lands after the last `core_names` member」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:265-272`；实现 `:259-297`，主 agent 调用点 `:1101`）。
- 不可排除的脚手架：`FilesystemMiddleware`、`SubAgentMiddleware`。「Removing any of these silently breaks core features: `FilesystemMiddleware` backs every built-in file tool and now also enforces `permissions` rules (a security guarantee), while `SubAgentMiddleware` backs the `task` tool handler.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:300-315`）
- `HarnessProfile.excluded_middleware` 可过滤栈，匹配不到任何条目会 `ValueError`，排除受保护类也会 `ValueError`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:476-485`、`:1095-1129`）。
- `excluded_tools` 用于隐藏工具（`vendor/deepagents/libs/deepagents/deepagents/graph.py:399-402`、`:1110-1111`；实现 `vendor/deepagents/libs/deepagents/deepagents/middleware/_tool_exclusion.py:34-49`）。
- 自定义 `FilesystemMiddleware` / `SkillsMiddleware` 未配 permissions 时继承 agent 的规则，冲突则 `ValueError`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:245-256`、`:426-428`）。
- 带 `bind_backend` 方法的中间件会在建图前拿到 backend（`vendor/deepagents/libs/deepagents/deepagents/graph.py:238-242`、`:492-495`）。
- 子 agent 有自己的中间件栈（`vendor/deepagents/libs/ARCHITECTURE.md:73`；装配代码 `vendor/deepagents/libs/deepagents/deepagents/graph.py:851-916`）。

---

## 3. 子 agent

### 3.1 三种定义形式

- 「This collection supports three forms: `SubAgent`: A declarative synchronous subagent spec. / `CompiledSubAgent`: A pre-compiled runnable subagent. / `AsyncSubAgent`: A remote/background subagent spec.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:498-502`）
- 声明式 `SubAgent`（TypedDict）字段与行号：`name`（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:141-142`）、`description`（`:144-148`）、`tools`（`:150-154`）、`model`（`:156-160`）、`middleware`（`:162-190`）、`interrupt_on`（`:192-193`）、`skills`（`:195-199`）、`permissions`（`:201-210`）、`response_format`（`:212-254`）、`system_prompt`（`:256-262`）、`mode`（`:264-275`）。
- 预编译 `CompiledSubAgent`：`name` / `description` / `runnable` / `mode`（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:278-362`）。其 state schema 必须含 `messages` 键（`:281-286`），且不继承 `create_deep_agent(state_schema=...)`（`:288-293`）。
- 任何 LangGraph `CompiledStateGraph` 都可作为子 agent 传入：「any LangGraph `CompiledStateGraph` can be passed in as a sub-agent to a Deep Agent」（`vendor/deepagents/README.md:88`）。
- 异步 `AsyncSubAgent`：`name` / `description` / `graph_id` / `url` / `headers`（`vendor/deepagents/libs/deepagents/deepagents/middleware/async_subagents.py:66-126`）。
- 未提供名为 `general-purpose` 的子 agent 时自动补一个默认的（`vendor/deepagents/libs/deepagents/deepagents/graph.py:531-536`、`:949-1022`；基础 spec `vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:575-580`）；可用 `GeneralPurposeSubagentProfile(enabled=False)` 关掉，关掉且无同步子 agent 时不暴露 `task` 工具（`vendor/deepagents/libs/deepagents/deepagents/graph.py:487-490`、`:531-536`）。
- 子 agent 名字必须唯一（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:379-392`）。

### 3.2 上下文隔离

- 默认隔离：「By default the subagent is isolated: it receives only the delegated task description.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:125-127`）
- 隔离模式的状态构造：除排除键外的 state + `messages = [HumanMessage(content=description)]`（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:942-944`）。
- 排除键集合 `_EXCLUDED_STATE_KEYS`：`messages, todos, structured_response, skills_metadata, pinned_skills, _skill_tools_disclosed, _deepagents_forked_context, rubric`，外加各中间件 state schema 上的私有字段（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:456-487`；私有字段注入 `vendor/deepagents/libs/deepagents/deepagents/graph.py:1112-1118`）。
- fork 模式（实验性）：继承父会话历史与 state，并镜像父的 prompt 生成中间件以重建同一 system prompt；不能自定义 `skills`；fork 内再调 `task` 会被拒绝（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:264-275`、`:921-941`、`:91-93`、`:952-953`；`_FORK_EXCLUDED_STATE_KEYS` `:54-73`）。
- 返回给父 agent 的只有最终消息或 `structured_response`：「The calling agent only sees your final assistant message, not your intermediate work, tool results, or status tracking.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:451-454`；`:295-298`）
- 子 agent 未改动的 state 键会被丢弃，以避免并行 `task` 冲突（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:490-500`）。
- 父的 callbacks / tags / configurable 自动传到子 agent（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:965-977`）。

### 3.3 同步 / 异步

- 同步：`task` / `atask` 两个实现，同一 `StructuredTool`（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:947`、`:988`、`:1035-1042`），阻塞直到完成。
- 异步（后台）：`AsyncSubAgentMiddleware` 通过 LangGraph SDK 在远程 Agent Protocol 服务器上发起后台 run，立即返回 task id：「Unlike synchronous subagents (which block until completion), async subagents return a task ID immediately, allowing the main agent to monitor progress and send updates while the subagent works.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/async_subagents.py:1-9`）
- 异步子 agent 兼容 LangGraph Platform（托管）与自托管服务器（`vendor/deepagents/libs/deepagents/deepagents/middleware/async_subagents.py:73-74`）；省略 `url` 时走进程内 ASGI transport，且只支持异步入口（`:81-86`）。
- 异步子 agent 的鉴权由 SDK 读环境变量（`LANGGRAPH_API_KEY` / `LANGSMITH_API_KEY` / `LANGCHAIN_API_KEY`），自托管可传 `headers`（`vendor/deepagents/libs/deepagents/deepagents/middleware/async_subagents.py:76-79`）。
- `task` 工具入参 schema 拒绝未知键（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:507-542`）；`subagent_type` 必须是已注册名字，否则返回错误文本（`:954-956`）。

### 3.4 每个子 agent 能否用不同模型和工具

- 能。`model`：「Override the main agent's model. Use `'provider:model-name'` format.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:156-160`）；装配时逐个子 agent 解析模型与 profile（`vendor/deepagents/libs/deepagents/deepagents/graph.py:825-829`）。
- `tools`：「If not specified, inherits tools from the main agent via `default_tools`.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:150-154`；实现「Inherit parent tools unless the subagent declares its own」`vendor/deepagents/libs/deepagents/deepagents/graph.py:923-929`）。
- 子 agent 还可单独指定 `middleware`、`interrupt_on`、`skills`、`permissions`、`response_format`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:504-508`）。
- 示例佐证：`examples/deploy-gtm-agent` 的子 agent 用不同模型（`vendor/deepagents/examples/deploy-gtm-agent/subagents/market-researcher/agent.json:2-3`）。

---

## 4. 文件系统与状态

### 4.1 可插拔后端

- 公开后端清单（`vendor/deepagents/libs/deepagents/deepagents/backends/__init__.py:12-24`）：`CompositeBackend`、`ContextHubBackend`、`FilesystemBackend`、`LangSmithSandbox`、`LocalShellBackend`、`StateBackend`、`StoreBackend`。
- `StateBackend`（默认）：「Stores files in agent state (ephemeral)... Files persist within a conversation thread but not across threads.」（`vendor/deepagents/libs/deepagents/deepagents/backends/state.py:38-46`）
- `FilesystemBackend`：直接读写宿主文件系统；docstring 明确列出安全风险与建议（「Agents can read any accessible file, including secrets... For production environments, prefer `StateBackend`, `StoreBackend` or `SandboxBackend`」）（`vendor/deepagents/libs/deepagents/deepagents/backends/filesystem.py:196-221`）；`virtual_mode` 当前默认 `True`（`:224-264`）。
- `LocalShellBackend`：「It provides NO sandboxing or isolation - all operations run directly on the host machine with full system access.」（`vendor/deepagents/libs/deepagents/deepagents/backends/local_shell.py:1-6`）；默认命令超时 120 秒（`:38-39`）。
- `StoreBackend`：「Uses LangGraph's Store for persistent, cross-conversation storage. Files are organized via namespaces and persist across all threads. Files are scoped by the caller-supplied `namespace` factory (e.g. per-user or per-assistant isolation).」（`vendor/deepagents/libs/deepagents/deepagents/backends/store.py:111-118`）
- `CompositeBackend`：「Routes operations to different backends based on path prefixes.」（`vendor/deepagents/libs/deepagents/deepagents/backends/composite.py:1-6`）
- `BaseSandbox`（沙箱基类）：「Concrete subclasses implement `execute()` and `upload_files()`; all other operations are derived from those.」（`vendor/deepagents/libs/deepagents/deepagents/backends/sandbox.py:1-12`）
- `LangSmithSandbox`（`vendor/deepagents/libs/deepagents/deepagents/backends/langsmith.py:1`）、`ContextHubBackend`（LangSmith Hub agent repo 持久化，`vendor/deepagents/libs/deepagents/deepagents/backends/context_hub.py:1`）。
- 远程沙箱由 partner 包提供：daytona / modal / runloop / vercel（见 14 节）。
- 协议定义：`BackendProtocol` / `SandboxBackendProtocol`（`vendor/deepagents/libs/deepagents/deepagents/backends/protocol.py:1-6`）。

### 4.2 state 与 store 的区别

- 架构文档原文：「**Graph state and checkpoints** come from LangGraph. They preserve conversation state, message history, interrupts, and resumability.」「**Filesystem and memory persistence** come through Deep Agents backends. The default state backend is thread-scoped; store-backed or filesystem-backed routes can make files durable across threads or map them to disk or sandbox storage.」（`vendor/deepagents/libs/ARCHITECTURE.md:95-98`）
- `checkpointer` 与 `store` 都是直接透传给 `create_agent`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:648-655`）；`store` 在使用 `StoreBackend` 时必需（`:652-654`）。
- 自定义 `state_schema` 必须是 `DeepAgentState` 的 TypedDict 子类以保留 `DeltaChannel`；声明式子 agent 会继承该 schema，`CompiledSubAgent` / 远程 `AsyncSubAgent` 不继承（`vendor/deepagents/libs/deepagents/deepagents/graph.py:606-632`）。
- 中间件私有 state 字段不会泄漏给子 agent：「Private middleware fields are tracked so internal state does not leak into subagents unexpectedly.」（`vendor/deepagents/libs/ARCHITECTURE.md:93`；实现 `vendor/deepagents/libs/deepagents/deepagents/graph.py:1112-1118`、`vendor/deepagents/libs/deepagents/deepagents/middleware/_state.py`）。

### 4.3 checkpointer 的持久化与恢复

- 透传 LangGraph `Checkpointer`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:648-651`）；THREAT_MODEL 记为用户可控组件 C11（`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:138`）。
- HITL 需要 checkpointer：`interrupt_on` 字段说明「Requires a checkpointer.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:192-193`）
- 恢复示例（集成测试）：`agent.invoke(...)` → `agent.get_state(config)` 读 `state.interrupts` → `agent.invoke(Command(resume={"decisions": [...]}), config=config)`（`vendor/deepagents/libs/deepagents/tests/integration_tests/test_hitl.py:59-101`）。
- 子 agent 的 checkpoint 命名空间通过 stream 事件采集（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:705-728`）。

### 4.4 跨会话记忆

- `memory=` 参数：「List of memory file paths (`AGENTS.md` files) to load... Memory is loaded at agent startup and added into the system prompt.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:546-551`）
- `MemoryMiddleware` 实现 AGENTS.md 规范：「Unlike skills (which are on-demand workflows), memory is always loaded and provides persistent context.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/memory.py:1-11`、`:31-36`）；HTML 注释在注入前被剥离（`:44-47`）。
- 记忆写入靠 `edit_file`：`MEMORY_SYSTEM_PROMPT` 指示「To persist new knowledge, call `edit_file` to update memory promptly」（`vendor/deepagents/libs/deepagents/deepagents/middleware/memory.py:96-120`）。
- 持久化路由示例（混合存储）：`CompositeBackend(default=StateBackend(), routes={"/memories/": StoreBackend(namespace=lambda rt: (rt.server_info.user.identity, "filesystem"))})`（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:1991-1995`；同例 `vendor/deepagents/libs/deepagents/deepagents/backends/store.py:136-139`）。
- StoreBackend 命名空间校验：每个分量必须非空且只含 `A-Za-z0-9-_.@+:~`（`vendor/deepagents/libs/deepagents/deepagents/backends/store.py:44-87`）。

### 4.5 文件系统权限（路径级）

- `FilesystemPermission`：`operations`（仅 `read` / `write`）、`paths`、`mode: allow|deny|interrupt`（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:398-450`）；「Rules are evaluated in declaration order; the first match wins. If no rule matches, the call is allowed.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:552-568`）
- 匹配逻辑：`_check_fs_permission`（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:452-460`）；对真实文件系统后端同时匹配请求路径与 symlink 解析后的目标（`:401-404`、`:462-470`）。
- 限制原文：「`FilesystemMiddleware` applies these permissions at the tool level for its built-in filesystem tools, not at the backend level. Direct backend usage does not currently incorporate `permissions`.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:573-576`）
- 限制原文：「FilesystemMiddleware does not yet support permissions with backends that provide command execution (SandboxBackendProtocol). Tool-level permissions for the execute tool are not implemented. Either remove permissions or use a backend without execution support.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:2172-2181`，抛 `NotImplementedError`）
- 「Permissions are not a visibility mechanism: a model may still see a tool whose call can later be denied or interrupted.」（`vendor/deepagents/libs/ARCHITECTURE.md:85`）

---

## 5. 上下文管理

### 5.1 长对话摘要

- `SummarizationMiddleware`：「automatically compacts the conversation when token usage exceeds a configurable threshold. Older messages are summarized via an LLM call and the full history is offloaded to a backend for later retrieval.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/summarization.py:5-9`）
- 默认阈值（`compute_summarization_defaults`）：模型 profile 暴露 `max_input_tokens` 时 `trigger=("fraction", 0.85)`、`keep=("fraction", 0.10)`；否则 `trigger=("tokens", 170000)`、`keep=("messages", 6)`（`vendor/deepagents/libs/deepagents/deepagents/middleware/summarization.py:325-356`）。
- 被驱逐的历史落盘：「Offloaded messages are stored as markdown at `/conversation_history/{session_id}.md`... Each summarization event appends a new section to this file」（`vendor/deepagents/libs/deepagents/deepagents/middleware/summarization.py:44-50`）；摘要中嵌入该路径，agent 可用 `read_file` 重开（`:2183-2188`）。
- 相对 LangChain 版的新增点（原文）：backend offload、pre-summarization tool-arg truncation、`ContextOverflowError` fallback（摘要后重试）、non-mutating message state、auto-selected trigger/keep thresholds（`vendor/deepagents/libs/deepagents/deepagents/middleware/summarization.py:2176-2207`）。
- `trim_tokens_to_summarize`：送进摘要模型的历史 token 预算，「This does not set the summarization trigger or limit the generated summary's length.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/summarization.py:2215-2224`）
- 可选 `compact_conversation` 工具供 agent 或 HITL 主动压缩（`vendor/deepagents/libs/deepagents/deepagents/middleware/summarization.py:10-14`）。
- 默认栈中主 agent 与每个子 agent 都会装摘要中间件（`vendor/deepagents/libs/deepagents/deepagents/graph.py:1049`、`:857`、`:962`）。

### 5.2 工具输出卸载

- 「This middleware also automatically evicts large tool results to the file system when they exceed a token threshold, preventing context window saturation.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:1953-1954`）
- 默认阈值：`tool_token_limit_before_evict = 20000` tokens、`human_message_token_limit_before_evict = 50000` tokens（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:2016-2017`）。
- 卸载后的占位消息模板 `_TOO_LARGE_TOOL_MSG`（含文件路径 + head/tail 预览 + 建议用 `read_file` 分段读）（`vendor/deepagents/libs/deepagents/deepagents/middleware/_message_eviction.py:31-41`、`:44-60`）。
- 二进制/媒体卸载：`_blob_offload.py`「Binary blocks are written to `{artifacts_root}/blobs/<sha256>` and replaced in state with a reference... Model requests are rehydrated from the backend.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/_blob_offload.py:1-9`）；开关 `offload_binary_content`（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:2056-2068`）。
- `grep` 默认最多返回 1000 条匹配以限制上下文（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:2019`、`:2040-2046`）。

### 5.3 token 预算

- 框架提供的是**触发阈值**（摘要 0.85 上下文占比 / 170k tokens，工具输出 20k tokens），不是可配置的全局 token 预算或成本上限：未在源码中确认有 token budget / 预算强制机制。
- checkpoint 体积控制：`DeltaChannel`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:77-80`）。

---

## 6. Human-in-the-loop

### 6.1 批准 / 编辑 / 拒绝如何实现

- `interrupt_on`：「Mapping of tool names to interrupt configs. Pass to pause agent execution at specified tool calls for human approval or modification.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:583-586`）；例：`interrupt_on={"edit_file": True}`（`:603-604`）。
- 装配：合并文件系统权限生成的 interrupt 与用户配置后，若非空则追加 `HumanInTheLoopMiddleware`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:1086-1091`；合并函数 `:192-208`）。
- 决策类型（集成测试断言的 `allowed_decisions`）：`["approve", "edit", "reject", "respond"]`，可按工具收窄为 `["approve", "reject"]`（`vendor/deepagents/libs/deepagents/tests/integration_tests/test_hitl.py:40-44`、`:85-89`）。
- 中断载荷形状：`state.interrupts[0].value` 含 `action_requests` 与 `review_configs`（`vendor/deepagents/libs/deepagents/tests/integration_tests/test_hitl.py:79-89`）。
- 文件系统权限的 `mode="interrupt"`：「the call pauses for human approval via `HumanInTheLoopMiddleware`. A `HumanInTheLoopMiddleware` is auto-installed when any interrupt-mode rule is present」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:558-568`）；实现 `_build_interrupt_on_from_permissions` 为每个文件工具生成 `when` 谓词，区分 `exact`（read_file/write_file/edit_file）与 `bulk`（ls/glob/grep/delete）作用域（`vendor/deepagents/libs/deepagents/deepagents/middleware/_fs_interrupt.py:1-9`、`:25-49`、`:53-79`）。

### 6.2 如何恢复执行

- 用同一 `thread_id` 的 config 再次 `invoke(Command(resume={"decisions": [{"type": "approve"}, ...]}))`（`vendor/deepagents/libs/deepagents/tests/integration_tests/test_hitl.py:91-101`）；需要 checkpointer（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:192-193`）。
- 恢复后工具结果以 `ToolMessage` 回到 state（`vendor/deepagents/libs/deepagents/tests/integration_tests/test_hitl.py:99-101`）。

### 6.3 子 agent 的 HITL 继承规则

- 「Declarative `SubAgent` specs inherit the top-level `interrupt_on` config by default. If a declarative `SubAgent` provides its own `interrupt_on`, that subagent-specific config overrides the inherited top-level config. `CompiledSubAgent` runnables do not inherit top-level `interrupt_on`... Remote `AsyncSubAgent` specs do not inherit top-level `interrupt_on`」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:590-601`）。
- 子 agent 侧装配（`vendor/deepagents/libs/deepagents/deepagents/graph.py:917-921`；`create_sub_agent` 追加 `HumanInTheLoopMiddleware`：`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:664-666`）。
- 继承测试：`vendor/deepagents/libs/deepagents/tests/integration_tests/test_hitl.py:104-120`。

### 6.4 非 SDK 侧的注意项

- `dcode` 的 headless 模式不做人工审批：「Non-interactive mode (`-n` or piped stdin) does not ask for human tool approvals. Non-shell tools, including file mutations and permitted network requests, run unattended by default.」（`vendor/deepagents/libs/code/THREAT_MODEL.md:68`）
- Talon 明确未实现生产级 HITL 策略（`vendor/deepagents/libs/talon/README.md:7`、`:840`）。

---

## 7. 工具与 MCP

### 7.1 自带工具与用户工具

- `tools=` 是**增量**：「These are merged with the built-in tool suite listed above... Passing tools here is additive — it never removes a built-in.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:393-398`）
- 去掉内置工具的三条路（docstring 原文）：注册带 `excluded_tools` 的 `HarnessProfile`；或自己传 `FilesystemMiddleware(tools=[...])`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:398-403`）。
- `FilesystemMiddleware(tools=[...])` 是白名单：「Pass a list containing any of `"ls"`, `"read_file"`, `"write_file"`, `"edit_file"`, `"delete"`, `"glob"`, `"grep"`, `"execute"` to restrict the model to only those tools; all others are hidden. `read_file` must be included in any list.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:2047-2055`）
- `_ToolExclusionMiddleware` 同时在模型请求与工具调用边界过滤：「Excluded names are also rejected at the tool-call boundary... That keeps execution consistent with what was advertised; it is not a security surface. Exclusions resolve per model.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/_tool_exclusion.py:40-49`）
- 工具描述可被 profile 覆盖（`tool_description_overrides`）（`vendor/deepagents/libs/deepagents/deepagents/graph.py:766-772`；`task` 工具描述 `:1037-1042`）。

### 7.2 MCP 接入

- SDK 核心 `libs/deepagents/deepagents/` 中**没有** MCP 客户端/加载实现：全目录仅两处提到 MCP，且只是 skill 工具解析器举例（「such as generated MCP tool names」）（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:176-204`）。SDK 内置 MCP 加载：未在源码中确认。
- README 声明支持：「**Tools** — bring your own functions or any MCP server」（`vendor/deepagents/README.md:42`）。
- `libs/code`（dcode）有完整 MCP 支持：依赖 `mcp>=2.0.0`、`fastmcp>=4.0.0b4`（`vendor/deepagents/libs/code/pyproject.toml:96`、`:109`）；模块 `mcp_auth.py`、`mcp_config.py`、`mcp_disabled.py`、`mcp_middleware.py`、`mcp_proxy.py`、`mcp_tool_cache.py`、`mcp_tool_changes.py`、`mcp_tools.py`、`mcp_providers/`（目录清单见 `vendor/deepagents/libs/code/deepagents_code/`）；CLI `--mcp-config`（`vendor/deepagents/libs/code/deepagents_code/main.py:2915`）；内置 MCP provider 仅 GitHub 与 Slack（`vendor/deepagents/libs/code/deepagents_code/mcp_providers/`）。
- `libs/talon`：MCP 工具加载 + 按需检索 + OAuth（`vendor/deepagents/libs/talon/README.md:576-625`），依赖 `mcp>=2.3.0`、`fastmcp>=4.2.3`（`vendor/deepagents/libs/talon/pyproject.toml:30`、`:46`）。
- `libs/evals` 依赖 `langchain[mcp]>=1.4.1`（`vendor/deepagents/libs/evals/pyproject.toml:21`）。
- 示例：`examples/deploy-mcp-docs-agent`（用 MCP 工具查文档；MCP server 注册后用 `tools.json` 引用）（`vendor/deepagents/examples/deploy-mcp-docs-agent/README.md:3`、`:18-22`）。

### 7.3 工具集合能否按请求 / 按用户动态变化

- 中间件可在每次模型调用前增删工具：「Middleware can run before a model call, around a model call, around tool execution... Adding or removing tools from the current model request」（`vendor/deepagents/libs/ARCHITECTURE.md:53-55`；`vendor/deepagents/libs/deepagents/deepagents/middleware/__init__.py:20-24`）。因此「按请求变化」可通过自定义 `wrap_model_call` 实现，但 SDK 未提供现成的按用户过滤工具的 API：未在源码中确认。
- 现成的动态机制：
  - `ToolSearchMiddleware` 槽位（来自 langchain，SDK 只按名字识别并放置）：`vendor/deepagents/libs/deepagents/deepagents/graph.py:216-218`、`:448`、`:470-474`；`defer_loading` 工具 extras 键：`vendor/deepagents/libs/deepagents/deepagents/middleware/_tool_disclosure.py:39`、`:144-150`。
  - skill 声明的工具在读取/钉住该 skill 后才向模型披露：「The model sees a skill tool only after it uses `read_file` on a skill that lists it, or the skill is pinned, and only while that read or pinned skill stays in context. Until then, calling the tool fails as an unknown tool.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:979-998`）
  - `SkillToolResolver` 每次模型调用都会执行，可依据 `runtime.context` 决定返回哪些工具：「One resolver serves every thread, so scope any cache by what the tools depend on, usually something in `runtime.context`.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:176-204`）
  - 按 backend 能力动态移除 `execute` / `delete`（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:3197-3221`）。
- `libs/code` 侧：MCP 工具变更处理（`vendor/deepagents/libs/code/deepagents_code/mcp_tool_changes.py:113-173`）、provider 侧工具搜索（`vendor/deepagents/libs/code/deepagents_code/provider_tool_search.py:14-15`、`:371`、`:455`、`:515-546`）。

---

## 8. Skills

### 8.1 格式

- 目录结构：每个 skill 是一个含 `SKILL.md` 的目录，可带辅助文件（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:21-29`）。
- `SKILL.md` = YAML frontmatter + markdown 正文；frontmatter 字段：`name`、`description`、`license`，可选 `compatibility`、`metadata`、`allowed_tools`（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:31-53`；`SkillMetadata` 定义 `:288-345`）。
- 规范约束（Agent Skills specification）：name ≤ 64 字符、小写字母数字与连字符、须与父目录同名；description ≤ 1024 字符；compatibility ≤ 500 字符（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:171-174`、`:294-327`、`:403-441`）。
- 文件大小上限 10MB，超限跳过（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:163`、`:482-484`）；frontmatter 用 `yaml.safe_load`（`:496`）。
- 名字不合规只告警不拒绝：「Validate name format per spec (warn but continue loading for backwards compatibility)」（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:511-517`；THREAT_MODEL 同样记录「invalid names only produce a warning, they are **not rejected**」，`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:218`）。
- 多来源按顺序加载，同名后者覆盖前者：「Sources are loaded in order, with later sources overriding earlier ones when skills have the same name (last one wins).」（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:8-11`；实现 `:1256-1271`）；来源可带显示标签（`:54-73`、`:206-214`）。
- 路径一律 POSIX 虚拟路径，只通过 backend API 访问（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:13-14`、`:75-80`）。

### 8.2 加载时机

- `before_agent` 在 agent 启动时加载**元数据**（name/description/path）到 state，每线程一次；`skills_metadata` 为 `None` 可触发重载（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:1228-1271`、`:934-941`）。
- 渐进式披露：system prompt 只列 name/description/path，正文由模型用 `read_file` 按需读取（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:883-925`）。
- 强制注入：`pinned_skills` state 键——「each named skill's `SKILL.md` is appended to the conversation as its own `HumanMessage`」，快照语义，且受文件系统权限约束（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:357-370`、`:844-876`、`:1078-1082`）。
- 在中间件栈中的位置：置于用户/profile 中间件之后、prompt caching 之前，以便看到压缩后的会话与实际调用的模型（`vendor/deepagents/libs/deepagents/deepagents/graph.py:461-468`、`:1066-1071`；`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:1007-1030`）。
- 子 agent 可有自己的 `skills` 来源；fork 模式禁止自定义 skills（`vendor/deepagents/libs/deepagents/deepagents/graph.py:834-839`；`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:195-199`、`:374-376`）。

### 8.3 能否限制可用工具

- `allowed_tools`（frontmatter `allowed-tools`）**只是提示**：解析成列表后渲染进 system prompt 的「-> Allowed tools: ...」行（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:444-460`、`:1158-1159`），且字段 docstring 标注「Warning: this is experimental.」（`:337-345`）。它不做强制。
- 真正控制工具可见性的是 `metadata.include_tools` + 传给 `SkillsMiddleware(tools=...)` 的工具列表或 `SkillToolResolver`：读取/钉住 skill 后才披露，脱离上下文后失效（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:979-998`、`:1072-1077`；工具调用边界的 gate 见 `:382-390` 的 `_skill_tools_disclosed`）。
- skill 工具不放进 `self.tools`：「Kept off `self.tools`, unlike other middleware's tools: `create_agent` registers those with the tool node, which would make skill tools callable without their skill.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:1108-1111`）
- `include_tools` 也可以列一个已传给 agent 的延迟加载工具（`extras={"defer_loading": True}`），读/钉 skill 时自动披露（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:995-998`）。

### 8.4 是否执行脚本

- 没有专门的 skill 脚本执行器；skill 目录里的脚本通过通用 shell 工具执行：system prompt 原文「Skills may contain Python scripts or other executable files. {skill_script_usage}」（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:911`）。
- `{skill_script_usage}` 依 backend 能力二选一：支持执行时「You can read or execute scripts using their resolved paths. Only execute scripts whose paths are accessible to the shell...」；否则「Read scripts with `read_file`; this backend does not support execution.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:1216-1221`）

---

## 9. 模型层

### 9.1 是否模型无关

- 「**Model-agnostic** — works with any LLM that supports tool calling: frontier, open-weight, or local」（`vendor/deepagents/README.md:30`）。
- 「Yes. Any model that supports tool calling works — frontier APIs (OpenAI, Anthropic, Google), open-weight models hosted on providers like Baseten or Fireworks, and self-hosted models via Ollama, vLLM, or llama.cpp. Use any LangChain chat model.」（`vendor/deepagents/README.md:76-78`）
- `model` 参数接受 `provider:model` 字符串或已初始化的 `BaseChatModel` 实例（`vendor/deepagents/libs/deepagents/deepagents/graph.py:331`、`:364-380`）；`resolve_model` 对实例原样返回，否则走 `init_chat_model`（`vendor/deepagents/libs/deepagents/deepagents/_models.py:35-57`）。
- 默认模型已弃用：`model=None` 回落到 `ChatAnthropic(model_name="claude-sonnet-4-6")`，「Passing `model=None`... is deprecated since `0.5.3` and will be removed in `deepagents==1.0.0`」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:147-189`、`:733-749`）。
- `openai:` 前缀默认启用 Responses API（内置 provider profile）：`vendor/deepagents/libs/deepagents/deepagents/profiles/provider/_openai.py:19-24`；docstring 提示数据留存与 `store=False` 的写法（`vendor/deepagents/libs/deepagents/deepagents/graph.py:382-392`）。

### 9.2 能否接 OpenAI 兼容端点

- SDK 不自己构造 HTTP 客户端，模型构造完全交给 `init_chat_model` / 用户传入的实例（`vendor/deepagents/libs/deepagents/deepagents/_models.py:35-57`）。因此「接 OpenAI 兼容端点」取决于 langchain 的模型类（如 `base_url` 参数），SDK 侧未做限制也未做封装：SDK 中 `base_url` 的配置示例**未在源码中确认**（`libs/deepagents` 全目录无 `base_url`）。
- 间接证据：
  - `ProviderProfile` 的 `init_kwargs` 可包含 `base_url`（docstring 举例：「constructor kwargs like `use_responses_api`, `temperature`, `max_tokens`, or `base_url`」）（`vendor/deepagents/libs/deepagents/deepagents/profiles/provider/provider_profiles.py:56-60`）。
  - 代码里有针对 OpenAI 兼容宿主的兼容处理：「Some OpenAI-compatible hosts reject a system message with no content.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:788-790`）。
- 仓库内实际使用 `base_url` / `OPENAI_BASE_URL` 的只有 Talon（`vendor/deepagents/libs/talon/deepagents_talon/runtime.py:2345-2355`；`vendor/deepagents/libs/talon/deepagents_talon/model_selection.py:95-135`）与 Talon 的 embedding 适配器（`vendor/deepagents/libs/talon/deepagents_talon/history/embeddings.py:42`、`:129-157`）。

### 9.3 按角色 / 按子 agent 选模型

- 子 agent 级：`SubAgent.model`（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:156-160`；装配 `vendor/deepagents/libs/deepagents/deepagents/graph.py:825-829`）。
- 主 agent 与子 agent 各自解析 harness profile（`vendor/deepagents/libs/deepagents/deepagents/graph.py:752`、`:828-829`）。
- Rubric 中间件用独立的 grader 子 agent（可指定 `grader_context_schema`、独立模型）（`vendor/deepagents/libs/deepagents/deepagents/middleware/rubric.py:526`、`:565`、`:598`、`:829`）。
- 运行时按请求覆盖子 agent 的 `response_format`（见 15 节）。
- `libs/code` 侧有按会话的模型配置（`vendor/deepagents/libs/code/deepagents_code/model_config.py`；CLI `/model` 命令见 `vendor/deepagents/libs/code/COMMANDS.md`）。

### 9.4 回退与重试

- SDK **没有内置**模型回退/重试中间件：未在源码中确认（`libs/deepagents/deepagents/` 中无 `ModelFallbackMiddleware` / retry 实现，只有引用）。
- 官方做法是调用方自己加 langchain 的中间件，docstring 给了完整示例：`ModelRetryMiddleware(max_retries=3)`、`ToolErrorMiddleware(on_tool_error)`、`ToolRetryMiddleware(max_retries=2, tools=["search"], retry_on=(TimeoutError, ConnectionError), on_failure="error")`，并提示「Put `ToolErrorMiddleware` before `ToolRetryMiddleware`」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:682-725`）。
- 栈尾注释提到调用方的 `ModelFallbackMiddleware`：「In the tail, so a caller's `ModelFallbackMiddleware` catches refusals first.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:1093`）
- 摘要中间件对 provider 的 over-budget 拒绝有兜底：「On a provider over-budget rejection the middleware summarizes and retries instead of bubbling the error up.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/summarization.py:2193-2195`）
- 模型拒绝（refusal）有专门处理：`ModelRefusalMiddleware` 在栈尾（`vendor/deepagents/libs/deepagents/deepagents/graph.py:1094`），子 agent 侧把 `ModelRefusalError` / `StructuredOutputValidationError` 转成提示文本（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:96-119`、`:982-985`）。

---

## 10. 安全

### 10.1 `libs/deepagents/THREAT_MODEL.md` 要点（逐条）

**文档自身声明**（`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:3-5`）：
- 「Generated: 2026-03-28 | Commit: e859077f | Scope: `libs/deepagents/deepagents/` — SDK library only (not CLI)」
- 「This threat model is automatically generated... It is experimental, subject to change, and not an authoritative security reference — findings should be validated before acting on them. The analysis may be incomplete or contain inaccuracies.」

**范围**：
- In scope：`graph.py`、`_models.py`、`backends/`、`middleware/`（`:11-14`）。
- Out of scope：`libs/acp/`, `libs/evals/`, `libs/partners/`, `libs/harbor/`；`examples/`, `tests/`, `scripts/`（「not shipped code」）；用户应用代码/提示词/模型选择/模型行为；「Deployment infrastructure (hosting, auth, network access controls) — user/deployer-controlled」；LangGraph 内部；模型 provider API；远程 LangGraph 服务器（`:18-24`）。

**假设**（`:26-35`）：
1. 「The project is used as a Python library — users control their own application code, model selection, deployment topology, and backend configuration.」
2. 「`StateBackend` (default) stores files in ephemeral LangGraph agent state; it does not persist data across threads unless the user also provides a `checkpointer`.」
3. 「`LocalShellBackend` is **not the default**; it must be explicitly provided by the user.」
4. 「`FilesystemBackend` without `virtual_mode=True` provides no path restriction... The default (`virtual_mode=None`) is deprecated and will change to `True` in v0.5.0.」（注：与当前代码不一致，见 16 节）
5. 「Users who require isolation for untrusted workloads are expected to extend `BaseSandbox` or use container/VM-level sandboxing — **the library does not provide OS-level process isolation**.」
6. 「Memory and skill files are user-controlled artifacts... the library does not provide or vouch for their content.」
7. 「Authentication relies on environment variables (`LANGGRAPH_API_KEY` / `LANGSMITH_API_KEY` / `LANGCHAIN_API_KEY`) read by the LangGraph SDK — the library does not manage authentication credentials.」
8. 「When the `openai:` model prefix is used via `resolve_model`, the OpenAI Responses API is used by default, which retains conversation data on OpenAI servers unless the user explicitly opts out.」

**系统概述**（`:41`）：「It does **not** run a server itself — it compiles a graph that user application code invokes.」

**数据分类**（`:80-88`）：DC1 会话历史（High）、DC2 memory 文件内容（High）、DC3 skill 文件内容（Medium）、DC4 shell 输出（Critical，「truncated at 100KB; not persisted by framework」）、DC5 LLM API 凭证（Critical，「Environment variables only」）、DC6 OpenAI Responses API 留存数据（High）、DC7 异步任务状态（Medium）。加密与留存均「Depends on user's checkpointer backend」/「No retention policy enforced by the framework」（`:92-120`）。

**信任边界**（`:147-154`）：TB1 用户/框架、TB2 框架/LLM provider、TB3 框架/agent 代码、TB4 框架/后端存储、TB5 后端/宿主 OS、TB6 框架/远程 LangGraph API。TB1 明确「The framework does not validate the safety or content of any of these」（用户传入的 model/tools/system_prompt/backend/checkpointer/store/memory/skills/subagents，`:161`）。

**威胁清单**（`:237-247`）：

| ID | 威胁 | 严重度 | 校验状态 | 出处 |
|---|---|---|---|---|
| T1 | 「Context injection via poisoned memory or skill file — content injected verbatim into system prompt with no sanitization」 | High | Verified | `:239`、`:251-255` |
| T2 | 「Prompt injection propagation through subagent `description` — LLM-controlled text becomes subagent's first HumanMessage」 | Medium | Likely | `:240`、`:257-261` |
| T3 | 「Arbitrary shell command execution via LLM-controlled `execute` with `shell=True`; no command validation」 | High | Verified | `:241`、`:263-267` |
| T4 | 「Unsafe deserialization of LangGraph checkpoint state (msgpack) — **fixed upstream**」 | Medium | Disproven | `:242`、`:269-272`、`:347` |
| T5 | 「Denial of service via oversized skill file flooding memory」 | Low | Verified | `:243`、`:274-278` |
| T6 | 「Host filesystem path escape via LocalShellBackend with `virtual_mode=True` — shell bypasses `_resolve_path`」 | Medium | Verified | `:244`、`:280-284` |
| T7 | 「OpenAI Responses API retains conversation data by default when `openai:` model prefix is used」 | Medium | Verified | `:245`、`:286-290` |
| T8 | 「Remote LangGraph server response injected verbatim into main agent context」 | Medium | Likely | `:246`、`:292-296` |
| T9 | 「FilesystemBackend `virtual_mode=None` default does not restrict file paths — `virtual_mode` exists primarily to support `CompositeBackend` path routing, not as a security boundary」 | Info | Verified | `:247`、`:298-302` |

**缓解措施/校验点**（框架实际做的）：
- `StoreBackend._validate_namespace` 拒绝通配符、限制字符集（`:152`、`:172`）。
- `BaseSandbox` 用 base64 编码参数避免 shell 注入（`:152`、`:349`）。
- `subagent_type` 白名单校验（同步与异步）（`:151`、`:166`、`:311`）。
- `_EXCLUDED_STATE_KEYS` 防止特定 state 键传给 inline 子 agent（`:166`、`:312`）。
- skill：`yaml.safe_load`、10MB 上限、description 1024 字符、name 长度 64（`:218`、`:348`）。
- shell：仅校验非空字符串，默认 120s 超时，输出截断 100KB（`:224`、`:178`）。
- `LocalShellBackend` 非默认；不实现 `SandboxBackendProtocol` 的 backend 会被过滤掉 `execute` 工具（`:267`、`:335`）。
- HITL 中间件「available but opt-in, not default」（`:267`、`:335`）。

**明确不防护什么**（Out-of-Scope Threats，`:322-331`）：
- 「Prompt injection leading to harmful actions via user-registered tools」——「The project does not control which tools the user registers or what those tools do.」
- 「LLM model behavior (refusals, jailbreaks, output safety)」——「The project cannot guarantee safety across all models.」
- 「Deployment security (HTTPS, auth, network access controls)」——「The library does not run a server. Users control how they expose the compiled agent graph.」
- 「S3/database/checkpointer backend security」——「Users configure their own checkpointer and store. The library passes them through unchanged.」
- 「Supply chain attacks on LangChain/LangGraph/provider libraries」——「only lower-bound version pins」。
- 「Credential leakage from user-controlled system prompts or AGENTS.md」。
- 「Remote LangGraph server compromise affecting async subagent output」。
- 「OpenAI data retention when user explicitly configures `store=False`」。

**输入源覆盖表中的缺口**（`:308-316`）：「No validation of backend paths, model strings, skill/memory source paths」；「No sanitization of `description`, shell command content, or async task payloads」；「Tool results and async subagent output injected verbatim into conversation history」；「No content sanitization before system prompt injection; **no size limit on memory files**」；「No content filtering on shell output before it enters the agent context」（`:110`）。

**已调查并排除**（`:345-349`）：D1 msgpack 反序列化（上游已修）、D2 YAML 代码执行（`safe_load`）、D3 BaseSandbox shell 注入（base64）。

**修订历史**（`:357-359`）：「removed Status column and Mitigations/Residual Risk fields (open source visibility compliance)」——即文档不含缓解措施/残余风险字段。

### 10.2 `libs/code/THREAT_MODEL.md` 要点

- 文档声明：「It is experimental, subject to change, and not an authoritative security reference」（`vendor/deepagents/libs/code/THREAT_MODEL.md:7`）；范围仅 `libs/code`（`:5`、`:37-44`）。
- 信任假设：「The CLI runs locally on the user's machine; the user is a developer who invoked `deepagents` themselves」（`:50`）；「The user profile directory is only writable by the authenticated local user — no multi-user shared home directories」（`:52`）。
- 本地 server 无认证：「`LANGGRAPH_AUTH_TYPE=noop` disables all LangGraph server authentication. Any process on localhost that discovers the port can submit requests, read thread state, or inject messages.」（`:288`；组件表「No authentication (`LANGGRAPH_AUTH_TYPE=noop`); any localhost process can reach the API」`:232`）
- headless 无审批：「Non-interactive mode (`-n` or piped stdin) does not ask for human tool approvals... Disabling shell execution does not make a run read-only or confine local filesystem access to the project: the local backend uses `virtual_mode=False`, so absolute paths and relative paths escaping the project remain accessible subject to OS permissions.」（`:68`）
- shell allow-list 不是安全边界：「The allow-list is an ergonomic auto-approve heuristic, not a security boundary; textual command classification cannot robustly constrain execution.」（`:581`；详细分析：只校验每段第一个 token，`python3 -c '<code>'` 等可绕过，`:581`）
- 会话数据明文落盘：「SQLite (`~/.deepagents/*.db`) via LangGraph checkpointer | No (local file, unencrypted) | Unbounded (session files persist)」（`:176`）；「**Encryption**: None — plaintext SQLite.」「**Retention**: Unbounded — session files persist until manually deleted.」（`:197-200`）
- 工具结果不做注入扫描：「the *content* of tool results (fetched web pages, web search snippets, MCP tool responses, `execute` stdout) is passed verbatim into the LLM context window. No prompt-injection scanning of results.」（`:264`）
- MCP 项目级服务器需审批（allow / remember / deny）（`:269`）；启动子进程时剥离 cloud auth 环境变量（`:275`）。
- 模型策略只有管理员 `managed_config.toml` 的 `[models].allowed` 白名单（`:338-343`）。
- `/offload` 支持面：「Local in-process `Pregel` agents, including ACP mode, do not support `/offload`. Custom and older servers without C18 fail at the HTTP boundary」（`:258`）；自定义 `graph_ref` 不支持（`:291`）。
- 定价目录每小时从可变分支拉取且不校验和（威胁 T11b，`:565-570`）。
- 认证、授权、多租户、按用户透传身份、数据级权限：`libs/code` 的组件与信任边界中没有任何用户身份/租户/数据权限概念：未在源码中确认。

### 10.3 认证 / 授权 / 多租户 / 身份透传 / 数据级权限

- **SDK（`libs/deepagents`）**：
  - 无认证、无授权、无多租户实现：未在源码中确认。THREAT_MODEL 明确把 auth 划出范围（「Deployment infrastructure (hosting, auth, network access controls) — user/deployer-controlled」，`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:21`；「The library does not run a server」，`:326`）。
  - 唯一的「权限」是路径级文件规则 `FilesystemPermission`（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:398-450`），只有 `read`/`write` 两个操作维度，**无用户/身份维度**。`vendor/deepagents/libs/deepagents/deepagents/middleware/permissions.py:1-5` 只是向后兼容的 re-export。
  - 身份透传的**唯一**落点是 `StoreBackend` 的 namespace 工厂：示例 `namespace=lambda rt: (rt.server_info.user.identity, "filesystem")`（`vendor/deepagents/libs/deepagents/deepagents/backends/store.py:136-139`、`:162-189`；同例 `vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:1993`）。它只决定文件存到哪个 store 命名空间，不涉及数据行/列权限。
  - 行级过滤、列掩码、按用户透传身份给工具或数据库：未在源码中确认（全仓关键词 `row-level`、`column mask`、`on-behalf-of`、`multitenant`、`semantic layer` 等 0 命中）。
- **`libs/code`**：本地单用户 CLI；`user_id` 只用于 LangSmith 追踪元数据（`vendor/deepagents/libs/code/deepagents_code/config.py:2916`、`:2949`、`:2987-2989`；`vendor/deepagents/libs/code/deepagents_code/_langsmith_owner.py:5-8`、`:22`、`:32-44`、`:114`）。认证/授权/多租户/数据级权限：未在源码中确认。
- **`libs/talon`**：明确声明不做多租户（原文见 16 节；`vendor/deepagents/libs/talon/README.md:7`、`:85`、`:840`、`:526`）。
- **部署示例中的 auth**：`examples/deploy-content-writer` 声称可用 `[auth] provider = "supabase"` 让「every user's memory is isolated to their account with zero custom code」（`vendor/deepagents/examples/deploy-content-writer/README.md:5`、`:24`、`:33`、`:46`；测试脚本用 `config={"configurable": {"user_id": user_id}}` 验证跨用户隔离 `vendor/deepagents/examples/deploy-content-writer/test_user_memory.py:17-19`、`:63-86`）。但 `deepagents.toml` 与 `deepagents deploy` CLI 都不在本仓库内（`vendor/deepagents/libs/code/pyproject.toml:159-161` 只有 `deepagents-code` / `dcode` 入口），部署平台如何校验 token、如何按身份隔离路径：未在源码中确认。
- **自托管示例**：`examples/async-subagent-server` 明确「It does not feature authentication, rate limiting, or other features required for production use.」（`vendor/deepagents/examples/async-subagent-server/README.md:81`）

### 10.4 guardrails / 输入输出校验

- 无内置内容审核、敏感信息过滤、输入/输出校验：未在源码中确认（`libs/deepagents` 中 `guardrail` / `moderation` / `content filter` 无实现命中；`THREAT_MODEL.md:110`「No content filtering on shell output before it enters the agent context」）。
- 相关的内置机制只有两个，都不是 guardrail：
  - `UnsupportedContentMiddleware`：「Replace input content blocks the active model can't accept.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/unsupported_content.py:1`、`:29-39`）
  - `ModelRefusalMiddleware`（langchain）处理模型拒绝（`vendor/deepagents/libs/deepagents/deepagents/graph.py:1094`）。
- 自定义 guardrail 走中间件：单测里以 `AuditLogging(), PIIRedaction(), RateLimit()` 作为自定义中间件示例（`vendor/deepagents/libs/deepagents/tests/unit_tests/test_graph.py:1594`、`:1616`）。
- `libs/code` 有 LangSmith trace 的密钥脱敏开关 `DEEPAGENTS_CODE_LANGSMITH_REDACT`（默认开）（`vendor/deepagents/libs/code/deepagents_code/_env_vars.py:418-419`）。
- 可选的自评机制：`RubricMiddleware`（grader 子 agent 按 rubric 打分，不通过则把反馈注入并继续循环）（`vendor/deepagents/libs/deepagents/deepagents/middleware/rubric.py:1-11`、`:56-72`）。

### 10.5 沙箱隔离

- 「the library does not provide OS-level process isolation」（`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:32`）；「Users who require isolation for untrusted workloads are expected to extend `BaseSandbox` or use container/VM-level sandboxing」（`:32`）。
- `BaseSandbox` 供子类实现 `execute()` / `upload_files()`（`vendor/deepagents/libs/deepagents/deepagents/backends/sandbox.py:1-12`）；内置 `LangSmithSandbox`（`vendor/deepagents/libs/deepagents/deepagents/backends/langsmith.py:1`）；第三方沙箱见 partner 包（14 节）。
- `LocalShellBackend` 明确无隔离（`vendor/deepagents/libs/deepagents/deepagents/backends/local_shell.py:1-6`）；`virtual_mode=True` 也只是路径护栏，「it does not provide sandboxing or process isolation」（`vendor/deepagents/libs/deepagents/deepagents/backends/filesystem.py:215-221`）。
- Talon 的沙箱不是多租户边界：「MCP tools, web tools, and channel media handling still run on the host, so the sandbox is not a multi-tenant boundary.」（`vendor/deepagents/libs/talon/README.md:85`）

---

## 11. 可观测性与部署

### 11.1 流式输出

- SDK 本身不提供流式 API，返回的是 LangGraph `CompiledStateGraph`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:350`、`:1131-1153`）；流式由 LangGraph 提供：「exposes streaming APIs for observing a run as it happens」（`vendor/deepagents/libs/ARCHITECTURE.md:24`）；README 原则里写「built on LangGraph (streaming, persistence, checkpointing)」（`vendor/deepagents/README.md:31`）。
- SDK 内部对子 agent 使用 `stream(stream_mode=["values", "checkpoints"])` 以采集 checkpoint 命名空间（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:714-742`）。
- 部署示例中的流式消费方式：`langgraph_sdk.get_client` + `client.runs.stream(..., stream_mode="messages")`（`vendor/deepagents/examples/deploy-gtm-agent/README.md:36-48`、`vendor/deepagents/examples/deploy-mcp-docs-agent/README.md:37-49`、`vendor/deepagents/examples/deploy-coding-agent/README.md:48-60`、`vendor/deepagents/examples/deploy-content-writer/README.md:48-63`；后者测试脚本另用 `stream_mode="values"`，`vendor/deepagents/examples/deploy-content-writer/test_user_memory.py:22-28`）。
- 自托管示例只有轮询式 run 状态端点，无 SSE（`vendor/deepagents/examples/async-subagent-server/server.py:10-15`）。
- SSE / Conversation API 的框架级实现：未在源码中确认（SDK 不含服务器）。

### 11.2 LangSmith 追踪

- 图级元数据：`{"ls_integration": "deepagents", "lc_versions": {"deepagents": ...}, "lc_agent_name": name}`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:1144-1153`；版本串逻辑 `vendor/deepagents/libs/deepagents/deepagents/_version.py:213-216`）。
- 子 agent 打标 `ls_agent_type="subagent"`，并把 `task` 的 tool_call_id 写进 metadata（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:603-610`、`:974-977`）。
- 各中间件默认用 `TracePolicy(process_inputs=omit_payload)` 省略 hook 输入：`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:2005-2006`、`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:1041-1042`、`vendor/deepagents/libs/deepagents/deepagents/middleware/memory.py:206-207`。
- 异步子 agent 的 trace 头透传标为 Beta：「When tracing is on, launches and updates of subagents on this deployment (no `url`) send the parent's LangSmith trace headers... This may change.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/async_subagents.py:88-103`）
- Rubric 中间件读取当前 run tree（`vendor/deepagents/libs/deepagents/deepagents/middleware/rubric.py:53`）。
- `libs/code`：默认写 `deepagents-code` 项目，另有 GA 项目 `shared-deepagents-code`；每条 trace 带 `owner_ls_user_id` 以便共享项目里按人授权读自己的 trace（`vendor/deepagents/libs/code/DEVELOPMENT.md:100-118`）。

### 11.3 部署方式

- 库不运行服务器：「It does **not** run a server itself — it compiles a graph that user application code invokes.」（`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:41`；`:326`）
- 部署目标是 LangSmith Deployments / LangGraph Platform：示例 README 指引「Find your deployment URL in LangSmith under **Deployments**」（`vendor/deepagents/examples/deploy-gtm-agent/README.md:50`、`vendor/deepagents/examples/deploy-mcp-docs-agent/README.md:51`、`vendor/deepagents/examples/deploy-coding-agent/README.md:62`、`vendor/deepagents/examples/deploy-content-writer/README.md:65`）；`deepagents deploy` CLI 本身不在本仓库（`vendor/deepagents/libs/code/pyproject.toml:159-161`）。
- `langgraph.json` 形态（示例）：`{"dependencies": ["."], "graphs": {"research": "./agent.py:agent"}, "env": ".env"}`（`vendor/deepagents/examples/deep_research/langgraph.json:1-7`；另见 `vendor/deepagents/examples/nvidia_deep_agent/langgraph.json`、`vendor/deepagents/libs/evals/deepagents_harbor/langgraph_project/langgraph.json:20-24`）。
- 自托管：`examples/async-subagent-server`（FastAPI 实现 Agent Protocol，把 researcher 暴露为异步子 agent）（`vendor/deepagents/examples/async-subagent-server/README.md:3`、`:58-65`）；容器化 Talon 示例带 Dockerfile（`vendor/deepagents/examples/talon/Dockerfile`）。
- `libs/code`：客户端（TUI / headless）与 agent server 分进程，HTTP+SSE 通信，server 是本地 `langgraph dev` 子进程（`vendor/deepagents/libs/code/ARCHITECTURE.md:11-26`；`vendor/deepagents/libs/code/THREAT_MODEL.md:66`）。
- 性能基准（非功能评测）：`libs/deepagents` 与 `libs/code` 有 walltime/heap benchmark，结果上 CodSpeed 看板，回归阈值在看板而非仓库；仅每日 cron，无 per-PR 基准任务（`vendor/deepagents/libs/DEVELOPMENT.md:198-221`）。

---

## 12. 评测（`libs/evals`）

### 12.1 包与定位

- 包名 `deepagents-evals` 0.0.1，MIT，Alpha，`requires-python = ">=3.14,<3.15"`（`vendor/deepagents/libs/evals/pyproject.toml:2-10`）；描述「Evaluation suite and Harbor integration for Deep Agents」（`:4`）。
- README：「End-to-end behavioral evaluation suite for the Deep Agents SDK. Each eval runs an agent against a real LLM, captures the full trajectory (tool calls, file mutations, final response), and scores it on correctness and efficiency.」（`vendor/deepagents/libs/evals/README.md:3`）
- 依赖本地 `deepagents>=0.7.49`、`deepagents-code>=0.2.21`、`langchain[mcp]`、十余个 `langchain-*` provider、`datasets`、`nltk`、`openevals>=0.2.0`、`tiktoken`（`vendor/deepagents/libs/evals/pyproject.toml:18-57`）。
- 明确未发布依赖：「Dev build pinned for the `langgraph` agent forwarding the task's `skills_dir` (harbor-framework/harbor#4296), not yet in a release; move to the next release.」，harbor 钉在 `harbor[langsmith]==0.26.1.dev202611190735`（`vendor/deepagents/libs/evals/pyproject.toml:29-32`）。
- 发布包只含 `deepagents_harbor*` 与 `deepagents_evals*`，`tests/evals/` 下的评分框架不随包发布（`vendor/deepagents/libs/evals/pyproject.toml:94-96`）。

### 12.2 两套体系

**(a) pytest 行为评测**（`tests/evals/`）
- 定位：「The pytest evals measure specific agent *behaviors* in controlled scenarios... The signal is **diagnostic**」（`vendor/deepagents/libs/evals/UNIFIED_EVALS.md:183`）。
- 规模与类别：「**142 evals** across **8 categories**」，类别 `file_operations,retrieval,tool_use,memory,conversation,summarization,unit_test,langchain/middleware`（`vendor/deepagents/libs/evals/EVAL_CATALOG.md:13`、`:10`；目录由脚本生成、不可手改 `:1`）。
- 断言两层：`.success(...)` 硬失败（`final_text_contains`、`file_equals`、`llm_judge`），`.expect(...)` 只记录不失败（`vendor/deepagents/libs/evals/CONTRIBUTING.md:34-49`）。
- 断言实现（`vendor/deepagents/libs/evals/tests/evals/utils.py`）：`FinalTextContains/Excludes/ContainsAny/MinLength`（`:220`/`:261`/`:302`/`:359`）、`FileEquals/Contains/Excludes/Absent`（`:398`/`:436`/`:479`/`:515`）、`ToolCalled/ToolNotCalled`（`:667`/`:712`）、`AgentSteps`（`:793`）、`ToolCallRequests`（`:826`）、`MaxToolCallRequests`（`:861`）、`TrajectoryScorer`（`:901`、`:1198`）。
- **LLM judge**：`tests/evals/llm_judge.py` 是 `openevals.llm.create_llm_as_judge` 的薄封装，每条 criterion 独立判分、任一不过即失败（`vendor/deepagents/libs/evals/tests/evals/llm_judge.py:1-10`、`:61-73`）；默认 judge 模型 `claude-sonnet-4-6`、最多 8 并发（`:25-26`）；judge 可只看文本回复或看含工具调用的完整轨迹（`:68-82`、`:28-58`）。
- 外部 benchmark 接入：FRAMES、Nexus、BFCL v3（`vendor/deepagents/libs/evals/CONTRIBUTING.md:58`、`:74`）；tau2-bench airline（多轮 + DB 状态比对，`:64`、`:79`）；MemoryAgentBench（`:59`、`:77`）。
- 指标：`correctness`、`step_ratio`、`tool_call_ratio`、`solve_rate`、`median_duration_s`（`vendor/deepagents/libs/evals/CONTRIBUTING.md:128-139`）；每次运行把输入/输出/feedback 写入 LangSmith（`:88`）。
- 硬性前置：不开 LangSmith tracing 直接 `pytest.exit`（`vendor/deepagents/libs/evals/tests/evals/conftest.py:50-68`；同 `vendor/deepagents/libs/evals/AGENTS.md:97-104`）；必须显式传 `--model`（`vendor/deepagents/libs/evals/tests/evals/conftest.py:70-75`）；模型用 `init_chat_model(model_name, ...)` 构造（`:279`）。
- tier 标记：「`eval_tier(name): tag an eval as 'baseline' (regression gate) or 'hillclimb' (progress tracking)`」（`vendor/deepagents/libs/evals/tests/evals/conftest.py:43`）。

**(b) Unified evals（跨模型对比 / 排行榜）**
- 目的：「how does model X stack up as a deep agent?」（`vendor/deepagents/libs/evals/UNIFIED_EVALS.md:3`）。
- 四轴与 benchmark：`autonomous`→`harbor-index`（沙箱终端任务）、`conversation`→`tau3-subset`（τ³-bench，多轮 + 模拟用户）、`context`→`context-retrieval-evals`（Context-Bench）、`research`→`drbench-evals`；默认只跑 `autonomous,conversation,research`（`vendor/deepagents/libs/evals/UNIFIED_EVALS.md:107-114`、`:12`）。
- 打分：`pass@K` / `avg@K`，默认 3 rollouts（`:14-16`）；research 为连续分（`insights_recall`、`distractor_recall`、`factuality`、`report_quality` + 调和平均 composite）（`:120`）。
- judge：`harbor-index` 与 `tau3` 的 verifier 是 OpenAI LLM judges，默认 `gpt-5.6-luna`，建议用独立模型避免自评（`:93`）；Context-Bench 用复刻上游的 `model_judge`（`vendor/deepagents/libs/evals/datasets/context-retrieval-evals/README.md:14-15`；实现 `vendor/deepagents/libs/evals/harbor_adapters/contextbench/templates/judge.py:1-30`）；DRBench 用上游四项指标 + 本地调和平均（`vendor/deepagents/libs/evals/harbor_adapters/drbench/templates/judge.py:19-23`）。
- harness：默认 `bare`（`create_deep_agent`）、可选 `dcode`，conversation 走 `tau3` 运行时（`vendor/deepagents/libs/evals/UNIFIED_EVALS.md:126`、`:153`）。
- 已有成绩看板：`UNIFIED_SCORECARD.md`（lite 排名「sol 0.528 > opus 0.407 > terra 0.398 > luna 0.370 > Sonnet 5 0.278 > GLM-5.2 0.241」，`vendor/deepagents/libs/evals/UNIFIED_SCORECARD.md:17`；lite 冻结任务数 15/11/10，`:19`）。

### 12.3 回归 / CI / 看板

- 四个评测 workflow（`evals.yml`、`evals_trials.yml`、`harbor.yml`、`unified_evals.yml`）**全部只由 `workflow_dispatch` 手动触发**（`vendor/deepagents/.github/workflows/evals.yml:35-36`；`vendor/deepagents/.github/workflows/evals_trials.yml:30-31`；`vendor/deepagents/.github/workflows/harbor.yml:44-45`；`vendor/deepagents/.github/workflows/unified_evals.yml:3-4`）；主 CI 只在 `libs/evals/**` 或评测 workflow 变更时跑 evals 的 lint/test（`vendor/deepagents/.github/workflows/ci.yml:229-242`、`:335-341`）。即评测不是每次 PR 的自动回归门禁。
- `evals.yml` 回答「这些模型谁更强」（多模型 × 1 trial），`evals_trials.yml` 回答「这个模型的数字稳不稳」（单模型 × N trials）（`vendor/deepagents/libs/evals/CONTRIBUTING.md:266-273`）；trials 聚合 mean/median/stdev/min/max（`:314-349`）。
- 部分样本保护：「banners the gap loudly and the job exits non-zero — a green check on a partial sample size is a trap」（`vendor/deepagents/libs/evals/CONTRIBUTING.md:312`）；`--retry-failed`（`vendor/deepagents/libs/evals/AGENTS.md:59-63`）。
- 统计提醒原文：「a 2-task pass-count swing on a 170-test suite is Δcorrectness ≈ 0.012, which is comparable to typical single-trial stdev... Single-run deltas in that range should not be reported as model differences without trial backing.」（`vendor/deepagents/libs/evals/CONTRIBUTING.md:358`）
- `pytest_reporter` 会把 pytest 退出码改写为 0，CLI 改看 `counts.failed.mean`（`vendor/deepagents/libs/evals/AGENTS.md:93`、`:158-160`）。
- 看板形式：LangSmith 实验面板（`vendor/deepagents/libs/evals/README.md:11-14`）、GitHub step summary 的 per-category 表 + `evals-summary` JSON artifact（`vendor/deepagents/libs/evals/CONTRIBUTING.md:173`）、雷达图（≥3 类别才生成，`:175-188`）与跨 run 叠加的 composite radar（`:190-211`）。
- CLI：`deepagents-evals` 子命令 `run / trials / aggregate / radar / catalog / model-groups / list`（`vendor/deepagents/libs/evals/AGENTS.md:15-23`）；模型组预设 `set0`(25)、`set1`(13)、`set2`(7)（`vendor/deepagents/libs/evals/MODEL_GROUPS.md:10-60`）。

### 12.4 能否跑自定义领域（如 NL→SQL）

- 官方明确允许自建数据集：「This keeps the eval honest but also doesn't preclude us from adding our own Harbor-style dataset.」（`vendor/deepagents/libs/evals/UNIFIED_EVALS.md:132`）。数据集就是「目录扫描任务目录」的 Harbor 格式，无需注册（`vendor/deepagents/libs/evals/datasets/context-retrieval-evals/dataset.toml:1-10`；单任务 `vendor/deepagents/libs/evals/datasets/context-retrieval-evals/cb-cloud-1/task.toml:1-12`）；verifier 可自写（模板见 `vendor/deepagents/libs/evals/datasets/context-retrieval-evals/README.md:14-24`）。
- pytest 侧新增 eval/类别的流程已文档化（五步写一个新 eval：`vendor/deepagents/libs/evals/CONTRIBUTING.md:86-121`；新增类别要改 `deepagents_evals/categories.json` 与漂移测试 `:255-260`）。但 `make evals` 的 pytest 路径写死为 `tests/evals`（`vendor/deepagents/libs/evals/Makefile:16-21`），且该目录不随包发布（`vendor/deepagents/libs/evals/pyproject.toml:94-96`）——要用就得复制/改造这套测试代码。
- 限制：整套 pytest 评测强依赖 LangSmith（`vendor/deepagents/libs/evals/tests/evals/conftest.py:60-68`），包要求 Python 3.14（`vendor/deepagents/libs/evals/pyproject.toml:7`）。
- NL→SQL 相关数据集或评分器：未在源码中确认（`libs/evals` 中唯一的 "sql" 出现是 Terminal-Bench 示例任务名「`sqlite-with-gcov`: Build SQLite with code coverage, analyze reports」，`vendor/deepagents/libs/evals/CONTRIBUTING.md:380`）。

---

## 13. `libs/code`（Deep Agents Code / `dcode`）

### 13.1 是什么、面向谁

- 「a pre-built coding agent in your terminal — similar to Claude Code or Cursor — powered by any LLM that supports tool calling. One install command and you're up and running, no code required.」（`vendor/deepagents/libs/code/README.md:32`）
- 根 AGENTS.md：「`deepagents-code` is the terminal coding agent launched by `dcode`.」（`vendor/deepagents/AGENTS.md:135`）
- 相对 SDK 的定位：「It is a reference implementation: one design for packaging the SDK into a useful coding-agent product」（`vendor/deepagents/libs/code/ARCHITECTURE.md:5-7`）
- 版本 0.2.30，MIT，Beta，`requires-python = ">=3.14,<3.15"`，精确钉住 `deepagents==0.7.56`（`vendor/deepagents/libs/code/pyproject.toml:7`、`:10`、`:13`、`:16`、`:28`）。
- 架构：客户端（TUI / headless）与 agent server 分进程，经 HTTP+SSE 通信，server 是本地 `langgraph dev` 子进程（`vendor/deepagents/libs/code/ARCHITECTURE.md:11-26`；`vendor/deepagents/libs/code/THREAT_MODEL.md:66`）。

### 13.2 能力

- README 列出的 SDK 之上的增量：交互式 TUI、会话恢复、web search、远程沙箱、持久记忆、自定义 skills、headless 模式、HITL（`vendor/deepagents/libs/code/README.md:34-43`）。
- 46 个公开 slash 命令 + 2 个隐藏（`/agents /auth /auto /context /context-doctor /cost /effort /goal /mcp /model /offload /rubric /skill-creator /threads /tools /trace /yolo` 等）（`vendor/deepagents/libs/code/COMMANDS.md:11-67`）。
- 关键 CLI flag：`--non-interactive`（`vendor/deepagents/libs/code/deepagents_code/main.py:2745`）、`--max-turns`（`:2777`）、`--auto-approve`（`:2851`）、`--yolo`（`:2860`）、`--sandbox`（`:2870`；内置 `agentcore, daytona, langsmith, modal, openshell, runloop, vercel`，`:2876-2878`）、`--shell-allow-list`（`:2907`）、`--mcp-config`（`:2915`）、`--interpreter`（`:2958`）、`--acp`（`:3030`）。
- 扩展点：skills/subagents、tools 与 MCP servers、sandboxes、hooks 与 commands、Python extensions（`vendor/deepagents/libs/code/ARCHITECTURE.md:56-65`）。
- Hooks：12 个生命周期事件（`SessionStart`、`UserPromptSubmit`、`PreToolUse`、`PostToolUse`、`PostToolUseFailure`、`PreCompact`、`Stop`、`SubagentStart/Stop` 等），可用退出码 2 或 JSON `permissionDecision` 拦截（`vendor/deepagents/libs/code/HOOKS.md:49-62`、`:128-138`）。
- Python extensions 可注册 middleware / tool / 虚拟存储路由 / shutdown 回调（`vendor/deepagents/libs/code/EXTENSIONS.md:35-48`）。
- 成本估算：`/cost` 基于 genai-prices 离线目录 + 可覆盖 `~/.deepagents/prices.json`（`vendor/deepagents/libs/code/PRICING.md:3-27`）。

### 13.3 限制（原文摘录）

- 安全模型：「By default, `dcode` trusts the directory you run it in. Human-in-the-loop approval gates model-requested tool calls, but project artifacts are read before any approval prompt.」（`vendor/deepagents/libs/code/README.md:47`）；「Do not run `dcode` in a directory you do not trust without a sandbox backend.」（`:49`）
- Headless 不做人工审批：「Non-interactive mode (`-n` or piped stdin) does not ask for human tool approvals. Non-shell tools, including file mutations and permitted network requests, run unattended by default.」（`vendor/deepagents/libs/code/THREAT_MODEL.md:68`）
- 本地 server 无认证：「`LANGGRAPH_AUTH_TYPE=noop` disables all LangGraph server authentication.」（`vendor/deepagents/libs/code/THREAT_MODEL.md:288`）
- shell allow-list 不是安全边界（`vendor/deepagents/libs/code/THREAT_MODEL.md:581`）。
- 会话数据明文落盘、无留存策略（`vendor/deepagents/libs/code/THREAT_MODEL.md:176`、`:197-200`）。
- 工具结果无注入扫描（`vendor/deepagents/libs/code/THREAT_MODEL.md:264`）。
- 扩展是实验性：「They are experimental and load only when `DEEPAGENTS_CODE_EXPERIMENTAL=1` is set」（`vendor/deepagents/libs/code/EXTENSIONS.md:3-5`）；「Extension tools override same-named built-ins and are not automatically added to dcode's human-approval map.」（`:140-142`）；「Custom slash commands are not part of this API.」（`:55-56`）
- hooks 限制：「`async: true` is rejected; async command hooks are not supported.」（`vendor/deepagents/libs/code/HOOKS.md:83`）；「Older dcode versions ignore this option and will not deny on errors, so upgrade before relying on it.」（`:82`）；「Hook commands run on your machine with your user privileges.」（`:5`）
- 成本只是展示：「Estimates are display-only. Nothing in dcode caps spend or gates execution on them」（`vendor/deepagents/libs/code/PRICING.md:9-10`）。
- 认证/授权/多租户/按用户透传身份/数据级权限：未在源码中确认（单机单用户终端工具，`vendor/deepagents/libs/code/THREAT_MODEL.md:50`）。

---

## 14. `libs/acp`、`libs/talon`、`libs/partners`

### 14.1 `libs/acp`（deepagents-acp 0.1.1）

- 版本 0.1.1，MIT，Alpha，`>=3.11,<4.0`，依赖 `deepagents>=0.7.56` + `agent-client-protocol>=1.0.0,<2.0.0`（`vendor/deepagents/libs/acp/pyproject.toml:6-29`）。
- 是什么：「an Agent Client Protocol (ACP) connector that allows you to run a Python Deep Agent within a text editor that supports ACP such as Zed」（`vendor/deepagents/libs/acp/README.md:3`）；自带一个用 Claude + 内置文件工具与 shell 的示例编码 agent，也可接任意 Deep Agent（`:7`）。
- 能力：自定义 agent 起 ACP server（`AgentServerACP(agent)` + `run_agent`，`:84-111`）；配持久 checkpointer 后可实现 `session/load` 恢复会话（`:113-125`）；会话内动态切模型（Session Config Options，`:177-206`）；`dcode --acp` 可把完整 dcode agent 暴露为 ACP server（`:137-175`）。

### 14.2 `libs/talon`（deepagents-talon 0.1.3）

- 版本 0.1.3，MIT，Alpha，`>=3.14,<3.15`，依赖 `deepagents>=0.7.56` 与 `deepagents-code>=0.2.30,<1.0.0`（`vendor/deepagents/libs/talon/pyproject.toml:6-28`）；描述即「Local runtime host for long-running Deep Agents channels and schedules (experimental)」（`:8`）。
- 是什么：「the local runtime host for long-running Deep Agents. It owns the process lifecycle for channel adapters, cron schedulers, and the agent runtime in a single event loop.」（`vendor/deepagents/libs/talon/README.md:3`）；含 WhatsApp / Telegram / Discord / Slack 适配器、持久 cron 调度、MCP 工具加载、可选 LangSmith tracing（`:9-15`）。
- 能力细节：checkpoint 后端可选 SQLite（默认）/ PostgreSQL / MongoDB / 自定义 entry point（`:32-62`）；可选远程沙箱执行（`:64-85`）；会话历史归档与检索（`:87-100`）；工具审批策略 `tools.json`（`:261-334`）；MCP 工具按需检索 + OAuth（`:576-625`）；后台 subagent（`:654-683`）；cron 五种调度形式（`:737-750`）。
- 明确的实验性与不防护声明（原文）：
  - 「**Experimental:** Talon is an experimental, alpha-status runtime and is subject to change or removal at any time. It is not intended for production or enterprise use.」（`vendor/deepagents/libs/talon/README.md:5`）
  - 「Talon does not yet implement production-grade security controls such as complete human-in-the-loop (HITL) approval policy, channel administrator controls, or multi-tenant boundaries. ... Channel access should be treated as direct access to the operator's agent, model credentials, MCP tools, and local host resources.」（`:7`）
  - 「Talon is single-operator by design. It does not provide multi-tenant isolation, production-grade HITL policy enforcement, or channel administrator boundaries.」（`:840`）
  - 「MCP tools, web tools, and channel media handling still run on the host, so the sandbox is not a multi-tenant boundary.」（`:85`）
  - 「Conversation persistence is intentionally not durable yet. Runtime conversation state is in-memory unless a future backend explicitly adds thread persistence.」（`:863`）——注意同文件 `:30` 又说 checkpoint 持久化在 `checkpoints.sqlite`「so chat history survives restarts」，两处表述不一致。
  - 「`updatedInput` is currently ignored, so RTK automatic command rewriting is not supported yet.」（`vendor/deepagents/libs/talon/HOOKS.md:39-41`）

### 14.3 `libs/partners`

| 包 | 版本 | 是什么 | 出处 |
|---|---|---|---|
| `langchain-daytona` | 0.0.10 | 「Daytona sandbox integration for Deep Agents」 | `vendor/deepagents/libs/partners/daytona/pyproject.toml:7`、`:22`、`:24-27`；示例 `vendor/deepagents/libs/partners/daytona/README.md:16-33` |
| `langchain-modal` | 0.0.9 | 「Modal sandbox integration for Deep Agents」 | `vendor/deepagents/libs/partners/modal/pyproject.toml:7`、`:22`、`:24-27`；`vendor/deepagents/libs/partners/modal/README.md:16-28` |
| `langchain-runloop` | 0.0.8 | 「Runloop sandbox integration for Deep Agents」（支持 blueprint/snapshot） | `vendor/deepagents/libs/partners/runloop/pyproject.toml:7`、`:22`、`:24-27`；`vendor/deepagents/libs/partners/runloop/README.md:16-43` |
| `langchain-vercel-sandbox` | 0.0.3 | 「Vercel Sandbox integration for Deep Agents」 | `vendor/deepagents/libs/partners/vercel/pyproject.toml:7`、`:22`、`:24-27`；`vendor/deepagents/libs/partners/vercel/README.md:16-33` |
| `langchain-quickjs` | 0.4.3（Alpha） | 不是沙箱后端，而是「JavaScript REPL middleware for deepagents」 | `vendor/deepagents/libs/partners/quickjs/pyproject.toml:7`、`:12`、`:21`、`:25-32`；`vendor/deepagents/libs/partners/quickjs/README.md:3-5` |

- 四个沙箱 partner 的 README 只有安装示例 + 一句「What is this?」，没有功能/限制说明；partner 包的开发/发布约定见 `vendor/deepagents/libs/partners/AGENTS.md:1-25`。
- quickjs 细节：给 agent 一个持久、沙箱化的 JS REPL 工具，模型可在一段 JS 里编排工具调用、并发 `Promise.all`、在 REPL 内 `await task({...})` 派发 subagent（`vendor/deepagents/libs/partners/quickjs/README.md:3-5`、`:162-178`）；REPL「no ambient capabilities. There is no filesystem, no network, no `fetch`, no `require`」（`:93`）；默认每次调用 5s VM 超时、64 MiB 共享内存、256 次 `tools.*` 预算、结果截断 40000 字符（`:113-158`、`:277-292`）；「Set `max_ptc_calls=None` only in trusted environments. Disabling the budget allows unbounded PTC-call loops and increases DoS risk.」（`:141-142`）

---

## 15. 结构化输出 / 强类型

- 顶层 `response_format` 参数：「A structured output response format to use for the agent.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:342`、`:605`），透传给 `create_agent`（`:1136`）。
- 子 agent 的 `response_format`（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:212-254`）接受的格式（原文）：
  - 「`ToolStrategy(schema)`: Use tool calling to extract structured output from the model.」
  - 「`ProviderStrategy(schema)`: Use the model provider's native structured output mode.」
  - 「`AutoStrategy(schema)`: Automatically select the best strategy.」
  - 「A bare Python `type`: A Pydantic `BaseModel` subclass, `dataclass`, or `TypedDict` class. Equivalent to `AutoStrategy(schema)`.」
  - 「`dict[str, Any]`: A JSON schema dictionary」
- 返回方式：「When specified, the subagent will produce a `structured_response` conforming to the given schema. The structured response is JSON-serialized and returned as the `ToolMessage` content to the parent agent, replacing the default last-message extraction.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:212-218`；`CompiledSubAgent` 同理 `:295-298`）
- **按请求动态指定**：`SUBAGENT_RESPONSE_FORMAT_CONFIG_KEY = "__deepagents_subagent_response_format"`（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:51-52`），从 `runtime.config["configurable"]` 读取，为该次 `task` 调用即时重编译子 agent（`:685-696`、`:897-910`）。
- fork 不继承父的 `response_format`，需在 spec 上显式设置（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:232-235`；`vendor/deepagents/libs/deepagents/deepagents/graph.py:510-517`）。
- 校验：使用 langchain 的 `ResponseFormat` / `StructuredOutputValidationError` / `MultipleStructuredOutputsError`（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:21`；`vendor/deepagents/libs/deepagents/deepagents/middleware/rubric.py:37-40`）。校验失败或模型拒绝时，`task` 把错误转成给父 agent 的说明文本（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:113-119`、`:982-985`）。
- Rubric grader 用结构化输出给出 `satisfied` / `needs_revision` / `failed` 判定（`vendor/deepagents/libs/deepagents/deepagents/middleware/rubric.py:56-72`）。
- 强类型 state：中间件可通过 `state_schema` 贡献带类型的 state 字段（`vendor/deepagents/libs/ARCHITECTURE.md:93`）；`DeepAgentState` 是 TypedDict（`vendor/deepagents/libs/deepagents/deepagents/graph.py:77-80`）。

---

## 16. 文档里明确写出的限制、未实现项、实验性功能（原文摘录）

**实验性 / Beta**
- profiles：「`deepagents.profiles` exposes beta APIs that may receive minor changes in future releases.」（`vendor/deepagents/libs/deepagents/deepagents/profiles/harness/harness_profiles.py:3-6`；`vendor/deepagents/libs/deepagents/deepagents/profiles/provider/provider_profiles.py:3-6`）
- fork 模式：「`mode="fork"` is experimental and may change in a future release.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:129-131`；`vendor/deepagents/libs/deepagents/deepagents/graph.py:510`）
- skill `allowed_tools`：「Warning: this is experimental.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:339-340`）
- 异步子 agent trace 透传：「!!! warning "Beta" ... This may change.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/async_subagents.py:88-103`）
- THREAT_MODEL 自身：「It is experimental, subject to change, and not an authoritative security reference」（`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:5`；`vendor/deepagents/libs/code/THREAT_MODEL.md:7`）
- dcode Python extensions：「They are experimental and load only when `DEEPAGENTS_CODE_EXPERIMENTAL=1` is set」（`vendor/deepagents/libs/code/EXTENSIONS.md:3-5`）
- Talon：「Talon is an experimental, alpha-status runtime and is subject to change or removal at any time. It is not intended for production or enterprise use.」（`vendor/deepagents/libs/talon/README.md:5`）
- `examples/better-harness` 自称「a research artifact」（`vendor/deepagents/examples/README.md:95`）

**已弃用 / 将移除**
- 默认模型：「Relying on the default model is deprecated and will be removed in `deepagents==1.0.0` alongside support for `model=None`」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:161-172`、`:366-375`）
- `BASE_AGENT_PROMPT`：「was deprecated in `deepagents==0.7.0` and will be removed in `deepagents==0.9.0`. Deep Agents no longer provides an authored base prompt.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:128-142`）
- TodoListMiddleware 移除（`vendor/deepagents/libs/deepagents/CHANGELOG.md:568`，见 2.2）
- `write_file` 语义变更：「There is no "create-only" compatibility mode. Workflows, prompts, tests, or guardrails that relied on the file-exists error... must omit `write_file`, add explicit permission or interrupt rules, or use `edit_file`」（`vendor/deepagents/libs/deepagents/CHANGELOG.md:573`）

**明确未实现 / 不支持**
- 权限与可执行后端：「FilesystemMiddleware does not yet support permissions with backends that provide command execution (SandboxBackendProtocol). Tool-level permissions for the execute tool are not implemented.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/filesystem.py:2172-2181`）
- 权限只在工具层：「Direct backend usage does not currently incorporate `permissions`.」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:573-576`）
- 工具排除不是安全面：「it is not a security surface」（`vendor/deepagents/libs/deepagents/deepagents/middleware/_tool_exclusion.py:44-46`）
- 子 agent 重试的已知限制：「Known limit: a `.with_retry()` subagent is invoked this way because `RunnableRetry` retries `invoke` but not `stream`.」（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:710-713`）
- skill 名称不合规不拒绝：「warn but continue loading for backwards compatibility」（`vendor/deepagents/libs/deepagents/deepagents/middleware/skills.py:511-517`）
- memory 文件无大小上限：「memory files (AGENTS.md) have **no** size limit」（`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:277`、`:313`）
- 库不提供进程隔离：「the library does not provide OS-level process isolation」（`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:32`）
- 库不管理鉴权凭证：「the library does not manage authentication credentials」（`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:34`）
- `state_schema` 子类约束不做运行时校验：「the subclass constraint on `state_schema` is enforced by typing alone and not validated at runtime」（`vendor/deepagents/libs/deepagents/deepagents/graph.py:727-729`）
- fork 不能自定义 skills / 不能起异步任务（`vendor/deepagents/libs/deepagents/deepagents/middleware/subagents.py:273-275`、`:374-376`；`vendor/deepagents/libs/deepagents/deepagents/graph.py:221-235`）
- Talon：`updatedInput` 被忽略（`vendor/deepagents/libs/talon/HOOKS.md:39-41`）；会话持久化「intentionally not durable yet」（`vendor/deepagents/libs/talon/README.md:863`）
- dcode hooks 不支持异步（`vendor/deepagents/libs/code/HOOKS.md:83`）；`/offload` 对本地 in-process Pregel agent 不支持（`vendor/deepagents/libs/code/THREAT_MODEL.md:258`、`:291`）
- 自托管示例无认证/限流（`vendor/deepagents/examples/async-subagent-server/README.md:81`）
- `libs/evals` 依赖未发布的 harbor dev build（`vendor/deepagents/libs/evals/pyproject.toml:29-32`）；评测 workflow 仅手动触发（见 12.3）

**文档与代码不一致（本次核查发现）**
- `THREAT_MODEL.md` 称 `FilesystemBackend` 的 `virtual_mode` 默认 `None`→`False`、「will change to `True` in v0.5.0」（`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:31`、`:298-302`），但当前代码默认已是 `virtual_mode: bool = True`（`vendor/deepagents/libs/deepagents/deepagents/backends/filesystem.py:227`）。
- `THREAT_MODEL.md` 的中间件栈仍含 `TodoList`（`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:56`、`:160`），但代码默认栈已无 `TodoListMiddleware`（`vendor/deepagents/libs/deepagents/deepagents/graph.py:1025-1094`；`vendor/deepagents/libs/deepagents/CHANGELOG.md:568`）。
- `libs/ARCHITECTURE.md:69` 把「planning」列为 base scaffolding 能力之一，与 2.2/2.4 的实际默认栈不符。
- Talon README 内部关于会话持久化表述不一致（`vendor/deepagents/libs/talon/README.md:30` vs `:863`）。

---

## 17. 源码 / 示例中与数据或 SQL 相关的东西

### 17.1 `examples/text-to-sql-agent` 详解

- 定位（示例清单原文）：「Natural language to SQL with planning and skill-based workflows on the Chinook demo database」（`vendor/deepagents/examples/README.md:78`）。规模：5 个实质文件（`agent.py` 110 行、`AGENTS.md` 59 行、2 个 `SKILL.md`、README 271 行），无 tests、无 eval 脚本。
- 数据库与驱动：Chinook 示例库（SQLite），需手工 `curl` 下载 `chinook.db`（`vendor/deepagents/examples/text-to-sql-agent/README.md:14-16`、`:35-40`）；连接 `SQLDatabase.from_uri(f"sqlite:///{db_path}", sample_rows_in_table_info=3)`（`vendor/deepagents/examples/text-to-sql-agent/agent.py:27-28`）；依赖 `langchain-community>=0.4.2`、`sqlalchemy>=2.0.51`（`vendor/deepagents/examples/text-to-sql-agent/pyproject.toml:11`、`:13`）。
- SQL 工具来源（**不在本仓库内**）：`from langchain_community.agent_toolkits import SQLDatabaseToolkit` / `SQLDatabase`（`vendor/deepagents/examples/text-to-sql-agent/agent.py:9-10`），`toolkit = SQLDatabaseToolkit(db=db, llm=model); sql_tools = toolkit.get_tools()`（`:34-35`），整体传入 `tools=sql_tools`（`:44`）。README 架构图列出 4 个 SQL 工具 `list_tables / get_schema / query_checker / execute_query`（`vendor/deepagents/examples/text-to-sql-agent/README.md:118-122`）；skill 中引用的实际工具名为 `sql_db_list_tables`（`vendor/deepagents/examples/text-to-sql-agent/skills/schema-exploration/SKILL.md:11`、`:38`）、`sql_db_schema`（同 `:16`、`:58`；`vendor/deepagents/examples/text-to-sql-agent/skills/query-writing/SKILL.md:13`、`:30`）、`sql_db_query`（同 `:15`）。这些工具的实现（是否有 SQL 校验、结果如何序列化）：未在源码中确认（`vendor/` 下无 langchain_community / sqlalchemy 源码）。
- schema / 语义层：**没有语义层**。运行时靠工具反射数据库 schema + 每表 3 行样例（`vendor/deepagents/examples/text-to-sql-agent/agent.py:28`；`vendor/deepagents/examples/text-to-sql-agent/skills/schema-exploration/SKILL.md:16-21`）。静态知识只有始终加载的 `AGENTS.md`（`vendor/deepagents/examples/text-to-sql-agent/README.md:139-144`）和按需加载的两个 skill（`query-writing`、`schema-exploration`，`:146-151`）。关系发现是启发式 prompt（「看列名以 `Id` 结尾找外键」，`vendor/deepagents/examples/text-to-sql-agent/skills/schema-exploration/SKILL.md:25`）；示例 SQL 只有 1 条（`vendor/deepagents/examples/text-to-sql-agent/skills/query-writing/SKILL.md:44-53`）。同义词、trusted assets、join 语义层、指标定义、instructions 库：未在源码中确认（全仓 0 命中）。
- SQL 生成与执行：全部由 LLM 决定，代码里没有任何 SQL 解析、校验、重写或白名单；错误恢复是 prompt 级指导（`vendor/deepagents/examples/text-to-sql-agent/skills/query-writing/SKILL.md:55-60`）。「只读」只是 prompt 约束：`AGENTS.md` 原文「**NEVER execute these statements:** INSERT / UPDATE / DELETE / DROP / ALTER / TRUNCATE / CREATE … **You have READ-ONLY access. Only SELECT queries are allowed.**」（`vendor/deepagents/examples/text-to-sql-agent/AGENTS.md:29-38`），而 `agent.py:44` 直接把 toolkit 工具原样交给 agent。规划靠 `write_todos`（`vendor/deepagents/examples/text-to-sql-agent/AGENTS.md:40-47`；`vendor/deepagents/examples/text-to-sql-agent/skills/query-writing/SKILL.md:22-27`），示例里 `subagents=[]`（`vendor/deepagents/examples/text-to-sql-agent/agent.py:45`）。模型硬编码 `ChatAnthropic(model="claude-sonnet-4-5-20250929", temperature=0)`（`:31`、`:39`）。
- 结果集处理：**无**。`agent.py:86-100` 只 `invoke` 一次并打印最后一条消息内容；没有结构化行/列、分页、CSV/DataFrame 导出、图表。行数与超时只靠 prompt：`AGENTS.md:21`「Always limit results to 5 rows unless the user specifies otherwise」；`vendor/deepagents/examples/text-to-sql-agent/skills/query-writing/SKILL.md:38`、`:65`、`:60`。中间结果落盘靠文件系统工具（`vendor/deepagents/examples/text-to-sql-agent/AGENTS.md:47`），后端为 `FilesystemBackend(root_dir=base_dir)`（`vendor/deepagents/examples/text-to-sql-agent/agent.py:46`）。
- 权限 / 行级过滤 / 多租户 / 多轮对话 / 评测：均无。`agent.py` 全文无用户身份、过滤、租户概念；单轮 `agent.invoke({"messages": [...]})`（`vendor/deepagents/examples/text-to-sql-agent/agent.py:86-88`），无 `checkpointer`、无 `thread_id`、无流式；无任何测试或评测文件，只有 LangSmith trace 截图（`vendor/deepagents/examples/text-to-sql-agent/README.md:220`、`:224-243`）。
- 版本落后：示例声明 `deepagents>=0.6.12`（`vendor/deepagents/examples/text-to-sql-agent/pyproject.toml:8`；lock 解析为 0.6.12，`vendor/deepagents/examples/text-to-sql-agent/uv.lock:463-464`），而仓库内 SDK 已是 0.7.56（`vendor/deepagents/libs/deepagents/pyproject.toml:3`）。

### 17.2 全仓 SQL / 数据库相关命中清单

- **`libs/deepagents`（框架核心）：无 SQL 工具、无数据库连接**。内置工具名只有 `execute / grep / read_file / glob / ls / edit_file / write_file / task`（docstring `vendor/deepagents/libs/deepagents/deepagents/graph.py:353-357`）。唯一 SQL 字样是把 `application/x-sql`、`text/x-sql` 列入可作为文本输入的 MIME（`vendor/deepagents/libs/deepagents/deepagents/backends/utils.py:67`、`:145`；同列表含 `text/csv:76`、`text/tsv:84`）。其余为注释/文档：`vendor/deepagents/libs/deepagents/deepagents/backends/store.py:94`（「can't be stored in a Postgres」）、`vendor/deepagents/libs/deepagents/deepagents/backends/protocol.py:5`、`:408`（「database, etc.」）、`vendor/deepagents/libs/deepagents/THREAT_MODEL.md:327`。
- **`libs/code`：无 SQL/数据库工具**。`tools.py` 只有 `web_search` 与 `fetch_url`（`vendor/deepagents/libs/code/deepagents_code/tools.py:500`、`:534`、`:626`）。SQLite 仅用于会话/checkpoint 持久化（`vendor/deepagents/libs/code/deepagents_code/sessions.py:43`、`:106`、`:162`、`:176`、`:566-584`、`:1218`；依赖 `langgraph-checkpoint-sqlite`、`aiosqlite`：`vendor/deepagents/libs/code/pyproject.toml:33`、`:92`）。MCP provider 只有 GitHub 与 Slack（`vendor/deepagents/libs/code/deepagents_code/mcp_providers/`）。
- **`libs/talon`：SQLite/Postgres/MongoDB 只做 agent 自身历史与 checkpoint**（`vendor/deepagents/libs/talon/deepagents_talon/history/backends.py:13-15`、`:33-34`、`:130-176`、`:246-269`、`:420-442`、`:453-508`；`vendor/deepagents/libs/talon/deepagents_talon/history/checkpoints.py:533`、`:565-571`、`:585-590`、`:615-618`；`vendor/deepagents/libs/talon/pyproject.toml:26`、`:42`、`:75-80`）。属状态存储，不是数据查询能力。
- **`libs/evals`：无 SQL / NL→SQL 数据集**。类别见 `vendor/deepagents/libs/evals/EVAL_CATALOG.md:10`；`vendor/deepagents/libs/evals/UNIFIED_EVALS.md:122` 提到的 Postgres 是 DRBench 任务环境里的服务栈。
- **其他零散命中（均与「数据 AI 助手」能力无关）**：
  - `vendor/deepagents/examples/async-subagent-server/server.py:17`、`:30`、`:47-78`、`:86-108`：内存 SQLite 存 threads/runs（Agent Protocol 任务持久化）。
  - `vendor/deepagents/.github/scripts/evals/benchmark_publish.py:18-21`、`:47`、`:275` 与 `benchmark_rows.py:20`、`:74`、`:139`：把 eval 结果写入 BigQuery（CI 基础设施）。
  - `vendor/deepagents/libs/code/deepagents_code/built_in_skills/skill-creator/SKILL.md:165`、`:264` 与 `vendor/deepagents/libs/code/scripts/init_skill.py:88`、`:137`：把 BigQuery 当作「为何需要 skill」的文档示例。
  - `vendor/deepagents/libs/partners/quickjs/pyproject.toml:44`、`:56`：仅测试依赖 `langgraph-checkpoint-postgres`、`testcontainers[postgres]`。
- **全仓 0 命中关键词**：`duckdb`、`snowflake`、`databricks`、`execute_sql`、`semantic layer`、`row-level`、`row level security`、`column-level`、`column mask`、`trino`、`presto`、`jdbc`、`odbc`、`parquet`、`plotly`、`data dictionary`、`data catalog`、`data governance`、`lineage`、`trusted asset`、`business glossary`、`metric definition`、`on-behalf-of`、`multitenant`、`cursor.execute`、`synonym`（仅无关用法）。`result set` 的命中全部是 grep 结果集语境（如 `vendor/deepagents/libs/deepagents/deepagents/backends/protocol.py:1033`），与 SQL 结果集无关。

### 17.3 框架内置数据能力结论

- `libs/deepagents`、`libs/code`、`libs/evals` 均无内置 SQL 工具、数据库连接器或结果集处理（结构化行/列、分页、CSV/DataFrame 导出、图表）：未在源码中确认。数据访问必须由使用方自带工具（示例即用外部 `langchain-community` 的 `SQLDatabaseToolkit`）。
- 与数据最接近的框架能力只有两项：
  - 文件工具可读写 `.sql` / `.csv` / `.tsv` 文本（`vendor/deepagents/libs/deepagents/deepagents/backends/utils.py:67`、`:76`、`:84`、`:145`）；
  - `execute` shell 工具（`vendor/deepagents/libs/deepagents/deepagents/graph.py:356`、`:359-361`）——即「让模型自己写代码/SQL 去跑」，不是框架提供的数据能力。
- 示例级（非框架）数据处理：`examples/nvidia_deep_agent` 提供 GPU pandas/cuDF 分析 skill（`vendor/deepagents/examples/nvidia_deep_agent/README.md:81`、`:151`；`vendor/deepagents/examples/nvidia_deep_agent/skills/cudf-analytics/SKILL.md:8`、`:25-49`；`vendor/deepagents/examples/nvidia_deep_agent/src/prompts.py:104`「NEVER print entire DataFrames or raw CSV data to stdout」），依赖沙箱镜像。

### 17.4 examples 一览

来源：`vendor/deepagents/examples/README.md:57-97` 及各 README 首行。

| 示例 | 一句话 | 出处 |
|---|---|---|
| deep_research | 多步网页研究，Tavily + 并行子 agent + 反思 | `vendor/deepagents/examples/README.md:63` |
| deploy-mcp-docs-agent | 用 MCP 工具查 LangChain 文档；MCP server 现为 workspace 级资源，`deepagents mcp-servers add` 注册后用 `tools.json` 引用 | `vendor/deepagents/examples/README.md:64`；`vendor/deepagents/examples/deploy-mcp-docs-agent/README.md:3`、`:18-22` |
| deploy-coding-agent | LangSmith sandbox 内有完整 shell 的自主编码 agent | `vendor/deepagents/examples/README.md:70`；`vendor/deepagents/examples/deploy-coding-agent/README.md:3`、`:20` |
| nvidia_deep_agent | NVIDIA Nemotron Super + RAPIDS GPU 执行 | `vendor/deepagents/examples/README.md:71`；`vendor/deepagents/examples/nvidia_deep_agent/README.md:3` |
| content-builder-agent | 用 memory(AGENTS.md)/skills/subagents 做内容创作 | `vendor/deepagents/examples/README.md:77`；`vendor/deepagents/examples/content-builder-agent/README.md:5-8` |
| text-to-sql-agent | Chinook 上的 NL→SQL（详见 17.1） | `vendor/deepagents/examples/README.md:78` |
| llm-wiki | script-first，通过 `langsmith hub init/pull/push` 同步的持久 wiki | `vendor/deepagents/examples/README.md:79`；`vendor/deepagents/examples/llm-wiki/README.md:3` |
| deploy-content-writer | 每用户记忆 + Supabase auth 的内容写作 | `vendor/deepagents/examples/README.md:85`；`vendor/deepagents/examples/deploy-content-writer/README.md:3-5` |
| deploy-gtm-agent | 协调同步 + 异步子 agent 的 GTM 策略 agent；子 agent 可用不同模型（主 `openai:gpt-5.4-nano`，子 `openai:gpt-5.4-mini`） | `vendor/deepagents/examples/README.md:86`；`vendor/deepagents/examples/deploy-gtm-agent/README.md:3-5`；`vendor/deepagents/examples/deploy-gtm-agent/subagents/market-researcher/agent.json:2-3` |
| async-subagent-server | 自托管 Agent Protocol（FastAPI）服务器，把 researcher 暴露为异步子 agent | `vendor/deepagents/examples/README.md:87`；`vendor/deepagents/examples/async-subagent-server/README.md:3`、`:58-65` |
| ralph_mode | 每轮全新上下文、用文件系统持久化的自主循环 | `vendor/deepagents/examples/README.md:93` |
| downloading_agents | 「Agents are just folders」，zip 下载即运行 | `vendor/deepagents/examples/README.md:94`；`vendor/deepagents/examples/downloading_agents/README.md:3`、`:7` |
| better-harness | 用 eval 驱动外循环优化另一个 agent 的 harness，自称「a research artifact」 | `vendor/deepagents/examples/README.md:95`；`vendor/deepagents/examples/better-harness/README.md:3-7` |
| rubric_middleware | grader 模型按 rubric 打分，把失败项反馈给 agent 迭代到通过或预算耗尽 | `vendor/deepagents/examples/README.md:96`；`vendor/deepagents/examples/rubric_middleware/README.md:3-6` |
| talon | 容器内跑 Talon host + channel adapters；「**Experimental:** Talon is an experimental runtime and is subject to change or removal at any time.」 | `vendor/deepagents/examples/talon/README.md:3`、`:5` |

---

## 关键源码位置（后续深挖最值得读的文件）

**SDK 核心（`vendor/deepagents/libs/deepagents/`）**
- `deepagents/graph.py` — `create_deep_agent` 全量装配：中间件栈顺序（`:424-474`、`:1024-1111`）、子 agent 处理（`:807-947`）、默认 general-purpose 子 agent（`:949-1022`）、权限/HITL 合并（`:192-208`、`:1086-1091`）、最终 `create_agent(...).with_config(...)`（`:1131-1153`）。
- `deepagents/middleware/subagents.py` — `SubAgent` / `CompiledSubAgent` spec（`:122-362`）、状态隔离与 fork（`:451-487`、`:912-945`）、`task` / `atask`（`:947-1042`）、checkpoint 命名空间（`:705-742`）。
- `deepagents/middleware/async_subagents.py` — 远程/后台子 agent（`:1-9`、`:66-126`、`:944-1301`）。
- `deepagents/middleware/filesystem.py` — 内置文件工具与 `execute`（`:1938-2068`）、`FilesystemPermission`（`:398-470`）、权限与可执行后端的限制（`:2172-2181`）、工具按 backend 能力过滤（`:3197-3221`、`:3502-3519`）。
- `deepagents/middleware/skills.py` — skill 格式/加载/渐进披露（`:1-98`、`:883-925`、`:1228-1271`）、`include_tools` 工具披露（`:979-998`）、脚本执行提示（`:1216-1221`）。
- `deepagents/middleware/summarization.py` — 摘要与历史落盘（`:1-56`、`:2165-2225`）、默认阈值（`:325-356`）。
- `deepagents/middleware/_message_eviction.py`、`_blob_offload.py` — 工具输出/媒体卸载（`:31-60`；`:1-9`）。
- `deepagents/middleware/_fs_interrupt.py` — 权限 → HITL `interrupt_on` 的桥接（`:1-79`）。
- `deepagents/middleware/_tool_disclosure.py`、`_tool_exclusion.py` — 动态工具披露与排除（`:1-60`；`:34-49`）。
- `deepagents/middleware/rubric.py` — grader 子 agent 自评循环（`:1-11`、`:56-72`）。
- `deepagents/middleware/memory.py` — AGENTS.md 记忆（`:1-48`、`:96-120`）。
- `deepagents/_models.py`、`deepagents/profiles/**` — 模型解析与 provider/harness profile（`_models.py:35-57`；`profiles/provider/_openai.py:19-24`；`profiles/harness/harness_profiles.py:483-500`）。
- `deepagents/backends/{state,filesystem,local_shell,store,composite,sandbox,langsmith,context_hub,protocol}.py` — 后端实现；重点 `store.py:111-189`（按用户命名空间）、`filesystem.py:196-264`（安全说明与 `virtual_mode`）、`local_shell.py:1-6`。
- `tests/integration_tests/test_hitl.py` — HITL 载荷形状与恢复协议（`:59-120`）。

**文档**
- `vendor/deepagents/libs/ARCHITECTURE.md`（三层结构、中间件栈、state/persistence）
- `vendor/deepagents/libs/deepagents/THREAT_MODEL.md`（威胁 T1–T9、信任边界、明确不防护项）
- `vendor/deepagents/libs/deepagents/CHANGELOG.md:568`（TodoListMiddleware 移除）

**评测**
- `vendor/deepagents/libs/evals/tests/evals/utils.py`（`TrajectoryScorer` 与全部断言）
- `vendor/deepagents/libs/evals/tests/evals/llm_judge.py`（LLM judge）
- `vendor/deepagents/libs/evals/tests/evals/conftest.py`（强制 LangSmith、`--model`、tier）
- `vendor/deepagents/libs/evals/deepagents_evals/cli.py`（`deepagents-evals` CLI）
- `vendor/deepagents/libs/evals/UNIFIED_EVALS.md`、`UNIFIED_SCORECARD.md`、`EVAL_CATALOG.md`、`CONTRIBUTING.md`
- `vendor/deepagents/libs/evals/harbor_adapters/{contextbench,drbench}/templates/judge.py`（自建 verifier 模板）
- `vendor/deepagents/libs/evals/datasets/{context-retrieval-evals,drbench-evals}/README.md`（Harbor 数据集格式）

**数据 / SQL**
- `vendor/deepagents/examples/text-to-sql-agent/{agent.py,AGENTS.md,README.md,skills/*/SKILL.md}`（唯一的 NL→SQL 示例，全部依赖外部 `langchain-community`）

**其他包**
- `vendor/deepagents/libs/code/THREAT_MODEL.md`（dcode 信任边界与不防护项）、`ARCHITECTURE.md`、`EXTENSIONS.md`、`HOOKS.md`、`COMMANDS.md`、`deepagents_code/main.py`（CLI flags）
- `vendor/deepagents/libs/talon/README.md`（尤其 Security and Data Lifecycle 一节）
- `vendor/deepagents/libs/acp/README.md`、`vendor/deepagents/libs/partners/quickjs/README.md`
