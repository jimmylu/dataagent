# 配置式 Subagent 技术说明

本文说明项目里的“配置式 subagent”——Genie Agent——怎样从一份 YAML 定义变成可执行的 LangGraph 图，以及一个问题进入系统后怎样落到某个 subagent 上执行。行号对应 `src/genie/` 下的当前代码。

## 1. 全景

一个 Genie Agent 的全部业务内容都在 `agents/<id>/agent.yaml` 里，代码只负责三件事：加载时校验、编译成图、执行时守住数据边界。

```text
agents/sales/agent.yaml
   │  load_agent()                 校验：结构、表存在、SQL 只读且只涉及自己的表、占位符一致
   ▼
AgentDefinition  ── AgentRegistry.load() ──▶  registry（id → 定义）
   │  build_agent(def, mode, services, model)
   │    ├─ select_context()   语义层上下文（表、业务词、示例 SQL……）
   │    ├─ system_prompt()    角色 + 模式规则 + 语义层上下文
   │    ├─ build_tools()      describe_table / run_sql / run_trusted_asset
   │    └─ create_deep_agent(middleware=[RestrictTools, ToolCallLimit, ModelCallLimit])
   ▼
编译后的图（名字 "<id>-<mode>"）
   │
   ├─ 直达   CLI `genie agent`、API `/api/v1/agents/{id}/...` 直接 invoke / stream
   └─ 路由   build_router() 把“可访问的图”包成 subagents 交给 Genie One，
             由模型用 task 工具选择其中一个
```

“配置式”体现在两处边界上：

- **业务内容由 YAML 决定**：表范围、术语、指标口径、示例、可信资产、业务规则。
- **权限与预算由代码决定**：模型只能通过三个受 guard 保护的 SQL 工具访问数据，工具与模型调用次数有上限。

## 2. 定义：`agent.yaml`

以 `agents/sales/agent.yaml` 为例，各字段的去向如下。

| 字段 | 含义 | 加载时校验 | 运行时用途 |
|---|---|---|---|
| `id` / `name` / `description` | 标识、显示名、路由依据 | 必填 | registry 的键；提示词首句；Genie One 选择 subagent 时看到的描述；`/agents`、首页与 API 列表 |
| `tables` | 数据边界 | 表必须存在于 catalog | 语义层的候选表；guard 的表白名单；`describe_table` 的可见范围；判断用户能否访问该 agent |
| `knowledge_store` | `synonyms` / `joins` / `sql_expressions` / `column_values` | 结构 | 提示词里的“业务词 / 表间关系 / 指标定义 / 取值字典” |
| `instructions` | 业务规则 | 无 | 提示词的“业务规则” |
| `example_sql` | 问题与 SQL | SQL 必须是单条只读查询，且只涉及 `tables` | 提示词的“示例 SQL”，按与问题的词面重合度取前 3 条 |
| `trusted_assets` | 参数化可信查询 | 声明的参数与 SQL 占位符必须一致；SQL 同上 | 提示词列出名称与说明；`run_trusted_asset` 工具按名调用 |
| `benchmarks` | 评测题 | `expected_sql` 同上 | 只用于 `genie evaluate` |

## 3. 加载：定义 → `AgentDefinition`

### 3.1 `load_agent`（`agents/definition.py:62`）

1. `yaml.safe_load` 读文件，`AgentDefinition.model_validate` 做结构校验（`definition.py:50`）。
2. 传入 catalog 时继续做三类校验，让坏定义在启动阶段失败，而不是在对话中途失败：
   - `tables` 里的表必须都在 catalog 中（`definition.py:74`）；
   - 每条 `example_sql`、`benchmarks.expected_sql`、`trusted_assets.sql` 都要通过一个“全权限、表白名单为 `tables`”的 `SqlGuard.rewrite`（`definition.py:78-103`），即单条、只读、只涉及自己的表；
   - 可信资产声明的参数名与 SQL 里的 `:name` 占位符必须完全一致（`definition.py:96`）。

### 3.2 `AgentRegistry`（`agents/registry.py:13`）

`AgentRegistry.load(agents_dir, catalog)` 按目录名排序扫描 `agents/*/agent.yaml`，逐个 `load_agent`，以 `agent.id` 为键放进字典。

### 3.3 谁在什么时候加载

| 调用方 | 时机 |
|---|---|
| `cli._registry`（`cli.py:67`） | `genie agents`、`ask`、`evaluate` 每次执行时 |
| `session.loop.accessible_agents`（`loop.py:29`） | CLI 首页、`genie agent` 选择、`/agents` 命令 |
| `one.router.build_router`（`router.py:31`） | 每次构建路由时（CLI 会话里每个会话只构建一次） |
| `api.create_app`（`api/app.py:48`） | `genie serve` 启动时加载一次 |

定义文件很小，重复加载的成本可以忽略；代价是 API 进程不会感知运行期间新增的 agent，需要重启。

## 4. 编译：`build_agent`（`runtime/builder.py:35`）

`build_agent(agent, mode, services, model, checkpointer=None)` 把一个定义编译成 Deep Agents 图：

1. **模式**：`chat` 或 `agent`，其他值直接报错（`builder.py:51`）。两种模式共用定义、工具和 guard，区别在提示词规则与预算。
2. **语义层上下文**：`select_context(agent, services.catalog, question="")`（`builder.py:60`、`semantic/context.py:25`）。传入空问题时不裁剪，agent 的表（上限 8 张）与全部知识库内容都进入上下文。
3. **提示词**：`system_prompt` 拼成“角色与描述 + 模式规则 + 语义层上下文”（`runtime/prompts.py:21`）。Chat 规则要求一条 SQL 得到答案；Agent 模式规则要求拆解问题、多条 SQL 收集证据、输出报告。
4. **工具**：`build_tools` 返回三个工具（`tools/sql_tools.py:96`），见第 5 节。
5. **中间件**（`builder.py:68`）：
   - `RestrictTools`：每次调用模型前按白名单过滤工具，Deep Agents 自带的文件、shell、子 agent 工具都看不到（`builder.py:17`）；
   - `ToolCallLimitMiddleware(exit_behavior="continue")`：工具预算用尽后不再放行工具调用，模型仍可用已有结果作答；
   - `ModelCallLimitMiddleware(exit_behavior="end")`：模型调用次数上限，防止模型反复要工具。

   预算来自配置（`config/settings.py:11`）：Chat 模式 4 次工具 / 8 次模型调用，Agent 模式 20 / 26。
6. **图**：`create_deep_agent(..., context_schema=GenieContext, name=f"{agent.id}-{mode}")`。`checkpointer` 只在 API 层传入（内存保存器），CLI 会话不传，历史由会话自己维护。

## 5. 运行时：工具、guard 与上下文

### 5.1 三个工具（`tools/sql_tools.py`）

| 工具 | 行为 |
|---|---|
| `describe_table`（`:104`） | 返回一张表的列、类型、注释；只认 `agent.tables` 里的表，不执行查询 |
| `run_sql`（`:114`） | 按 `runtime.context.user_id` 现建 guard，重写 SQL 后交给只读后端执行 |
| `run_trusted_asset`（`:123`） | 按名取可信资产，按声明做参数类型检查（`:58`），把占位符替换为 SQL 字面量，再走与 `run_sql` 相同的执行路径 |

工具通过闭包持有 `agent`、`catalog`、`backend`、`policy`，因此同一个编译后的图可以被不同用户复用，而每次查询都按调用者的身份重新建 guard（`sql_tools.py:21`）。

### 5.2 `SqlGuard`（`policy/sql_guard.py:37`）

`rewrite` 是数据授权唯一发生的地方：

1. 解析为单条语句，且必须是查询（`:42`）；
2. 每个基表都替换成子查询：按 catalog 选列，需要掩码的列换成掩码表达式，并注入该用户的行过滤（`:80`）。对 join、CTE、子查询一视同仁；
3. 表不在 `allowed_tables`（agent 的表）或用户无权访问时拒绝（`:70`）；
4. 加上行数上限（`:51`）。

工具从不直接调用后端，模型也就没有绕过 guard 的路径。

### 5.3 `GenieContext`（`runtime/context.py:16`）

每次调用传入一个 `GenieContext(agent_id, user_id, mode)`，工具通过 `ToolRuntime.context` 拿到同一个实例，把每次成功查询的 SQL 与结果追加到 `artifacts`。API 在调用结束后读取 `ctx.artifacts[-1]` 作为响应的 SQL 与结果（`api/app.py:113`、`:161`）；CLI 会话在每轮开始时清空它（`loop.py:99`）。

## 6. 从请求到路由

### 6.1 身份与可访问性

- **身份**：CLI 用 `--user`（默认 `alice`），启动时 `PolicyStore.user` 查不到就报错退出（`session/startup.py:18`）；API 用 `X-User-Id` 请求头，未知用户返回 401（`api/app.py:60`）。
- **可访问性**：一个 agent 对用户可访问，当且仅当它的 `tables` 里至少有一张表在用户的权限内（`policy/store.py:18`）。三处入口用同一判断：CLI 的 `accessible_agents`（`loop.py:29`）、API 的 `get_agent`（`api/app.py:66`，无权返回 403）、路由的 `build_router`（`router.py:34`）。

### 6.2 直达某个 agent

```text
genie agent --user bob
  └─ prepare_services()            启动检查
  └─ accessible_agents()           0 个：报错退出；1 个：直接进入；多个：提示选择   cli.py:91、:171
  └─ Session(entry="agent", agent=…)                                            loop.py:41
  └─ run_turn() → TurnStream → session.compiled() → build_agent()               loop.py:71、:97
```

API 侧对应 `POST /api/v1/agents/{id}/conversations`（Chat，异步轮询，`api/app.py:86`）与 `POST /api/v1/agents/{id}/agent-mode`（Agent 模式，SSE，`api/app.py:171`）。两者都先 `get_agent` 做 404 / 403 判断，再 `build_agent`。

### 6.3 Genie One 路由

`build_router`（`one/router.py:22`）为当前用户构建路由：

1. 遍历 registry，只把可访问的 agent 编译成 Chat 模式的图，包成 `{name: agent.id, description: agent.description, runnable: compiled}`；
2. 一个都没有时抛 `PermissionError`（API 返回 403，CLI 在进入会话前报错退出）；
3. `create_deep_agent(system_prompt=ROUTER_PROMPT, subagents=…, middleware=[RestrictTools(["task"])])`：路由自己没有任何数据工具，只有 `task`。

**选择由模型完成**：路由提示词要求“按 agent 的描述选择”，subagent 的描述就是 `agent.yaml` 的 `description`。模型发出 `task(subagent_type="sales", description="…")` 后，Deep Agents 运行对应的图，把结果作为工具消息交回路由，路由再汇总成回答。

```mermaid
sequenceDiagram
    participant U as 用户
    participant S as Session / API
    participant R as Genie One（路由）
    participant A as 销售分析（编译后的 subagent）
    participant G as SqlGuard + DuckDB
    U->>S: 问题
    S->>R: stream(messages, context=ctx)
    R-->>S: task(subagent_type="sales")
    S-->>U: → 命中 agent：销售分析（sales）
    R->>A: 委派
    A->>G: run_sql(sql)
    G-->>A: 行（已按用户过滤与掩码）
    A-->>S: 文本分片、SQL 调用、结果
    A-->>R: 子 agent 结果
    R-->>S: 汇总回答
    S-->>U: 回答
```

CLI 会话在流上识别这一过程（`session/stream.py`）：

- 工具调用取自 `updates` 模式下完整的 AI 消息（`:71`），路由层的 `task` 调用转成 `AgentSelected`；目标 id 不在可访问列表时转成 `DelegationFailed`（`:85`），因为路由里根本没有这个 subagent，委派不会发生，也不会有查询；
- 子 agent 的事件带 `tools:<id>` 命名空间，照常渲染；只有路由层的消息进入会话历史（`:80`）。

### 6.4 路由的边界

- **按用户隔离**：不可访问的 agent 不会编译进路由，模型无法委派给它；调用不存在的 id 时 `task` 工具直接返回错误。
- **上下文贯通**：父图传入的 `GenieContext` 会传到编译后的 subagent，所以子 agent 的查询产物落在路由的 ctx 上，API 的 `POST /api/v1/one/ask` 由此返回 SQL 与结果（`api/app.py:140`）。
- **预算不共享**：路由与每个 subagent 各有各的工具与模型调用预算。
- **每轮重新委派**：子 agent 没有自己的会话历史，路由每轮把问题交给它；会话记忆只在路由层。

### 6.5 语义层按问题筛选（尚未接入）

`select_context` 支持按问题对表和示例排序裁剪（`semantic/context.py:36`），但 `build_agent` 传入的是空问题（`builder.py:60`），所以目前 agent 内的表（上限 8 张）全部进入上下文。也就是说，现在的路由只有两层：路由模型按描述选 subagent，subagent 内部不再按问题裁剪上下文。

## 7. 新增一个 agent 的步骤

1. 新建 `agents/<id>/agent.yaml`，至少填写 `id`、`name`、`description`、`tables`；按需补充知识库、示例 SQL、可信资产、业务规则、基准题。
2. 表不在演示库时先 `uv run genie seed`（演示库只有 `sales.*`）。
3. `uv run genie agents` 验证能否加载：有问题的定义会在这里报错。
4. `uv run genie evaluate <id>` 跑基准题。
5. 在 `config/users.yaml` 里给用户或组授予相关表的权限。
6. 不需要改代码；`genie serve` 需要重启才能看到新 agent。

## 8. 代码索引

| 文件 | 职责 |
|---|---|
| `agents/definition.py` | `AgentDefinition` 与 `load_agent`：结构校验、表与 SQL 校验 |
| `agents/registry.py` | 扫描 `agents/*/agent.yaml`，按 id 建索引 |
| `semantic/context.py` | `select_context`：把定义与 catalog 拼成语义层上下文 |
| `runtime/prompts.py` | 两种模式的提示词规则 |
| `runtime/builder.py` | `build_agent`：编译定义；`RestrictTools` 工具白名单 |
| `tools/sql_tools.py` | 三个 SQL 工具、按用户建 guard、可信资产参数绑定 |
| `policy/sql_guard.py` | `SqlGuard`：只读校验、表白名单、行过滤与列掩码、行数上限 |
| `policy/store.py` | 用户、组与表 / 行 / 列规则 |
| `runtime/context.py` | `GenieContext`：每次调用的身份与查询产物 |
| `one/router.py` | `build_router`：Genie One 路由与 subagent 装配 |
| `session/loop.py` | CLI 会话：可访问 agent、入口、模式、历史 |
| `session/stream.py` | 把 LangGraph 流事件转成会话事件（命中的 agent、委派失败、SQL 调用与结果） |
| `api/app.py` | HTTP 入口：身份、可访问性判断、Chat 轮询、Agent 模式 SSE、Genie One |
| `evals/runner.py` | 按 `benchmarks` 跑评测并比较结果集 |
