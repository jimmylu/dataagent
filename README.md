# Genie（基于 Deep Agents）

仿 Databricks Genie 系列的问数智能体骨架，用 [Deep Agents](https://github.com/langchain-ai/deepagents)（LangChain / LangGraph）实现。

| 产品 | 对应物 | 本轮范围 |
|---|---|---|
| Genie Agents | 面向业务用户的问数 agent，由 `agents/<id>/agent.yaml` 定义 | 做实：定义、语义层、SQL 工具、两种模式、评测 |
| Genie One | 统一入口，把问题路由到合适的 Genie Agent | 薄层：路由 + 委派 |
| Genie Code | 面向开发者的编码助手 | 仅占位，见 `src/genie/code/README.md` |

数据授权是独立的确定性层：模型只能通过三个 SQL 工具访问数据，每个查询在执行前都会经过 SQL guard（只读校验、表白名单、按用户注入行过滤与列掩码、行数上限），再交给只读连接。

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
uv run genie serve          # 启动 HTTP API（默认 127.0.0.1:8000）
uv run pytest               # 跑测试（不调用真实模型）
```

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

所有接口都需要 `X-User-Id` 请求头。未知用户返回 401，无权访问返回 403，错误体形如 `{"error": {"code", "message"}}`。

## 目录结构

```
agents/sales/agent.yaml     agent 定义：表、知识库、指令、示例 SQL、可信资产、基准题
config/users.yaml           用户、组与数据策略
src/genie/
  config/                   配置与模型工厂
  backends/                 SQL 后端抽象、DuckDB 只读实现、演示数据
  policy/                   身份、用户策略、SQL guard
  semantic/                 按问题筛选表与示例，生成语义层上下文
  tools/                    describe_table / run_sql / run_trusted_asset
  runtime/                  agent 装配、提示词、两种模式、调用上下文
  api/                      FastAPI 接口
  one/                      Genie One 路由
  session/                  交互式会话：启动检查、事件、流适配、渲染、循环
  code/                     Genie Code 占位
  evals/                    基准评测
  cli.py                    交互入口（genie / genie one / genie agent）与开发命令
tests/                      pytest 测试，全部使用脚本化假模型
docs/plans/                 设计与实现计划
docs/research/              框架与产品调研报告
```

## 已知限制

- **语义层上下文按问题筛选尚未接入**：agent 编译时不带问题，三张表全部进入上下文；`select_context` 的排序逻辑已有测试，但还没用于逐轮裁剪。
- **评测只做结果集精确比较**：没有 `expected_sql` 的题和形状不同的等价答案都会被判失败，也没有 LLM judge。首次实测（2026-12-24，MiniMax M4）8 题通过 7 题；未通过的一题模型返回了三列（分子、分母、百分比），而基准期望单列比例值，语义正确但形状不同。
- **HTTP API 的会话只存在进程内存里**：消息状态和对话记忆用内存存储，重启即丢；Chat mode 每次请求新建会话，暂不支持在同一会话里追问。
- **CLI 会话不落盘**：对话历史只在当前进程里，退出即丢；没有命令历史与自动补全；长会话的上下文不断增长，需要用 `/clear` 手动清除。
- **模型回答按纯文本输出**：回答里的 Markdown（标题、表格、代码块）不会渲染，原样逐字显示。
- **身份与授权是演示级的**：真实部署需要换成平台身份（SSO）和数据平台自己的授权体系；guard 之外的授权（如 `describe_table` 的元数据可见性）没有做。
- **Genie Code 未实现**。
- `genie seed` 也要求 `.env` 里已填 API Key。

## 文档

- 设计：`docs/plans/2026-12-24-genie-deepagents-design.md`
- 实现计划：`docs/plans/2026-12-24-genie-deepagents-implementation.md`
