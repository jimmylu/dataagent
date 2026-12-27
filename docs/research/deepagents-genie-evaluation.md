# 评估：Deep Agents 是否适合实现类 Databricks Genie 的数据 AI 助手

> 依据：`docs/research/deepagents-capabilities.md`（`vendor/deepagents/` 源码，deepagents SDK 0.7.56，逐条带 `路径:行号`）、`docs/research/databricks-genie.md`（官方文档）、`docs/research/embabel-capabilities.md`。本文是判断，事实出处见三份报告。

## 结论

**同样只覆盖编排层，但覆盖的部分比 Embabel 更贴 Genie 的 Agent mode，代价是栈换成 Python、安全完全自理。**

- **Genie Agents**：适合，尤其是多步的 Agent mode。它的模型自主循环、checkpointer 持久化、HITL、上下文摘要与卸载、子 agent 都是现成的，评测库也提供了可改造的框架。数据授权、语义层、SQL 执行、领域评测仍然要自建。
- **Genie One**：可做后端（父子 agent 路由 + skills），没有 UI、定时任务、文档生成。
- **Genie Code**：`libs/code` 本身就是一个终端编码 agent（对标 Claude Code），形态上比 Embabel 更接近 Genie Code 的 CLI 形态；但它是单机单用户工具，无认证、Python 3.14、Beta。

## 能力分层对照

| 层 | Genie 的做法 | Deep Agents 提供什么 | 缺口 |
|---|---|---|---|
| 数据授权与身份 | 计算凭证与数据凭证分离，Unity Catalog 以用户身份评估，行过滤/列掩码生效 | 无。THREAT_MODEL 明确把 auth 划出范围；唯一与身份相关的是 `StoreBackend` 的命名空间工厂 | 全部自建；SQL 必须以最终用户身份执行 |
| 语义层 / 知识库 | knowledge store、instructions、示例 SQL、trusted assets、实体匹配 | skills（`SKILL.md`）、`AGENTS.md` 记忆文件、RAG 需自接 | 无结构化语义层；示例里的 schema 探索靠工具反射 + 提示词猜外键 |
| NL→SQL | 复合 AI 系统 + Inspect 复核 | 无。唯一的 text-to-sql 示例用仓库外的 `langchain_community` `SQLDatabaseToolkit` | SQL 生成、校验、执行、结果集处理全部自建；示例的「只读」只是 prompt 约束 |
| Agent mode（多步） | 研究计划 → 多条 SQL → 迭代 → 带引用报告 | 模型自主循环、子 agent（隔离上下文、可用不同模型、可返回结构化结果）、摘要与工具输出卸载 | 默认栈已移除 todo 计划工具，没有规划器；过程不可审计 |
| 评测 | benchmarks + LLM judge + 就绪度阈值 | `libs/evals`：142 个行为 eval、LLM judge、Harbor 风格数据集 + 自写 verifier | Alpha、要求 Python 3.14、强依赖 LangSmith tracing、依赖未发布的 harbor dev build、workflow 仅手动触发；无 NL→SQL 数据集 |
| 接入与 API | Conversation API、SSE、MCP server | 库，不起服务；流式与 LangSmith 追踪；MCP 在 SDK 核心无实现（`libs/code`、`libs/talon` 有） | 会话与 API 层自建 |
| 运维 | 预算、trace table、审计 | LangSmith 追踪；`dcode` 有成本估算（仅展示，不设上限） | 预算、审计、留存策略自建 |
| 产品面 | Genie One 入口、Genie Code 编辑器内助手 | `libs/code` 终端编码 agent；`libs/acp` | UI、路由、定时任务、文档生成自建 |

## 关键分析

### 1. 数据授权：与 Embabel 一样是空白，且更彻底

Deep Agents 没有认证、授权、多租户，也没有按用户透传身份的机制。THREAT_MODEL 把「hosting, auth, network access controls」列为部署方责任，并写明「The library does not run a server」。

与 Embabel 相比，Embabel 至少还有 `@SecureAgentTool`（方法级授权）和 `ToolCallContext`（带外传 token）两个挂钩点；Deep Agents 连这两个都没有，身份只能在调用方传入的 `config["configurable"]` 里自己约定，再在工具实现里强制。

结论不变，而且更依赖你自己的数据平台：SQL 工具必须拿最终用户的凭证执行，并在驱动或账号层面只读。示例里「NEVER execute INSERT/UPDATE/DELETE」写在 `AGENTS.md` 里，工具本身没有限制，这种做法不能进生产。

### 2. Agent mode：这是 Deep Agents 最强的地方

Genie 的 Agent mode 是非确定性的多步研究循环。Embabel 的默认姿态是确定性动作图，开放式的探索要退到工具循环和 Supervisor，并被文档标注为不适合可审计场景。Deep Agents 反过来：整个框架就是模型自主循环，这正是 Agent mode 的形态。

配套能力也更成熟：

- 持久化直接用 LangGraph 的 checkpointer 与 store，后端任选，没有 Embabel 那种「只在 WAITING 和终态存快照、写入非事务」的边界；
- HITL 的批准/编辑/拒绝与恢复是框架内建能力；
- 长对话摘要与大工具输出卸载是默认能力；
- 子 agent 隔离上下文、可按请求动态指定结构化返回格式，对应 Genie 的 subagents。

代价是过程不可审计：没有规划器，默认栈连 todo 清单都移除了（breaking change，文档与代码有不一致）。问数里「生成 SQL → 校验 → 执行 → 出图」这类必须可复现的管线，只能靠提示词、skills 和中间件约束。

### 3. 评测：比 Embabel 强，但不是开箱可用

`libs/evals` 有完整的一套：行为 eval、轨迹断言、LLM judge、Harbor 风格数据集与自写 verifier，官方也明确允许自建数据集。所以跑 NL→SQL 评测是可行的。约束是：Alpha、Python 3.14、pytest 评测不开 LangSmith tracing 就直接退出、评分框架不随包发布、依赖未发布的 harbor dev build、CI 里评测只手动触发。

实际含义：你会参考它的数据集与 verifier 格式，自己搭一套轻量评测，而不是直接用这个包。

### 4. 安全：威胁模型写得很细，但对数据 agent 有几条硬伤

THREAT_MODEL 是自动生成、标注为实验性、且与代码有不一致（`virtual_mode` 默认值、TodoList 是否在默认栈）。它自己列出的已验证威胁里，对问数场景最相关的有：

- **T1（High）**：memory / skill 文件内容原样注入 system prompt，无清洗。`AGENTS.md` 和 skills 必须自己把关。
- **T3（High）**：LLM 可控的 `execute` 任意执行 shell，无命令校验。生产环境不要给 `execute` 工具，或必须用沙箱后端。
- 工具结果原样进入上下文，无注入扫描。**查询结果集里如果有对抗性文本，会直接进入模型的上下文**，这是数据 agent 特有的风险。
- 库不提供进程级隔离；`LocalShellBackend` 不是默认，但也没有沙箱边界。
- 用 `openai:` 前缀时默认走 OpenAI Responses API，会在 OpenAI 侧留存会话数据。

另外，LangSmith 追踪会把 prompt、工具输出（含查询结果）发到 LangSmith；评测库又强制要求开启 tracing。敏感数据场景需要先确认数据治理要求，或自托管。

### 5. 与 Embabel 的取舍

| 维度 | Embabel | Deep Agents |
|---|---|---|
| 语言与栈 | Kotlin/Java，Spring Boot | Python（SDK ≥3.11，evals/code ≥3.14） |
| 编程模型 | 确定性动作图（GOAP）+ 工具循环 + Supervisor | 纯模型自主循环（LangGraph + 中间件） |
| 可审计的固定管线 | 强 | 弱，靠提示词与中间件 |
| 持久化 | 快照只覆盖 WAITING 与终态，非事务 | LangGraph checkpointer / store，更成熟 |
| HITL | `waitFor` / `confirm` / 确认装饰器 | 中断式批准/编辑/拒绝，内建 |
| 上下文管理 | 会话与 token 预算格式化 | 摘要 + 工具输出卸载 |
| 子 agent | `@RunSubagent` | 隔离上下文、可换模型、可结构化返回 |
| 模型层 | 注册表、角色、BYOK、定价、预算与早停 | 模型无关；无注册表、角色、预算；回退重试要自己加中间件 |
| 授权挂钩 | `@SecureAgentTool`、`ToolCallContext` | 无 |
| guardrails | 有框架，无内置实现 | 无 |
| 评测 | 无（eval 模块 Experimental 且不在 vendor） | 有框架（Alpha，约束多） |
| 可观测性 | OpenTelemetry / Micrometer 自带 | LangSmith |
| 部署 | Spring Boot、MCP server、A2A、SSE | 库；服务自建 |
| 成熟度 | 自述 early stages，集成测试 tbd | SDK 0.7.56，近期有 breaking change，文档与代码有不一致 |

选择的关键不在框架能力，而在这三点：

1. **团队栈**：现有项目是 Java/Spring。数据处理生态（pandas、SQLAlchemy、DuckDB、各数仓驱动）在 Python 更全，这对数据 agent 是实打实的优势。
2. **产品形态**：要可审计的固定问数管线，Embabel 更合适；要探索式多步分析，Deep Agents 更合适。
3. **运维与治理**：两者都要自建，但 Embabel 在 Spring Security、OTel、成本预算上已有挂钩点；Deep Agents 把这些都留给调用方。

## 建议

- 如果目标是 Genie Agents 的 Agent mode，且团队能接受 Python：优先 Deep Agents，因为它省掉持久化、HITL、上下文管理三块的工作。
- 如果目标是可审计的企业问数、且要留在 JVM：Embabel 更顺，但持久化与评测要补。
- 无论选哪个，先做三件事：验证「一条 SQL 以用户身份执行、行/列权限生效」；把语义层（元数据、同义词、join、示例 SQL、trusted assets）当一等公民来建；先建 50 到 100 题的 benchmark 再谈准确率。
- 用 Deep Agents 时的额外硬性要求：SQL 工具在凭证层只读；生产不启用 `execute`；工具返回的结果集要做长度限制与结构化，警惕结果里的注入文本；审阅 `AGENTS.md` 与 skills；确认 LangSmith 的数据留存符合要求。

## 附：MiniMax M4 接入

SDK 的 `model` 参数接受任意 LangChain `BaseChatModel` 实例，自身不提供 `base_url` 配置。接 M4 时传 `ChatOpenAI(model="MiniMax-M4", base_url="https://api.minimax.cn/v1", api_key=...)` 实例即可。不要用 `openai:` 字符串前缀走默认解析，那会走 OpenAI Responses API 并触发数据留存。
