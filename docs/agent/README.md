# Genie（基于 Deep Agents）

> 本文件原为 data_agent 仓库根 README，合并 metric_view 后移到这里；根 README 现在是平台总览：[../../README.md](../../README.md)。文中的命令仍在**仓库根目录**执行。

仿 Databricks Genie 系列的问数智能体骨架，用 [Deep Agents](https://github.com/langchain-ai/deepagents)（LangChain / LangGraph）实现。

| 产品 | 对应物 | 本轮范围 |
|---|---|---|
| Genie Agents | 面向业务用户的问数 agent，由 `agents/<id>/agent.yaml` 定义 | 做实：定义、语义层、SQL 工具、两种模式、评测 |
| Genie One | 统一入口，把问题路由到合适的 Genie Agent | 薄层：路由 + 委派 |
| Genie Code | 页面级助手：从任意页面打开，调用与界面相同的动作生成或修改页面内容 | 做实：页面上下文、动作转工具、步骤可见、撤销、删除需确认、审计 |

数据授权今天是独立的确定性层：模型只能通过三个 SQL 工具访问数据，每个查询在执行前都会经过 SQL guard（只读校验、表白名单、按用户注入行过滤与列掩码、行数上限），再交给只读连接；此外还有两条不经 `sql_tools` 但同样过 guard 的入口：`src/genie/api/queries.py`（SQL 工作区、仪表盘、目录样本）与 `src/genie/evals/runner.py`（评测）。**这是过渡期冻结路径，不是目标态**：目标态下身份、授权、数据访问与后端侧审计都归 Rust 后端，平台只转发、不做数据权限判定（见 [ADR-007](../decisions/007-process-and-mode-boundaries.md) 决策 3、决策 4）。在身份透传与 `metric-duckdb` 两个切片落地前，平台侧 DuckDB 冻结为「不新增指标语义、不作为口径权威、仅服务本地演示」；平台侧数据授权（`src/genie/policy/sql_guard.py`）在过渡期仍是唯一执行点，冻结为「只修 bug、不新增语义、不得放宽现有限制」，不降级为演示，其退役条件由安全与治理工程师另定；问数结果只作演示。

## 快速开始

需要 Python 3.14 和 [uv](https://docs.astral.sh/uv/)。所有命令在项目根目录执行。

```bash
uv sync
cp .env.example .env        # 填入 MINIMAX_API_KEY
uv run genie seed           # 生成演示库 data/demo.duckdb
uv run genie                # 进入交互首页，选择 Genie One 或某个 agent 开始对话
uv run genie agents         # 列出已注册的 agent
uv run genie ask sales "上月华东销售额是多少" --user alice
uv run genie evaluate sales # 跑基准题，输出准确率
uv run genie serve          # 启动平台服务（默认 http://127.0.0.1:8000，API 与前端同端口）
uv run pytest               # 跑测试（不调用真实模型）

cd web                      # 前端：Node 22 + pnpm
pnpm install
pnpm build                  # 产物在 web/dist，由 genie serve 托管
pnpm test                   # 单元测试（Vitest）
pnpm test:e2e               # 端到端（Playwright，后端注入规则式假模型，不需要 API Key）
```

`genie seed` 的数据截止日期按 `--as-of` → `GENIE_SEED_AS_OF`（YYYY-MM-DD）→ 运行当天的顺序回退：本地探索可不设置，让演示数据跟随今天；测试、演示与 CI 建议显式设置 `GENIE_SEED_AS_OF`（或传 `--as-of`）固定快照，但注意该变量一旦在 shell/CI 全局导出，会静默改变所有人 `genie seed` 的默认锚点。

模型通过 OpenAI 兼容端点接入 MiniMax M4，配置项：`MINIMAX_API_KEY`、`MINIMAX_BASE_URL`（默认 `https://api.minimax.cn/v1`）、`GENIE_MODEL`（默认 `MiniMax-M4`）。环境变量优先于 `.env`。

## 交互式会话

| 入口 | 行为 |
|---|---|
| `genie` | 首页：列出 Genie One 与当前用户可访问的每个 agent，选择后进入会话，也可以选择退出 |
| `genie one` | 直达 Genie One 会话，不显示首页 |
| `genie agent` | 直达 Genie Agent 会话；只有一个可访问 agent 时直接进入，多个时提示选择，没有时给出说明并以非零状态退出 |

`--user` 是三个入口的公共选项，默认 `alice`，写在子命令前后都可以。整个会话按该用户的策略执行查询。

会话过程中实时输出：

- 模型回答逐字显示；
- 每次 SQL 调用先显示 SQL，执行完成后显示结果表；查询被拒绝或失败时显示错误信息，不显示结果表；
- Genie One 在路由决定委派时立即显示命中的 agent，随后流式输出该 agent 的执行过程与回答。

会话内命令：

| 命令 | 说明 |
|---|---|
| `/help` | 显示可用命令 |
| `/exit` | 退出会话（Ctrl-D 同效） |
| `/clear` | 清除对话上下文 |
| `/mode [chat\|agent]` | 查看或切换模式，仅 Genie Agent 会话；默认 Chat mode，切换在下一轮生效且保留上下文 |
| `/agents` | 列出可访问的 Genie Agent |

回答生成过程中按 Ctrl-C 取消当前轮次并回到输入提示，会话不退出；在输入提示处按 Ctrl-C 清空已输入的内容。

启动阶段失败时显示可操作的说明并以非零状态退出，不进入会话：缺少 API Key、演示数据库不存在、未知用户、用户没有可访问的 agent。

## Web 产品面

`genie serve` 提供六个产品面（http://127.0.0.1:8000）。每个产品面都能人工操作，也都能交给 Genie Code 操作：两者走同一套动作与同一套权限。

| 产品面 | 路径 | 人工能做什么 |
|---|---|---|
| 问数 | `/chat` | 与 Genie One 或某个 agent 多轮对话；会话可新建、重命名、删除；结果可切换表格与图表、加入或新建仪表盘、生成追问 |
| SQL 工作区 | `/sql` | 编写并运行只读 SQL（表名与列名补全）；结果排序与截断提示；执行历史；已保存的查询；草稿自动保存 |
| 仪表盘 | `/dashboards` | 12 列网格上的组件（表格、柱状、折线、面积、饼、指标卡）；拖拽与缩放；筛选；刷新与自动刷新；撤销 |
| 数据目录 | `/catalog` | 按库浏览可访问的表、检索、查看列与样例行、生成推荐问题、跳到 SQL 或问数 |
| Agent 构建器 | `/agents` | 创建与配置 agent 定义（表、知识库、示例 SQL、可信资产、基准题）；草稿；校验；评测；试用 |
| 治理 | `/governance` | 编辑用户与组、表权限、行过滤、列掩码，预览某个用户在某张表上生效的权限；查看审计日志并按操作者、资源、结果筛选 |

顶栏可切换演示身份（alice / bob / carol / dave）；查询与变更都按当前身份执行。

## Genie Code

Genie Code 是页面级助手：从任意产品面打开，它关联当前页面，用与界面按钮相同的动作生成或修改页面内容，页面随之更新，不需要手动刷新。

### 打开方式

- 点顶栏的「Genie Code」按钮，或按 ⌘J（Windows / Linux：Ctrl+J）。
- 面板在右侧打开；收起后不遮挡主内容。

### 页面关联

面板显示当前关联的页面。每个页面把自己的上下文交给 Genie Code：页面标识、页面标题、选中的对象（例如某个仪表盘、某张表、正在编辑的 agent）、页面内容摘要（列表里的资源、编辑器里的 SQL、最近一轮问数的问题与 SQL 等）。切换页面后发送的消息携带新页面的上下文。

Genie Code 只能执行当前页面登记的动作，以及与页面无关的通用只读动作；其他页面的写动作不在范围内，它会说明该操作属于哪个页面。

### 动作清单

面板里的「动作清单」列出当前页面可用的动作及其说明，数据来自 `GET /api/v1/actions?page=<页面>`。

| 页面 | 动作 |
|---|---|
| 问数 | `chat.add_to_dashboard`、`chat.create_dashboard`、`chat.suggest_followups` |
| SQL 工作区 | `sql.run`、`sql.generate`、`sql.save`、`sql.delete`、`sql.clear_history`、`sql.add_to_dashboard`、`sql.create_dashboard` |
| 仪表盘 | `dashboard.create`、`dashboard.rename`、`dashboard.delete`、`dashboard.add_widget`、`dashboard.update_widget`、`dashboard.remove_widget`、`dashboard.set_layout`、`dashboard.set_filters` |
| 数据目录 | `catalog.suggest_questions`、`catalog.open_in_chat` |
| Agent 构建器 | `agent.get_definition`、`agent.update_definition`、`agent.set_knowledge`、`agent.add_example`、`agent.remove_example`、`agent.add_trusted_asset`、`agent.remove_trusted_asset`、`agent.add_benchmark`、`agent.remove_benchmark`、`agent.validate`、`agent.save`、`agent.discard_draft`、`agent.delete`、`agent.run_evaluation` |
| 治理 | `policy.add_user`、`policy.remove_user`、`policy.set_user_groups`、`policy.add_group`、`policy.remove_group`、`policy.grant_table`、`policy.revoke_table`、`policy.add_row_filter`、`policy.remove_row_filter`、`policy.add_column_mask`、`policy.remove_column_mask`、`policy.preview_effect`、`policy.save` |
| 通用只读 | `catalog.search`、`catalog.describe_table`、`agents.list`、`chat.ask` |

### 撤销与确认

- 面板把每个动作显示为步骤：动作名称、入参摘要、结果摘要；步骤指向的对象可以点击，点击后定位到该对象。
- 写动作的步骤提供「撤销」：资源恢复到执行前的版本；没有可恢复版本的步骤不提供撤销。
- 删除类动作（清单里标注“删除类，需用户确认”的）先显示为待确认，用户点「确认」后才执行，点「取消」则不执行。
- 动作失败时在步骤上显示错误信息，对话继续。
- 每一步都写审计日志：操作者标记为 Genie Code，并记录实际身份；被拒绝的动作记为失败。

## 演示用户

身份是演示级的：请求头 `X-User-Id` 给出用户名，`config/users.yaml` 决定该用户能看什么。

| 用户 | 组 | 效果 |
|---|---|---|
| alice | `sales_all` | 全部销售数据 |
| bob | `sales_east` | 只有 east 的行；`sales.customers.phone` 显示为 `***` |
| carol | `sales_east` + `vip` | east 的行 ∪ A 类客户 |
| dave | `no_access` | 无权访问任何表（接口返回 403） |

## HTTP API

| 方法与路径 | 说明 |
|---|---|
| `GET /api/v1/agents` | 当前用户可访问的 agent 列表 |
| `POST /api/v1/agents/{id}/conversations` | Chat mode：发起一次问答，返回 `conversation_id` 与 `message_id` |
| `GET /api/v1/agents/{id}/conversations/{cid}/messages/{mid}` | 轮询消息状态（`RUNNING` / `COMPLETED` / `FAILED`） |
| `POST /api/v1/agents/{id}/agent-mode` | Agent mode：SSE 流，事件为 `text`、`sql_result`、`error`、`done` |
| `POST /api/v1/one/ask` | Genie One：路由到合适的 agent 并返回结果 |

所有接口都需要 `X-User-Id` 请求头。未知用户返回 401，无权访问返回 403。

错误体统一为 `{"error": {"code", "message", "details"}}`：`code` 是稳定的机器可读代码（`UNKNOWN_USER`、`FORBIDDEN`、`NOT_FOUND`、`VALIDATION_ERROR`、`INTERNAL_ERROR` 等），`details` 在参数校验失败时给出字段级错误，其余情况为 `null`。未知用户返回 401，缺少请求头在平台接口上返回 401。

上表这 5 个已有接口（`/api/v1/agents` 及其子路径、`/api/v1/one/` 下的路径）保持原来的错误体：业务错误返回 `{"error": {"code", "message"}}`（不带 `details`），请求校验错误、HTTP 异常与未预期异常交给框架默认处理。平台接口不受影响。

## 平台服务与工作区

`genie serve` 同时提供 HTTP API 和前端（`web/dist` 存在时）。前端是单页应用：非 `/api` 的 GET 路径都回退到 `index.html`，因此直接打开 `/dashboards/abc` 这样的前端路由也能进入应用；`web/dist` 不存在时服务照常启动，访问 `/` 会提示先在 `web/` 下执行 `pnpm build`。

```bash
uv run genie seed                              # 首次：生成演示库
uv run genie serve                             # http://127.0.0.1:8000
curl -H 'X-User-Id: alice' http://127.0.0.1:8000/api/v1/agents
curl -H 'X-User-Id: alice' 'http://127.0.0.1:8000/api/v1/actions?page=dashboards'
```

平台接口按资源拆分，都需要 `X-User-Id`：`/api/v1/chat`（会话、消息流、推荐问题、把结果加入仪表盘、追问）、`/api/v1/code`（Genie Code）、`/api/v1/catalog`、`/api/v1/queries`、`/api/v1/dashboards`、`/api/v1/agent-definitions`（定义、草稿、评测）、`/api/v1/policy`、`/api/v1/audit`、`/api/v1/actions`。

其中两个接口由前端直接调用：

| 方法与路径 | 说明 |
|---|---|
| `GET /api/v1/catalog/completion` | 当前身份可读的全部表及其列名，一次返回整份目录；SQL 编辑器的补全用 |
| `POST /api/v1/dashboards/{dashboard_id}/widgets/{widget_id}/data` | 按查看者身份只执行一个组件的查询，带上已应用的筛选，返回这一个组件的结果；组件上的重试用 |

SQL 工作区的执行历史按身份隔离：`GET /api/v1/queries/history` 只列出当前身份自己的执行记录，`DELETE /api/v1/queries/history`（动作 `sql.clear_history`）也只清空自己的。保存的查询对所有身份可见、可打开，但只有创建者能修改或删除，其他身份尝试时返回 403；示例查询的创建者是 `system`，对所有人只读。

前端开发：`cd web && pnpm dev`（http://127.0.0.1:5173），`/api` 代理到 `genie serve`。前端检查：`pnpm lint`（Biome）、`pnpm test`（Vitest）、`pnpm test:e2e`（Playwright）。

平台侧的元数据（仪表盘、保存的查询、对话记录、草稿、评测结果、修订历史、审计日志）保存在工作区目录里，重启不丢。目录由 `GENIE_WORKSPACE_DIR` 指定，默认是项目根下的 `workspace/`；备份就是拷贝这个目录。

```
workspace/
  dashboards/<id>.json      仪表盘
  queries/<id>.json         保存的查询
  chats/<id>.json           对话记录
  drafts/<id>.json          页面草稿
  code/<id>.json            Genie Code 对话（每个用户一份，含每轮的步骤）
  history/<id>.json         SQL 执行历史（按身份隔离）：SQL、身份、状态、行数、耗时
  evaluations/<id>.json     评测结果
  revisions/<类型>/<id>/    每个资源最近若干个修订，用于撤销
  audit/<YYYY-MM>.jsonl     审计日志，每行一条：时间、操作者、动作、资源、结果
```

写入是“写临时文件再重命名”，同一资源加进程内锁，面向单进程部署。动作层（`GET /api/v1/actions?page=<页面>`）列出某个页面上人和 Genie Code 都能做的操作；每个动作只实现一次，界面的 REST 路由和 Genie Code 的工具都是它的封装，因此权限与审计只有一处。**动作在平台层只实现一次，Rust 后端不实现动作**，只提供被动作调用的查询、目录与口径能力；动作不得直连数据库、不得持有后端执行令牌，只能经后端 HTTP 合同调用，而该合同尚未存在（平台层今天对后端零调用，动作的数据访问今天走平台侧 DuckDB 过渡期路径）。归属与边界见 [ADR-008](../decisions/008-action-ownership-and-registry.md)。

## 目录结构

```
agents/sales/agent.yaml     agent 定义：表、知识库、指令、示例 SQL、可信资产、基准题
config/users.yaml           用户、组与数据策略
workspace/                  平台元数据（运行时生成，见“平台服务与工作区”）
web/                        前端（Vite + React），构建产物在 web/dist
src/genie/
  config/                   配置与模型工厂
  backends/                 SQL 后端抽象、DuckDB 只读实现、演示数据
  policy/                   身份、用户策略、SQL guard
  semantic/                 按问题筛选表与示例，生成语义层上下文
  tools/                    describe_table / run_sql / run_trusted_asset
  runtime/                  agent 装配、提示词、两种模式、调用上下文
  api/                      FastAPI：app.py 装配，routers/ 按资源拆分，common.py 身份与错误体
  workspace/                元数据存储、修订历史、审计日志
  actions/                  动作注册表：页面动作的定义、校验、审计（平台层唯一实现，含失败回滚与撤销）
  one/                      Genie One 路由
  session/                  交互式会话：启动检查、事件、流适配、渲染、循环
  code/                     Genie Code：页面动作转工具、按页面缓存编译、步骤与撤销
  evals/                    基准评测
  cli.py                    交互入口（genie / genie one / genie agent）与开发命令
tests/                      pytest 测试，全部使用脚本化假模型
tests/e2e/                  端到端用的后端启动器与规则式假模型（web/e2e 是 Playwright 用例）
docs/agent/plans/           设计与实现计划
docs/agent/research/        框架与产品调研报告
```

## 已知限制

- **语义层上下文按问题筛选尚未接入**：agent 编译时不带问题，三张表全部进入上下文；`select_context` 的排序逻辑已有测试，但还没用于逐轮裁剪。
- **评测只做结果集精确比较**：没有 `expected_sql` 的题和形状不同的等价答案都会被判失败，也没有 LLM judge。首次实测（2026-12-24，MiniMax M4）8 题通过 7 题；未通过的一题模型返回了三列（分子、分母、百分比），而基准期望单列比例值，语义正确但形状不同。
- **旧的对话接口只存在进程内存里**：`/api/v1/agents/{id}/conversations` 与 `/api/v1/one/ask` 的消息状态和对话记忆用内存存储，重启即丢。问数页使用的 `/api/v1/chat` 会话保存在工作区里，不受此限制。
- **CLI 会话不落盘**：对话历史只在当前进程里，退出即丢；没有命令历史与自动补全；长会话的上下文不断增长，需要用 `/clear` 手动清除。
- **模型回答按纯文本输出**：回答里的 Markdown（标题、表格、代码块）不会渲染，原样逐字显示。
- **身份与授权是演示级的**：真实部署需要换成平台身份（SSO）和数据平台自己的授权体系（目标态由后端按最终用户做行级过滤、列掩码与审计，见 [ADR-007](../decisions/007-process-and-mode-boundaries.md) 决策 3）；guard 之外的授权（如 `describe_table` 的元数据可见性）没有做。治理页的策略编辑同样如此：任何用户都可以编辑策略。
- **Genie Code 只能通过动作操作页面**：它修改的是页面资源，不能操作纯界面状态（例如展开某个面板、滚动到某处），也不能做没有登记为动作的事。
- **部分产品写操作绕过动作注册表**：SQL 草稿（`PUT /api/v1/queries/draft`）、Agent 草稿（`PUT`/`DELETE /api/v1/agent-definitions/{id}/draft`）与仪表盘撤销（`POST /api/v1/dashboards/{id}/undo`）今天直接写工作区存储，不经注册表，因此没有注册表提供的失败回滚与撤销语义，Genie Code 也不能操作它们；按 [ADR-008](../decisions/008-action-ownership-and-registry.md) 决策 2，这三条必须纳入注册表，纳入前不排期。会话与回合运行状态、评测运行状态、种子数据属合理例外，不算动作。
- **平台侧授权与平台侧 DuckDB 是过渡期冻结路径**，不是目标态；`api/` 与 `actions/` 之间存在包级双向依赖（动作层反向依赖 api 传输层），拆解原则与触发条件见 [ADR-008](../decisions/008-action-ownership-and-registry.md) 决策 4。
- **前端只适配桌面宽度**：移动端适配不在本轮范围内。
- `genie seed` 也要求 `.env` 里已填 API Key。

## 文档

- 设计：[`plans/2026-12-24-genie-deepagents-design.md`](plans/2026-12-24-genie-deepagents-design.md)
- 实现计划：[`plans/2026-12-24-genie-deepagents-implementation.md`](plans/2026-12-24-genie-deepagents-implementation.md)
- 架构现状调研（只读产物）：[`architecture/architecture-draft.md`](architecture/architecture-draft.md)
