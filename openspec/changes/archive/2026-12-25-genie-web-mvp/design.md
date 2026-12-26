# Design

## Context

后端现状（动机见 proposal.md）：

- `genie serve` 启动一个 FastAPI 应用（`api/app.py`），提供 agent 列表、Chat 轮询、Agent 模式 SSE、Genie One 四个接口；会话与消息只存在进程内存。
- Genie Agents 由 `agents/<id>/agent.yaml` 定义，Genie One 是路由；所有数据访问经过 `SqlGuard`。
- 身份是演示级的：`X-User-Id` 请求头加 `config/users.yaml`。
- CLI 的 `session/stream.py` 已经把 LangGraph 流事件转成一组会话事件（文本、命中的 agent、委派失败、SQL 调用与结果），后端可直接复用。
- `src/genie/code/` 只有占位说明。

约束：Python 3.14 + uv；现有 CLI 与已有 HTTP 接口行为不变；单进程部署；前端工具链为 Node 22 + pnpm。

## Goals / Non-Goals

**Goals:**

- 一个可运行的 Web 工作台，覆盖问数、SQL、仪表盘、目录、Agent 构建、治理六个产品面。
- Genie Code 作为页面级 agent：任何页面都能打开，关联当前页面，并生成或修改该页面。
- 人与 agent 走同一套动作与权限，所有变更可审计、可撤销。
- 元数据持久化，重启不丢。

**Non-Goals:**

- SSR、SEO、离线能力、移动端适配、国际化。
- 真实认证、多租户、协作与评论。
- 接入外部数据源、作业调度、Marketplace。
- 把动作层通过 MCP 暴露给外部 agent。
- 浅色主题（样式用 token 组织，留出后续空间）。

## Decisions

### 整体架构

```text
浏览器（web/，React SPA）
   │  JSON + SSE
   ▼
FastAPI（genie serve）
   ├─ 平台 API：目录、查询、仪表盘、Agent、治理、审计
   ├─ 对话流 API：Genie One / Genie Agent（SSE）
   ├─ Genie Code API（SSE）
   ├─ 动作层：页面动作注册表（人机共用）
   └─ 静态资源：web/dist
        │
        ├─ deepagents：Genie Agents / Genie One / Genie Code
        ├─ SqlGuard + DuckDB：数据
        └─ workspace/：元数据文件；agents/*.yaml；config/users.yaml
```

单一服务，前端是纯 SPA；开发时 Vite 开发服务器把 `/api` 代理到 FastAPI。备选方案是 Next.js 全栈或另起一个 Node BFF：agent 与数据权限都在 Python 一侧，再加一层 Node 服务只会重复鉴权、流式与部署复杂度，SSR 对控制台也没有价值。

### 前端技术栈

| 关注点 | 选型 | 理由与备选 |
|---|---|---|
| 构建与语言 | Vite + React 19 + TypeScript（strict） | 控制台是纯客户端应用 |
| 路由 | TanStack Router | 路由与参数全类型安全，URL 即页面状态；备选 React Router v7 更常见但类型能力弱 |
| 服务端状态 | TanStack Query | 缓存、失效、乐观更新；Genie Code 改动资源后只需按资源键失效 |
| 界面状态 | Zustand | 面板开关、主题、当前身份等少量全局状态 |
| 样式与组件 | Tailwind CSS + shadcn/ui（Radix） | 深色控制台所需的细边框、紧凑密度、键盘可达性 |
| 图表 | Recharts | React 声明式，覆盖柱、线、面积、饼与指标卡；备选 ECharts 能力更强但体积大且命令式 |
| 数据表格 | TanStack Table + react-virtual | 结果集可到上千行，需要虚拟滚动 |
| SQL 编辑 | CodeMirror 6 | 轻量，可接目录做表名补全；备选 Monaco 过重 |
| 表单 | React Hook Form + Zod | Agent 构建器与策略编辑是长表单 |
| Markdown | react-markdown + remark-gfm | 模型回答里的表格与代码块 |
| 图标与字体 | lucide-react；Inter 与 JetBrains Mono 自托管 | 数字用等宽字体对齐 |
| 流式客户端 | 原生 `fetch` + `ReadableStream` 的类型化 SSE 客户端 | 协议由后端定义；备选 Vercel AI SDK 的 `useChat` 需要后端严格实现其数据流格式，把 Python 后端绑到 JS 定义的协议上 |
| 测试 | Vitest + Testing Library；Playwright 跑关键路径 | — |
| 规范与包管理 | Biome；pnpm | — |

### 目录结构

```text
web/src/
├── app/          路由树、providers、壳
├── pages/        六个产品面的页面
├── features/     领域组件与 hooks（chat、sql、dashboard、catalog、agents、governance、code）
├── components/   基础 UI 组件
└── lib/          API 客户端、SSE 客户端、格式化、快捷键

src/genie/
├── api/          app.py 装配；routers/ 下按资源拆分
├── workspace/    元数据存储
├── actions/      动作注册表
└── code/         Genie Code agent
```

### 元数据持久化

`workspace/` 下按资源类型分文件：仪表盘、保存的查询、对话记录、草稿、评测结果、审计日志、修订历史。目录由 `GENIE_WORKSPACE_DIR` 指定，默认 `<项目根>/workspace`。

- 写入是“写临时文件再重命名”，同资源加进程内锁。
- Agent 定义仍写 `agents/<id>/agent.yaml`，用户策略仍写 `config/users.yaml`；写入前先做与加载时相同的校验，校验失败不落盘。
- 首次启动写入示例仪表盘与示例查询。

备选是 SQLite 元数据库：并发与查询更强，但引入 schema 迁移；MVP 是单进程、几十个资源，文件足够，也和现有 YAML 风格一致。

### 身份

沿用演示级方案：请求头 `X-User-Id`，前端顶部切换器，切换后所有查询按新身份重新拉取。后端每个请求解析身份，数据读取一律走该用户的 guard。

### 对话流 API

新增统一的流式对话接口，复用 CLI 的事件适配层，事件类型前后端一致：

- `POST /api/v1/chat/sessions`：指定入口（Genie One 或某个 agent）与模式，返回会话 id。
- `GET /api/v1/chat/sessions`、`GET /api/v1/chat/sessions/{id}`、`DELETE /api/v1/chat/sessions/{id}`。
- `POST /api/v1/chat/sessions/{id}/messages`：SSE 流，事件为文本分片、命中的 agent、委派失败、SQL 调用、SQL 结果、完成、错误。

会话历史由服务端持久化，每轮把完整历史加本轮问题交给 agent，与 CLI 相同，不依赖 checkpointer。事件带序号，服务端定时发心跳。已有四个接口保持不变。

实现时确定的几点：

- **会话归创建者私有。** 会话文档记录 `owner`，列表与详情只对创建者可见，其他身份访问一律 404。身份切换后看到的是新身份自己的会话。
- **一轮 = 一条消息记录。** 每轮保存问题、所用身份、状态（`running` / `completed` / `failed` / `stopped`）、事件日志、最终回答与错误，页面重开时按事件日志回放。事件类型：`text`、`agent`、`delegation_failed`、`sql_call`、`sql_result`、`error`，流末尾是 `done`；`heartbeat` 只在流上出现，不入库。
- **停止是协作式的。** `POST /api/v1/chat/sessions/{id}/messages/{message_id}/stop` 或客户端断开连接都会请求停止；worker 在图的下一个事件处停下，已经在途的模型调用或查询先返回再放弃后续步骤。已产生的事件保留，轮次记为 `stopped`。
- **失败或停止的轮次只把问题和已生成的文本写入历史**，不写入半截的工具调用，避免下一轮出现没有工具结果配对的工具调用。
- **历史只保留最近 20 轮**，控制上下文长度；完整记录仍在会话文档里。
- **推荐问题**来自入口的基准题与示例问题：`GET /api/v1/chat/suggestions?entry=&agent_id=`。
- **行数上限**取 `Settings.max_rows`，结果行数达到上限时事件带 `truncated: true`。

### 动作层

动作是“页面上能做的事”的唯一实现：每个动作有名字、所属页面、说明、入参 schema 和处理函数。处理函数只写一次，界面的 REST 路由和 Genie Code 的工具都是它的薄封装，所以“按钮能做的，agent 才能做”，权限与审计也只有一处。

```text
服务函数（校验身份、权限、入参 → 改资源 → 记审计 → 返回结果与受影响的资源）
   ├── REST 路由（界面按钮、表单）
   └── 动作注册表 → Genie Code 工具（当前页面的动作）
```

`GET /api/v1/actions?page=<页面>` 返回该页面可用动作及其入参 schema，界面用它展示“这个页面上 agent 能做什么”，也便于排查。

### Genie Code

**页面上下文**由前端在每次发消息时附带：页面标识、页面标题、当前选中的对象、当前资源摘要（例如仪表盘 id 与组件列表、编辑器里的 SQL、草稿内容）。路由切换时面板更新上下文，对话不中断。

**未保存内容也是服务端状态**：Agent 构建器与 SQL 编辑器把草稿自动保存为草稿资源，页面从草稿渲染。这样 Genie Code 修改的就是页面正在显示的那份数据，界面收到“资源已变更”事件后重新拉取即可。

**agent**是一个 deep agent，工具集是“当前页面的动作 + 通用只读动作”（搜索目录、列出 agent、调用某个 agent 问数取数）。系统提示包含产品定位、当前页面与选中对象、资源摘要、可用动作清单和规则：先说明要做什么再执行；不绕过 guard；产出必须落到页面资源上。按页面缓存编译后的图。

**流式协议**：文本分片、动作步骤（开始与完成，含入参摘要与结果摘要）、资源已变更（类型与 id）、完成、错误。前端收到“资源已变更”后按 TanStack Query 的资源键失效，页面随之刷新。

**撤销与确认**：被修改的资源保留最近若干个修订，步骤卡片上的“撤销”恢复上一版；删除类动作必须由用户在面板里点确认后才执行。每一步都写审计日志。

备选是让 agent 调用浏览器里的函数（CopilotKit、AG-UI 或 LangGraph 的中断恢复）：能操作纯本地界面状态，但需要双向通道、状态分散在两端、测试困难。服务端动作加资源失效更简单，而且天然带权限与审计。

### 各页面的动作

| 页面 | 动作举例 |
|---|---|
| 问数 | 把当前结果加入仪表盘或新建仪表盘；生成追问 |
| SQL 工作区 | 生成或改写 SQL 并写入编辑器；运行；保存为查询 |
| 仪表盘 | 新建、重命名、添加组件、修改组件、删除组件、调整布局 |
| 数据目录 | 生成推荐问题；用某个 agent 打开问数 |
| Agent 构建器 | 填写或修改定义字段、添加示例与可信资产、校验、保存、运行评测 |
| 治理 | 调整用户所属组、增删表权限与行过滤和列掩码 |

### 仪表盘数据

组件保存类型、标题、SQL、字段映射和布局。取数时以查看者身份执行每个组件的 SQL，guard 的表白名单是“该用户可访问的全部表”（不是某个 agent 的范围）。组件之间并发执行，单个失败不影响其他；仪表盘级筛选以具名参数注入组件 SQL。

### SQL 工作区

执行接口与仪表盘取数共用同一个 guard 入口：单条只读查询、表白名单为用户可访问的表、行数上限与超时。保存的查询与执行历史持久化。编辑器用 CodeMirror 6，补全来自目录接口。

### 数据目录

返回库、表、列、类型、注释；样例行是经 guard 的 `LIMIT` 查询，因此同样受行过滤与列掩码约束。

### Agent 构建器

对 `agents/<id>/agent.yaml` 做增删改查；保存前做与加载相同的校验，失败返回字段级错误。评测复用现有 `evals/runner`，结果落盘并在页面显示历史。

### 治理与审计

策略编辑先在服务端校验结构与表名，再原子写入 `config/users.yaml`。审计日志每行一条：时间、操作者（用户或 Genie Code）、动作、资源、结果。页面可按操作者与资源筛选。治理页面标注“演示级：任何用户都可编辑策略”。

### 视觉与交互

深色控制台：近黑背景、一像素边框、等宽数字、紧凑行高。布局是左侧可折叠导航、顶部栏（面包屑、搜索、身份切换）、主内容区、右侧 Genie Code 面板。键盘优先：`⌘K` 命令面板，`⌘J` 开关 Genie Code，`⌘Enter` 运行 SQL。空状态、加载骨架、错误提示统一组件。

### 测试策略

- 后端：pytest，覆盖存储、平台 API、动作层、Genie Code（脚本化假模型）；现有用例不回归。
- 前端：Vitest + Testing Library，覆盖 SSE 客户端、资源失效、页面组件与表单；接口用 mock。
- 端到端：Playwright 跑三条关键路径——问数后把结果加入仪表盘；在仪表盘页用 Genie Code 生成组件；在 Agent 构建页用 Genie Code 生成 agent。后端注入假模型，不调用真实模型。
- 真实模型验收：每个里程碑结束后人工过一遍主要路径。

### 里程碑

1. 底座：存储、身份、API 骨架、前端壳。
2. 问数。
3. 动作层与 Genie Code 面板，先接入问数页。
4. 目录与 SQL 工作区。
5. 仪表盘。
6. Agent 构建器与评测。
7. 治理与审计。
8. 验收与文档。

每个里程碑结束都应得到一个可运行的产品。动作层在第三个里程碑就引入，后续页面在开发时一并登记动作，避免事后改造。

## Risks / Trade-offs

- [范围大、周期长] → 按里程碑交付，每个里程碑可运行、可验收；先打通一条垂直切片再铺开。
- [前后端并行开发容易错位] → 以 specs 中的接口行为为契约；前端用 mock 按契约开发。
- [Genie Code 误改页面] → 步骤可见、资源保留修订可撤销、删除需确认、审计留痕。
- [文件存储的并发与损坏] → 原子写、进程内锁、单进程部署；备份就是拷贝目录。
- [SSE 在代理与断网下脆弱] → 事件带序号与心跳；断线不自动续写生成，提示重试。
- [模型生成的页面内容质量不稳定] → 所有 SQL 经 guard；组件数据失败隔离；页面展示实际结果而非模型描述。
- [DuckDB 单文件并发] → 只读连接、查询超时、组件取数并发上限。
- [演示级身份与治理] → 界面与文档明确标注，不在 MVP 解决。

## Migration Plan

没有数据迁移。回滚方式是停止服务、删除 `web/` 与新增的后端模块；`workspace/` 与新增的 YAML 可以保留。现有 CLI 与已有接口不变。

## Open Questions

- 是否需要浅色主题：样式已按 token 组织，后续增加成本低。
- 图表类型是否需要热力图、地图等更多形式。
- 审计日志的保留期与导出方式。
- 动作层对外暴露（MCP）的时机。
