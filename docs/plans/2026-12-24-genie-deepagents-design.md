# 设计：基于 Deep Agents 的 Genie 仿制项目骨架

日期：2026-12-24
状态：已确认
依据：`docs/research/` 下的四份评估报告

## 目标

技术方向从 Embabel（JVM/Spring）转向 Deep Agents（Python），高度仿造 Databricks Genie 的三个产品：Genie Agents、Genie One、Genie Code。本轮交付项目骨架，Genie Agents 做实，Genie One 只做路由薄层，Genie Code 留占位。

## 已确认的决策

| 决策 | 选择 |
|---|---|
| 数据平台 | 抽象 SQL 执行接口 + 本地 DuckDB 演示后端 |
| 骨架范围 | Agents 做实；One 只做路由；Code 留 CLI 占位 |
| 身份授权 | 演示级身份（`X-User-Id`）+ 本地策略文件；凭证层强制只读 |
| 核心架构 | 配置驱动的 deep agent：每个 Genie Agent = YAML 定义 + 一个 `create_deep_agent` 编译的 agent |
| 评测 | 自建轻量运行器，不引入 `deepagents-evals` |
| 语言与工具 | Python 3.14，uv，FastAPI，Typer |

## 1. 删除清单与目录结构

### 删除（Embabel 相关）

- `pom.xml`、`mvnw`、`mvnw.cmd`、`.mvn/`、`src/`、`target/`
- `scripts/`
- `.github/workflows/maven.yml`
- `docs/llm-docs.md`、`docs/a2a.md`、`images/a2a_ui.jpg`
- `.vscode/settings.json`、`.idea/`、`spring-shell.log`
- `vendor/embabel-agent/`（无本地改动）
- `README.md`（重写）

### 保留

`LICENSE`、`CODE_OF_CONDUCT.md`、`.github/dco.yml`、`docs/research/`、`vendor/deepagents/`（参考副本，已被 git 忽略）。

### 迁移

`src/main/resources/secrets.properties` 里的 MiniMax Key 搬到项目根目录的 `.env`（gitignore），然后删除原文件。

### 新目录结构

```
data_agent/
├── pyproject.toml          # uv 管理，Python 3.14
├── .env.example            # MINIMAX_API_KEY / MINIMAX_BASE_URL / GENIE_MODEL
├── README.md
├── src/genie/
│   ├── config/             # 设置、模型工厂（ChatOpenAI + base_url）
│   ├── backends/           # SQL 执行后端抽象 + DuckDB 实现
│   ├── policy/             # 身份、用户策略、SQL guard
│   ├── semantic/           # 元数据、knowledge store、上下文筛选
│   ├── tools/              # SQL 工具、trusted asset 工具
│   ├── agents/             # agent 定义加载与注册表
│   ├── runtime/            # create_deep_agent 装配、Chat / Agent mode
│   ├── api/                # FastAPI：Conversation API、Agent mode SSE
│   ├── evals/              # benchmark 运行器 + judge
│   ├── one/                # Genie One 路由
│   ├── code/               # Genie Code 占位
│   └── cli.py              # 开发用 CLI（genie）
├── agents/sales/agent.yaml # Genie Agent 定义
├── data/                   # 演示数据（DuckDB）
├── config/users.yaml       # 演示用用户策略
├── tests/
└── docs/
    ├── research/           # 保留
    └── plans/              # 本设计文档
```

## 2. Genie Agent 定义与语义层

每个 Genie Agent 是一个目录 `agents/<id>/agent.yaml`，对应 Genie 的 space。

```yaml
id: sales
name: 销售分析
description: 销售域问数 agent（Genie One 路由依据）
tables: [sales.orders, sales.customers, sales.products]

knowledge_store:            # agent 级语义补充，不改数据库元数据
  synonyms:                 # 业务词 → SQL 片段
    大客户: "customers.tier = 'A'"
    华东: "customers.region = 'east'"
  joins:
    - {left: sales.orders.customer_id, right: sales.customers.id}
  sql_expressions:
    净销售额: "SUM(orders.amount - orders.discount)"
  column_values:            # 实体匹配用的值字典
    customers.region: [east, west, north, south]

instructions: |            # 业务规则、术语、日期口径
  - 金额一律指净销售额
  - 时间默认按自然月

example_sql:               # few-shot 参考
  - question: 上月各地区销售额
    sql: SELECT c.region, SUM(o.amount - o.discount) ...

trusted_assets:            # 作者验证过的参数化 SQL，答案直接来自它
  - name: top_customers
    description: 按净销售额排名前 N 的客户
    parameters: [{name: n, type: integer, required: true}]
    sql: SELECT ... ORDER BY net_sales DESC LIMIT :n

benchmarks:                # 只用于评测，不进入上下文
  - question: 上月华东销售额是多少
    expected_sql: SELECT ...
```

语义层三部分：

- **数据库元数据**：从后端读取表、列、类型、注释和主外键（DuckDB 走 `information_schema`）。
- **Knowledge store**：来自 YAML，即同义词、join、SQL 表达式、值字典。
- **上下文筛选**：提问时按问题与表、列、示例 SQL 的相关度选出一个子集，连同 instructions 注入系统提示。第一版用关键词重合度加「表少时全带」，接口留好，以后可换 embedding 或 LLM 筛选。

Python 侧用 Pydantic 模型承载 `AgentDefinition`、`KnowledgeStore`、`TrustedAsset`、`Benchmark`，加载时校验：表在数据库中存在、trusted asset 的参数与 SQL 占位符一致、示例 SQL 能通过只读校验。

Genie 官方的上限（50 张表、100 条 instruction、500 条 benchmark）第一版不做强制，只在超限时告警。

## 3. 身份、策略与 SQL 工具

### 身份

`User(user_id, groups)`。演示阶段从请求头 `X-User-Id` 取，未知用户返回 401。抽象成 `IdentityResolver` 接口，以后换成 JWT 或 OIDC 只动这一处。

### 策略（`config/users.yaml`）

```yaml
users:
  alice: {groups: [sales_all]}
  bob:   {groups: [sales_east]}
groups:
  sales_all:
    tables: [sales.*]
  sales_east:
    tables: [sales.orders, sales.customers, sales.products]
    row_filters:
      - {table: sales.customers, sql: "region = 'east'"}
      - {table: sales.orders,   sql: "customer_id IN (SELECT id FROM sales.customers WHERE region = 'east')"}
    column_masks:
      - {table: sales.customers, column: phone, sql: "'***'"}
```

### SQL guard（确定性代码，在工具层强制，不依赖提示词）

每次执行前：

1. 用 sqlglot 按 DuckDB 方言解析，只允许单条 `SELECT`/`WITH`；出现写操作或 DDL 直接拒绝。
2. 解析出引用的表，必须同时在 agent 定义的 `tables` 和用户策略允许的表里，否则拒绝并把原因返回给模型自纠。
3. 按用户策略改写 AST：给每张基表套上带行过滤的子查询，把被掩码的列替换成掩码表达式。这样无论模型怎么写 join、CTE、子查询，行过滤和列掩码都生效。
4. 强制 `LIMIT`（默认 1000 行）和语句超时。
5. 用只读连接执行（DuckDB `read_only=True`），作为第二道防线。

### 暴露给 agent 的工具

| 工具 | 作用 |
|---|---|
| `describe_table(table)` | 返回列、类型、注释、值字典 |
| `run_sql(sql)` | 经 guard 校验后执行，返回列名、行数据、实际执行的 SQL |
| `run_trusted_asset(name, params)` | 执行作者验证过的参数化 SQL，同样过 guard |

工具通过 LangGraph 的 context 拿到当前用户和 agent 定义，不把身份放进提示词。工具出错时返回结构化的错误说明，让模型在循环里自己修正；多次失败由 API 层转成明确的 HTTP 错误。

`SqlBackend` 抽象只有 `execute(sql) -> ResultSet` 和 `metadata()` 两个方法，DuckDB 是第一个实现。策略改写是后端无关的纯 Python 步骤，换数仓时只需替换执行器；接入 Databricks 后，行过滤和列掩码可以直接交给 Unity Catalog，这层改写可以关掉。

## 4. 运行时与两种模式

### 模型

`config/models.py` 用 `ChatOpenAI(model="MiniMax-M4", base_url=..., api_key=...)` 构造实例，配置来自环境变量 `MINIMAX_API_KEY`、`MINIMAX_BASE_URL`、`GENIE_MODEL`。不用 `openai:` 字符串前缀，避免默认走 OpenAI Responses API 带来的数据留存。

### 装配

`runtime/builder.py` 提供 `build_agent(definition, mode, user)`：

```python
create_deep_agent(
    model=model,
    tools=[describe_table, run_sql, run_trusted_asset],
    system_prompt=prompt,
    context_schema=GenieContext,     # agent_id、user_id、mode
    checkpointer=checkpointer,
    name=f"{agent_id}-{mode}",
)
```

- **不启用 shell**：`execute` 只在后端实现沙箱协议时出现，默认没有。
- **排除文件工具**：内置的 `ls`/`read_file`/`write_file` 等先排除，减少模型误用面；结果集由 `run_sql` 截断后返回。
- **会话**：第一版用内存 checkpointer，`thread_id` 就是 `conversation_id`。接口留好，以后换 SQLite 或 Postgres。

### Chat mode

对标 Genie 的单条 SQL 问答。系统提示包含角色、instructions、筛选出的上下文（表列、join、同义词、SQL 表达式、示例 SQL、trusted assets 列表）。规则：先想清楚再写一条 SQL；答案给出 SQL 和结果表；不做结果解读和建议；问题有歧义时先反问。工具调用轮数设上限（默认 4 轮）。

### Agent mode

同一套工具，换成研究提示：拆解问题、提出假设、跑多条 SQL、根据结果迭代，最后输出带引用的报告（引用到具体 SQL 和表）。轮数上限放宽到 20，支持流式事件。

两种模式共用同一份定义、同一套工具和同一个 guard，差别只在提示词、轮数上限和是否流式。

### 子 agent

Genie 的 subagents 第一版只在 Genie One 路由里用；单个 Genie Agent 的 Agent mode 暂不挂子 agent，留作后续扩展。

## 5. API、Genie One、Genie Code

### HTTP API（FastAPI，`api/`）

请求头 `X-User-Id` 作为身份，未知用户 401，对 agent 下所有表都无权限的用户 403。错误统一为 `{"error": {"code", "message"}}`。

| 端点 | 说明 |
|---|---|
| `GET /api/v1/agents` | 列出当前用户可用的 agent（id、名称、描述） |
| `POST /api/v1/agents/{id}/conversations` | 提交问题（Chat mode），后台执行，返回 `conversation_id`、`message_id`、`status` |
| `GET /api/v1/agents/{id}/conversations/{cid}/messages/{mid}` | 轮询结果：`status`、生成的 SQL、列与行、文本、错误 |
| `POST /api/v1/agents/{id}/agent-mode` | Agent mode，SSE 流式事件：`thinking`、`tool_call`、`sql_result`、`text`、`done` |
| `POST /api/v1/one/ask` | Genie One 入口 |

Chat mode 的异步加轮询、Agent mode 的 SSE，对齐 Genie 两种 API 的形态。

### Genie One（`one/router.py`）

一个路由 agent，把已注册的 Genie Agent 各编译成一个 subagent 挂上去。路由提示要求它按描述挑选最合适的 agent，通过 `task` 委派，再汇总答案并标明用了哪个 agent、引用了哪些 SQL。只挂用户有权限的 agent。文档生成、定时任务、Slack 和移动端入口不在这一轮。

### Genie Code（`code/`）

这一轮只放一个占位模块和 README，说明它对应 `deepagents-code`（`dcode`）那条产品线，以及将来要接的东西（仓库上下文、元数据、工具审批）。不写实现。

### 开发用 CLI（`cli.py`，Typer，命令名 `genie`）

`serve` 启动 API，`agents` 列出 agent，`ask` 在终端里跑一次 Chat mode，`seed` 生成演示数据，`eval` 跑评测。它和 API 共用同一套装配逻辑。

## 6. 评测、测试、依赖与验收标准

### 评测（`evals/`，约 150 行的自建运行器）

- 从 agent YAML 读 benchmarks，逐题在全新会话里跑 Chat mode，捕获生成的 SQL 和结果。
- 评分优先用结果集比对：把 `expected_sql` 过同一个 guard 执行，比较结果集（忽略行序和列名）；没有 `expected_sql` 的题用 LLM judge 给 Good/Bad 和理由。
- 输出控制台表格和 JSON 报告，`--min-accuracy` 不达标时退出码非零。

### 测试（pytest，不调用真实 LLM）

- SQL guard：拒绝写操作和 DDL、拒绝多语句、表白名单、行过滤在 join/CTE/子查询下都生效、列掩码、LIMIT。
- 策略：alice 看全部，bob 只看 east 且 phone 被掩码，未知用户被拒。
- 语义层：YAML 校验，上下文筛选选出相关的表和示例。
- API：用假模型（预设工具调用序列）跑通会话流程，覆盖 401/403。

### 演示数据

`genie seed` 生成 `data/demo.duckdb`，含 `sales.orders`、`sales.customers`、`sales.products`，约一千行，表列带注释。

### 依赖（uv，Python 3.14）

`deepagents`、`langchain-openai`、`langgraph`、`duckdb`、`sqlglot`、`fastapi`、`uvicorn`、`pydantic`、`pyyaml`、`typer`；开发依赖 `pytest`、`httpx`、`ruff`。

### 验收标准

1. `uv sync` 后，`genie seed` 和 `genie ask` 跑通：alice 问「上月华东销售额」，返回 SQL 与结果。
2. bob 问同一问题，结果只含 east 的行且 phone 被掩码；引用未授权的表被拒。
3. `genie eval` 跑完 sales 的 benchmark 并输出准确率。
4. API 的轮询和 SSE 两条路径可用。
5. `pytest` 全绿。

### 不在这一轮

前端 UI、图表、文档生成、定时任务、真实数仓、JWT、Postgres 会话存储、Genie Code 的实现。
