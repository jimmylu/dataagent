# 评估：Embabel 是否适合实现类 Databricks Genie 的数据 AI 助手

> 依据：`docs/research/embabel-capabilities.md`（vendor 源码 1.5.7-SNAPSHOT，逐条带 `路径:行号`）与 `docs/research/databricks-genie.md`（Microsoft Learn / Databricks 官方文档，逐条带链接）。本文是两份事实报告之上的判断，事实出处见两份报告。

## 结论

**适合做编排层，不覆盖核心壁垒。**

- **Genie Agents（自然语言问数）**：Embabel 可以承担后端的 agent 编排，尤其是多步的 Agent mode。但 Genie 真正难的三块——按提问用户身份的数据授权、语义/知识层、评测——Embabel 都不提供，必须由你的数据平台提供或自建。
- **Genie One（业务用户入口）**：Embabel 可作为后端运行时（MCP / A2A / 会话），但它主要是产品与前端工程，框架选择影响有限。
- **Genie Code（面向开发者的编码助手）**：Embabel 不是编辑器内助手，形态不匹配；`embabel-agent-code` 只适合做 CLI 式编码 agent 的起点。

## 前提校正

- 官方 Genie 家族有三个成员：**Genie One**（面向业务用户的简化 UI，原名 Databricks One）、**Genie Agents**（领域特定的问数 agent，原名 Genie Spaces）、**Genie Code**（面向开发者的编码与数据助手）。用户所说的「Genie agent」对应 Genie Agents。
- 「AI/BI Genie」这个产品名在当前 Microsoft Learn 的 Azure Databricks 文档中不存在。
- 用户给的入口 `getting-started/free-trial` 只是免费试用注册页，不含 Genie 内容；Genie 文档根在 `/azure/databricks/genie/`。

## Genie 的能力分层与 Embabel 的覆盖情况

| 层 | Genie 的做法 | Embabel 提供什么 | 缺口 |
|---|---|---|---|
| 数据授权与身份 | 计算凭证（作者的 warehouse）与数据凭证（提问用户）分离；Unity Catalog 以用户身份评估，行过滤/列掩码自动生效 | `@SecureAgentTool`（方法级 SpEL）、`ToolCallContext`（带外传递 token/租户，不进 LLM 上下文） | 没有数据级权限模型；SQL 必须以最终用户身份执行，这要你自己接 |
| 语义层 / 知识库 | knowledge store、instructions、示例 SQL、trusted assets、实体匹配 | RAG（`ToolishRag`、Lucene / pgvector / Neo4j / Spring AI VectorStore）、prompt contributor | 没有面向结构化数据的语义层；表/列筛选、join 关系、同义词、值字典都要自建 |
| NL→SQL | 复合 AI 系统：筛选上下文 → 生成 SQL → 自动重试；Inspect 复核 | 强类型结构化输出、工具循环、guardrails 框架、重试策略 | 没有 SQL 生成、校验、执行、结果集处理；`embabel-agent-jdbc` 只存 agent 进程快照 |
| Agent mode（多步） | 研究计划 → 多条 SQL → 迭代 → 带引用的报告；MCP、文件、子 agent | 工具循环（默认 20 轮）、Supervisor planner、子 agent、渐进式工具、流式、HITL | 长流程持久化有边界（见风险） |
| 评测 | benchmarks（≤500 题）+ LLM judge + 就绪度阈值 | 无（`embabel-agent-eval` 为 Experimental，且不在 vendor 内） | 全部自建 |
| 接入与 API | Conversation API（异步轮询）、Agent mode API（SSE）、MCP server | MCP server、A2A、SSE `/events/process/{id}`、REST 状态接口 | 会话持久化需外部 `embabel-chat-store`（Neo4j） |
| 运维 | 预算、unified trace table、审计 | OpenTelemetry 追踪、token 与成本事件、预算与早停 | 未定价模型按 $0 计，预算拦不住 |
| 产品面 | Genie One 跨 agent 路由、文档、定时任务、Slack/移动端；Genie Code 嵌入编辑器 | 无 UI；open mode 的目标选择能力有限 | 全部自建 |

## 关键分析

### 1. 决定性缺口：按用户身份的数据授权

Genie 的核心承诺是「查询以你的身份运行」。它靠平台能力实现：SQL 在作者嵌入凭证的 warehouse 上执行，但 Unity Catalog 以提问用户自己的身份评估数据访问，行过滤和列掩码逐用户生效。

Embabel 在这一层只有两个挂钩点：

- `@SecureAgentTool`：在执行 action 之前用 Spring Security 表达式判断「谁能调用这个动作」。文档明确它是方法级而非 HTTP 级控制。
- `ToolCallContext`：把用户 token、租户 id 带外传给工具，不进入 LLM 的 JSON schema。

也就是说，「用户只能看到自己有权限的行和列」这件事，Embabel 一点忙都帮不上。你必须：

1. 有一个支持按用户身份执行查询的数据平台（warehouse 的 per-user 凭证、OBO 令牌交换，或应用层策略引擎）；
2. 在 SQL 工具里从 `ToolCallContext` 取用户凭证并以该身份执行；
3. 绝不能让 agent 用一个宽权限的服务账号替所有用户跑 SQL。

两个安全细节：

- `ToolCallContext` 跨 MCP 边界默认 `passThrough`，会把全部上下文转发给第三方 MCP server。生产环境必须注册 `ToolCallContextMcpMetaConverter` 做白名单。
- 文档明确建议不要把密钥放进 `ToolCallContext`，密钥应放在 `@Value` / Vault / 环境变量。

### 2. 语义层是主要工作量，不是框架能省的

Genie 的质量来自人工策展：knowledge store、instructions、示例 SQL、trusted assets、实体匹配，官方故障排查页列出的典型错误（误解业务黑话、用错表/列、过滤值错误、join 错误、指标算错、忽略指令）全部是语义层问题。官方也明确不给准确率承诺。

Embabel 的 RAG 能用来做「为当前问题筛选相关表/列/示例 SQL」，但它是面向文档的通用检索：过滤只支持顶层属性，没有 metric view、join 图、值字典这些结构化概念。这部分要自建，并且是决定成败的部分。

### 3. Agent mode 是 Embabel 最匹配的部分

Genie Agent mode 本身就是非确定性的多步研究循环。Embabel 对应能力齐全：

- 单次调用内的工具循环（`DefaultToolLoop`，默认上限 20 轮，可用 `withMaxToolIterations` 调整）；
- Supervisor planner 让 LLM 按类型 schema 决定调用哪个 action；
- 子 agent（`@RunSubagent`、把 agent 交接作为工具）对应 Genie 的 subagents；
- `ProgressiveTool` / `UnfoldingTool` / `PlaybookTool` 可按进程状态和权限动态改变工具集合，对应「按用户权限跳过无权访问的源」；
- `ReplanningTool` 让工具触发重新规划；
- `ConfirmationGuardedTool`、`waitFor` 提供执行前人工确认。

需要注意的错配：Embabel 的默认姿态是确定性的动作图（GOAP），文档自己说「即使在 open mode，平台也只会执行已指定的步骤」，并把「由 LLM 决定下一步」的 Supervisor 标注为不适合需要可复现、可审计的场景。对问数场景，这既是优点（生成 SQL → 校验 → 执行 → 可视化这条固定管线可以用 GOAP 写成可审计的流程），也是约束（探索式分析只能落在工具循环和 Supervisor 上）。

### 4. 评测必须自建

Genie 的做法是 benchmarks + LLM judge + 「至少 5 题且最近一次全量运行 ≥80% 正确才判定可分享」。Embabel 没有对应能力，`embabel-agent-eval` 是 Experimental 模块且不在 vendor 内。这是产品化的必要条件，不是可选项。

### 5. 成熟度与运维风险

- README 自述「This project is in its early stages」，测试章节写着「Integration tests: tbd」。
- 持久化只覆盖 `WAITING` 与终态两个 checkpoint 边界，写入非事务、靠乐观锁，并假设每个 WAITING 进程只有一个待处理 awaitable。Genie Agent mode 的服务端超时是 30 分钟，长流程会碰到这些边界。
- 会话持久化需要 vendor 之外的 `embabel-chat-store`（Neo4j）。
- 成本预算把没有定价模型的调用按 $0 计，无法拦截。你当前的 `openai-models.yml` 没写 `pricing_model`，所以 M4 的用量不会被预算统计。
- vendor 是 1.5.7-SNAPSHOT，项目用的是 1.5.5，两者不一致。
- Agent Skills 模块是 Experimental：脚本不执行，`allowed-tools` 不强制。

## 建议

### 架构

```
前端（Web / Slack / 嵌入）
        │
        ▼
Spring Boot + Spring Security（认证用户）
        │
        ▼
Embabel agent
  ├─ 固定管线（GOAP，可审计）：解析问题 → 选上下文 → 生成 SQL → 校验 → 执行 → 出图
  ├─ 探索模式（工具循环 / Supervisor）：多步分析
  └─ ToolCallContext 携带用户凭证
        │
        ▼
自建组件
  ├─ 语义层：表/列元数据、同义词、join、示例 SQL、trusted assets、instructions
  ├─ SQL 工具：以用户身份执行，只读，限时
  ├─ 评测：benchmark 题库 + LLM judge + 回归
  └─ 数据平台：按用户授权、行过滤、列掩码
```

### 分阶段

1. **先验证授权链路**：不接 LLM，先让一条 SQL 以用户身份执行并验证行/列权限生效。这是最大的风险项。
2. **Chat mode**：单条 SQL 的问数，用固定管线 + 少量表的语义层。
3. **评测**：先建 50 到 100 题的 benchmark，再谈准确率。
4. **Agent mode**：多步分析、子 agent、MCP 外部源。
5. **Genie One 类入口**：路由、文档、定时任务，属于产品工程。

### 什么时候不必用 Embabel

如果目标只是「单库、少量表、单条 SQL 的问数」，直接用 Spring AI 的 tool calling 就够了，Embabel 的增量价值主要在多步、强类型领域模型、HITL 和可审计性上。

## 附：与当前项目配置相关的一点

vendor 里已有 MiniMax 的一等 provider（`embabel-agent-starter-minimax`，`MINIMAX_API_KEY`，默认 base-url `https://api.minimax.io/v1`），但它的模型目录只有 `MiniMax-M3` 和 `MiniMax-M2.7` 系列，没有 M4。你现在用 OpenAI 兼容协议接入 M4 的方式仍然成立；若将来升级到带该 starter 的版本，可以改用原生 provider 并补一份 M4 的模型定义。
