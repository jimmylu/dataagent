# Databricks Genie 系列产品：功能与技术要求事实调研

- 调研时间：2026-12-24
- 来源范围：仅 Microsoft Learn（`learn.microsoft.com/en-us/azure/databricks/`）、Databricks 官方文档（`docs.databricks.com`，主要用于 REST API 参考）与 Databricks 官方博客（`databricks.com/blog`）。
- 抓取方式：直接抓取页面原文后逐条摘录，未使用记忆或二手资料。
- 文档时效：所抓取页面的 “Last updated” 日期集中在 2026-12-14 至 2026-12-22；发布说明最新条目为 2026-12-18。
- 写法约定：每条事实后附来源链接；官方文档未写明的内容一律标注“官方文档未说明”，不做推测。

## 0. 起点页面核实

用户给出的入口 `https://learn.microsoft.com/en-us/azure/databricks/getting-started/free-trial` 实际是「注册 Azure Databricks 免费试用」的操作页，内容仅包含：14 天免费 DBU 额度、创建 workspace 的 Azure 前置条件（订阅、Contributor/Owner 角色、所需 `Microsoft.*` 权限列表）、Azure Portal 创建步骤与定价层（Standard / Premium / Trial）。该页面**不包含**任何 Genie、AI/BI、Unity Catalog 或 SQL warehouse 的产品说明。([来源](https://learn.microsoft.com/en-us/azure/databricks/getting-started/free-trial))

Genie 系列文档的目录根是 `https://learn.microsoft.com/en-us/azure/databricks/genie/`，其页面描述为 “Genie is a family of AI data experiences: Genie One for business users, Genie Agents for data teams, and Genie Code for developers.”([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/))

---

## 1. 产品界定

### 1.1 Genie 家族（官方口径）

官方文档把 Genie 定义为「Azure Databricks 面向用户的 AI 体验」，让组织内每个用户在一个入口用自然语言提问、浏览 AI/BI 仪表板、运行 Azure Databricks Apps；每个答案都基于组织数据并由 Unity Catalog 治理。Genie 产品属于 Databricks AI assistive features。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/))

家族三个成员（官方原文）：

- **Genie One**：面向业务用户的简化界面，用于发现数据资产并与之交互。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/))
- **Genie Agents**：领域特定的环境，数据团队在其中配置可信数据、指标和业务规则，为 Genie One 的答案提供支撑。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/))
- **Genie Code**：面向开发者与技术从业者的 AI 编码与数据助手，运行在 Azure Databricks workspace 内。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/))

同属 Genie 家族但不在上述三项之内的还有 **Genie ZeroOps**（后台 agent，监控 job/pipeline/table，检测失败与数据质量问题、定位根因、提出修复建议；当前为 Beta，需 workspace 管理员在 Previews 页开启）。([来源](https://learn.microsoft.com/en-us/azure/databricks/zeroops/))

### 1.2 「AI/BI Genie」/「Genie space」/「Genie agent」

- **Genie Agents 原名 Genie Spaces**。官方文档在每个 Genie Agents 页面顶部都注明 “Genie Agents were formerly known as Genie Spaces.”([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 改名发生在 2026-07-09 的发布说明中：“Genie Agents (formerly Genie Spaces) renamed to Genie Agents”。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
- **Genie Agent 的定义**：Azure Databricks 中领域特定的自然语言聊天界面，用户提问后得到 SQL 查询、结果表和可视化；数据分析师用注册到 Unity Catalog 的数据集、示例 SQL 查询、表达业务语义的 SQL 表达式和文本指令来策展每个 agent。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/))
- **「AI/BI Genie」这一产品名在本次抓取的全部 Microsoft Learn Azure Databricks 页面中未出现**（对约 40 个页面做全文检索，命中 0 次）。官方当前的表述是：AI/BI 产品线包含仪表板；「Genie One includes Genie Agents for conversational analytics and the Genie One UI for business users」。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/))
- Databricks 官方博客的历史口径是：「Genie began as a conversational analytics assistant in Databricks AI/BI」，随后 Genie Spaces 演进为 Genie Agents。([来源](https://www.databricks.com/blog/introducing-genie-one-genie-ontology-and-genie-agents))
- 名称最接近的官方产品即 **Genie Agents（原 Genie Spaces）**，说明见上。

### 1.3 Genie Code

Genie Code 是 Azure Databricks workspace 内面向开发者与技术从业者的 AI 编码与数据助手：生成并运行代码、构建 pipeline 与 AI/BI 仪表板、调试错误，并直接使用 Unity Catalog 的表、列与血缘。它运行在 notebook、SQL editor、Lakeflow Pipelines Editor、AI/BI 仪表板和 MLflow 中，聊天在页面间切换时保持。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/))

### 1.4 「Genie One」——核实结论：**存在，是官方产品**

- Microsoft Learn 有独立的 Genie One 文档目录 `https://learn.microsoft.com/en-us/azure/databricks/genie-one/`，并在 Genie 家族总览中列为三个成员之一。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/))
- 官方定义：「Genie One is the simplified Azure Databricks UI for business users, a single entry point for interacting with data and AI without navigating technical concepts like compute, queries, models, or notebooks.」([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/))
- **Genie One 原名 Databricks One**（文档注明 “Genie One was previously known as Databricks One”）。命名沿革：2026-04-27「Databricks One renamed to Genie」；2026-06-09「Genie renamed to Genie One」。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/)、[来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
- Genie One 于 **2026-01-20 正式 GA**。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
- 官方博客（2026-06-16）把 Genie One 描述为 “the data-smart AI coworker for business users”，并称 “Genie One, Genie Agents, and Genie Code are now generally available”。([来源](https://www.databricks.com/blog/introducing-genie-one-genie-ontology-and-genie-agents))
- Genie One 的能力范围（官方列举）：用自然语言提问（Genie One 找到相关 Genie Agent 或数据资产、编写并运行 SQL、引用所用来源）；在一个地方查看共享给自己的 AI/BI 仪表板、Genie Agents、Apps 和表（账号级可跨 workspace）；答案基于组织业务上下文且「以你的身份运行查询」，因此 Unity Catalog 权限、row filter、column mask 生效；把答案变成工作产出（起草文档、生成幻灯片（Beta）、定时报告、在 Jira/Slack 等连接工具中执行动作）；可在 Web UI、移动端与桌面端、Chrome 新标签页、Slack 中使用。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/))

### 1.5 相关但不同的官方产品名（避免混淆）

- **Unity Ontology**（原 Genie Ontology）：统一的上下文层，为 Genie One、Genie Code 及其他平台上的 agent 提供组织业务地图；Genie One 与 Genie Code 自动使用它，其他 agent 通过 MCP 工具使用。([来源](https://learn.microsoft.com/en-us/azure/databricks/unity-ontology/))
- **Unity Search**（原 Genie Search）：连接 Google Drive、Jira、Confluence 等外部源供 Genie 检索。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/))
- **Genie App Builder**：用自然语言在 Azure Databricks UI 中构建 Databricks Apps（Beta）。([来源](https://learn.microsoft.com/en-us/azure/databricks/dev-tools/databricks-apps/genie-app-builder))
- **Genie Migrate**：基于 Genie Code 的迁移工具，把其他数据仓库的 SQL/ETL 转换为 Databricks SQL 或 notebook。([来源](https://learn.microsoft.com/en-us/azure/databricks/migration/genie-migrate/convert))
- **Genie for Industries**：面向 Genie One 的行业上下文引擎（打包行业本体 + Databricks skills + 合作伙伴连接器与数据），2026-12-10 GA。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/genie-for-industries)、[来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))

---

## 2. AI/BI Genie（Genie Agents）的工作原理

### 2.1 总体机制

- Genie Agents 使用 **compound AI system（复合 AI 系统）** 解释业务问题并生成答案，而不是单一 LLM。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- Genie 从带注释的表和列中选择相关名称与描述，把自然语言问题转换为等价 SQL；尽可能返回生成的查询与结果表；如果无法生成答案，可以先提澄清问题再作答。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 文本转 SQL 使用 **Chain-of-Thought 推理**：先识别相关列与指令，再规划 SQL 生成，最后合并成单条查询。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- Chat 模式下 Genie **不解释查询结果、不给建议**；官方建议提具体的数据型问题，而不是寻求解释或建议。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))

### 2.2 语义模型 / Unity Catalog 的作用

- Genie Agent 基于注册到 **Unity Catalog** 的数据，包括 managed table、external table、foreign table、view、metric view 和 materialized view。Genie 使用 Unity Catalog 对象上的元数据，加上作者策展的 agent 级 knowledge store 来生成答案。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 生成答案时使用的组件（官方表格）：Unity Catalog 表元数据（表名、描述、已定义的主键 PK / 外键 FK 关系）；列名与描述；knowledge store 上下文；示例 SQL 查询；已加入 agent 的全部 SQL 函数；General instructions 文本；当前对话的 prompt 与响应历史（受 token 上限影响，最旧部分会被排除）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 部分表信息（owner、表大小）默认不包含，需通过 information schema 视图获取。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- Genie Agent **只使用显式挂载在 Sources 下的数据源**；即使指令或元数据引用了未挂载的表或 Unity Catalog 函数，Genie 也不会查询。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- Genie 可把 agent 的上下文**导出为 metric view**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- **Unity Ontology** 为 Genie One 与 Genie Code 提供共享上下文层；Genie Agents 属于 ontology 中的 “modeled knowledge” 来源之一。([来源](https://learn.microsoft.com/en-us/azure/databricks/unity-ontology/))

### 2.3 SQL 生成与执行流程

- 多数情况下 Genie 生成一条 SQL，在 agent 的 **SQL warehouse** 上运行；**生成的查询始终是只读的**；重试自动处理，并发与扩缩由 SQL warehouse 负责。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- **两类凭证分离**：
  - 计算访问：生成的 SQL 用 agent 作者嵌入的计算凭证在 SQL warehouse 上运行，终端用户不需要 warehouse 权限。
  - 数据访问：Unity Catalog **以终端用户自己的身份**评估数据访问，每条查询在 query history 与 agent 监控页中都归属终端用户。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- **超时**：Genie 取消运行超过 5 分钟的 SQL 查询，取消运行超过 30 分钟的消息。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/troubleshooting))
- **作者离职风险**：agent 用「最近一次配置 warehouse 的作者」嵌入的计算凭证访问 warehouse；若该作者被移出 workspace，凭证失效，所有用户的查询都会失败，需另一位至少 CAN EDIT 的用户重新配置 warehouse。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/troubleshooting))

### 2.4 Knowledge store（知识库）

- knowledge store 是一组策展的语义定义，包含：agent 级元数据定制（表、列、业务术语与同义词描述）；agent 级数据定制（不改底层 Unity Catalog 表的简化数据集）；prompt matching（format assistance 与 entity matching）；join 关系；SQL 表达式（measures / filters / dimensions）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- **所有 knowledge store 配置的作用域仅限该 Genie Agent，不影响 Unity Catalog 元数据或其他资产。**([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- 上限：每个 agent 最多 **200 条 knowledge store snippet**（表描述、join 关系、SQL 表达式共享该额度）；文本指令、示例 SQL、SQL 函数、列描述、prompt matching 设置不占该额度。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- 可隐藏列（从 Genie 上下文移除，不影响底层数据与权限）；可编辑列描述与同义词。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- **Prompt matching**：format assistance 为所有符合条件的列提供代表性值；entity matching 为最多 **120 个列**提供去重值列表，每列最多 **1,024 个不同值**、每值最多 **127 字符**，数据存放在 workspace 的存储桶中。Row filter 会让整张表被排除出 prompt matching；column mask 只排除被掩码的列；对引用了带 filter/mask 表的视图与 dynamic view，Genie 不做这些排除，需手动关闭。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- **Knowledge mining**：Genie 分析 Unity Catalog 元数据（主键/外键自动存为 join 关系），并从作者在对话中的点赞或下载结果行为中学习，建议新的 SQL 表达式与 join 关系。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))

### 2.5 Instructions（指令）

- Instructions 是纯文本，说明 Genie 如何解释数据与回答问题（业务规则、术语偏好、日期格式等）。General text instructions 应用于所有 prompt；只对部分 prompt 相关的上下文应改用示例查询/函数或表注释。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- 上限：**每个 agent 100 条 instruction**；每条示例 SQL、每个 SQL 函数、整段 General instructions 文本块各算一条。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- 只有文本指令能影响摘要（summary）生成；SQL 示例与 SQL 表达式不影响摘要；摘要长度与详细程度不可自定义。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/best-practices))
- 可通过显式指令让 Genie 在特定场景先提澄清问题（需写明触发条件、缺失信息、必须执行的动作、示例问句）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/best-practices))

### 2.6 Trusted assets（可信资产）

- Trusted assets 是「逻辑已被 agent 作者验证过」的参数化示例查询与 SQL 函数；当 Genie 用 trusted asset 生成答案时，给出 **verified answer**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- 组成：参数化示例 SQL 查询（Chat 模式下，当参数化查询的原文被用于生成响应时给出 verified answer，用户可改参数值重跑）；注册在 Unity Catalog 的 SQL 函数（Genie 支持标量函数与表值函数，**无法查看或修改函数内的 SQL**）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- 权限：至少 CAN EDIT 的用户可增删 trusted assets；使用方需对作为 trusted asset 的 SQL 函数有 `EXECUTE` 权限。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- 官方提示：Genie 有时会把问题匹配到错误的函数或查询，需人工核对。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))

### 2.7 Benchmarks（基准）

- Benchmarks 是用于评估和度量 Genie Agent 响应准确率的一组测试问题；**与指令不同，benchmark 仅用于评估，Genie 不会用 benchmark 问题或 SQL 改进自身上下文**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 详见第 6 节。

### 2.8 多轮对话与澄清提问

- 每个对话线程保留上下文，可在同一线程内追问（例如先问「按产品线看销售」，再补「只看 2024 年 7 月」）；上下文不会带到其他聊天。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 无法回答时，Genie 可能反问澄清问题，或说明基于现有信息无法回答；用户可在同一对话中定义术语、关系或业务黑话。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 可编辑已发出的问题（修改后重新生成）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 每次回答后 Genie 会基于 agent 指令与对话上下文生成 **suggested follow-up questions**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 容量：每个 Genie Agent 最多 **200,000 个会话**，每个会话最多 **10,000 条消息**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- 查询结果保留 **30 天**；超过后需重新生成响应或重跑 SQL。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 语言：可用英语以外的语言（如葡萄牙语、法语），但底层 agent 框架用英语包装 prompt，响应有时仍会出现在英语中。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))

### 2.9 结果可视化

- 回答通常包含自然语言答案 + 结果表；Genie 检测到可视化能提升清晰度时还会返回可视化；响应结构随问题而变，若生成了 SQL 则包含在响应中。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- 响应可包含：Analysis（问题理解、找到的相关数据、引用的 SQL 示例、思考步骤）、Summary、Result table、Associated visualizations、Applied filters（可编辑过滤值）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 可在聊天窗口编辑可视化（换图表类型、配置项）、把可视化保存到新建或已有仪表板、格式化结果列。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 下载：CSV 最多约 **1 GB**；可视化可下载 PNG。在启用 workspace 存储账号防火墙支持的工作区，CSV 下载限制为 **5,000 行**，更大下载会返回 403 `AuthorizationFailure`。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 可复制结果到剪贴板；Agent 模式下可把报告导出为 PDF。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))

### 2.10 Agent 模式（Agent mode）

- **Agent mode 是多步推理模式**：创建并迭代研究计划、运行多条 SQL、从每次结果中学习并调整，直到有足够证据，输出带引用、可视化和支撑表的结构化报告。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- Agent mode **原名 Research Agent**（2026-02-18 更名）；2026-07-02 **GA**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts)、[来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
- **Flash** 是 Agent mode 的一个选项，优先响应速度，适合简单任务（如按地区拆分指标、统计未关闭工单）；使用与标准 Agent mode 相同的能力（SQL、volume 文件、上传文件、MCP 连接器），但推理时间更少、回答更简洁。Flash 于 2026-12-11 GA。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts)、[来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
- 模式在会话创建时选定并保持，切换需新开会话；可选定具体模型与推理 effort（可选模型取决于 workspace 与区域）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 三种模式对比（官方表格）：
  - Chat mode：适合单条 SQL 可答的结构化数据问题；不能分析非结构化文件、不能用 MCP 连接器或子 agent、不能把复杂问题拆成多步。
  - Standard Agent mode：复杂探索性问题（如「为什么指标变了」），返回带引用/可视化/支撑表的详细报告；耗时最长。
  - Agent mode: Flash：简单问题求快；牺牲深度换速度。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- **Inspect**（Public Preview）：对生成的 SQL 做高级推理复核——审阅初始 SQL、编写更小的 SQL 验证过滤值/日期范围/join 与聚合、识别缺陷、生成改进版、最终比较并返回更准确的一条。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- Agent mode 可通过 Agent mode API 编程调用。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))

### 2.11 MCP 与外部工具

- Genie Agent 可用 MCP 工具从外部工具/源拉取上下文并执行动作；作者挂载 Databricks 提供的连接器或在 Unity Gateway 注册的外部 MCP server；用户在 **Agent mode** 对话中使用。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools))
- **Databricks 提供的连接器**：Google Drive、Gmail、Google Calendar、Microsoft 365、Atlassian（Jira/Confluence）、Asana、Glean（Beta）、Slack、GitHub。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools))
- 外部 MCP server：自托管或第三方，在 Unity Gateway 注册。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools))
- 每次工具调用由 Azure Databricks 通过 Unity Catalog 与 Unity Gateway 治理。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools))
- 认证：按用户 OAuth（每人需各自登录）或共享凭证。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools))
- **限制**：MCP 工具**仅在 Agent mode 运行**，Chat mode 不支持；每个 Genie Agent 最多 **10 个 MCP 连接**；**服务主体不能使用 MCP 工具**；仅 account-only 用户不可用 MCP 工具；每个用户必须在被连接的每个工具/源中有账号。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools))
- 各连接器限制举例：Google Drive 单文件最大 25 MB、仅支持原生 Google Workspace 文件；Gmail 只能搜索/阅读/起草，不能发送或编辑；Microsoft 365 可起草 Outlook 邮件但不能发送、SharePoint 文件 25 MB 且不支持 PDF/图片等二进制；Glean（Beta）仅搜索；Slack 发送后不能编辑或删除；GitHub 写入限于文件内容/issue/PR、默认仅公开仓库、不支持 GitHub Enterprise Server。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools))
- Genie One 侧的 MCP：Databricks 提供的连接器、Marketplace 上的 MCP server、在 Unity Catalog 注册的自定义 MCP service；除 Glean（Beta）与遗留连接外都经 Unity Gateway，网关在每次调用前检查 `EXECUTE` 权限并把用量与审计日志写入 system table。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/external-sources))
- Genie Code 侧的 MCP：Databricks 提供的连接器（另含 Power BI、Tableau Cloud，均为 Public Preview）+ 工作区内的外部/自定义 MCP server；每个用户单独认证，OAuth token 不共享。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/mcp))

### 2.12 非结构化数据（Unity Catalog volumes）

- Genie Agent 可分析 Unity Catalog volume 中的非结构化文件（PDF、Word、幻灯片、图片）；作者挂载 volume，用户在同一对话中把文件内容与结构化表一起提问。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/volumes))
- 机制：检索与问题最相关的文件内容加入上下文，与结构化数据一起推理，答案带引用（可指向源文件的具体页）。**文件分析仅在 Agent mode 运行。**([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/volumes))
- 权限：始终使用提问用户的权限；缺少 `READ VOLUME` 的 volume 会被跳过。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/volumes))
- 依赖：Unity Catalog、Agent mode 区域可用、Lakebase、`ai_parse_document`、Foundation Model APIs 在区域内可用。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/volumes))
- 该能力 2026-12-04 GA。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
- Chat mode 只能处理结构化数据，无法回答 PDF/Word 等非结构化内容。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))

### 2.13 文件上传

- 可向 Genie Agent 会话上传 CSV、Excel、PDF，与 Unity Catalog 表一起用自然语言查询。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/file-upload))
- 上限：每个会话最多 **25 个文件**；CSV/Excel 单文件 < 200 MB、少于 100 列；PDF < 20 MB、不超过 100 页、不超过 15,000 字符。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/file-upload))
- PDF 上传需要 Agent mode 与 partner-powered AI features，使用 `ai_parse_document`；**PDF 上传仅 UI 可用，不支持 API 上传**；上传的 PDF 只作用于当前会话。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/file-upload))
- Genie One 侧上传限制不同：CSV/Excel < 200 MB；PDF < 20 MB 且 ≤ 100 页、每页最多读 4,000 字符；图片 < 5 MB；Markdown/txt < 20 MB；每会话最多 100 个文件、单次最多 5 个。上传文件存放在 Unity Catalog managed volume，无固定保留期。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/chat))
- Genie One 与 Genie Agents 的文件上传已于 2026-10 GA（不再需要 preview 开关）。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))

### 2.14 子 agent（Subagents）

- 一个 Genie Agent 可把其他 Genie Agent 作为 subagent 挂载（**Beta**，需 workspace 管理员在 Previews 页开启 “Subagents in Genie Agents”）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 父 agent 在 Agent mode（含 Flash）中决定向哪些子 agent 提问、子 agent 以 Agent mode 作答、父 agent 汇总答案与表/图/SQL。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 限制：父 agent 最多 **50 个子 agent**；嵌套最多 **5 层**（父 agent 算第一层）；单个问题最多触发 **20 次子 agent 运行**；仅 Agent mode 支持，Chat mode 不支持；父 agent 不能直接查子 agent 的表；同一问题链路中已参与的 agent 不会被再次询问。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- 权限：用户只能得到其至少有 CAN VIEW 的子 agent 的答案；每个子 agent 以提问用户身份查数据，Unity Catalog 权限、row filter、column mask 同样生效。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 子 agent 必须与父 agent 在同一 workspace；随仪表板自动创建的 Genie Agent 不能作为子 agent。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))

---

## 3. 开发者接口

### 3.1 Genie Agents API 的三类能力

- **Chat mode APIs**：在应用、聊天机器人、agent 框架中做自然语言数据查询，支持有状态会话与追问。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))
- **Agent mode APIs**：以编程方式在 Agent mode 发送 prompt，流式获取推理与 SQL 结果，接收带引用的最终报告。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))
- **Management APIs**：以编程方式创建、配置、跨 workspace 部署 Genie Agent，用于 CI/CD、版本控制与自动化管理。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))

### 3.2 Chat mode Conversation API：端点、请求、响应、异步轮询

- **启动会话并发送首条消息**：`POST /api/2.0/genie/spaces/{space_id}/start-conversation`，Launch stage **GA**，API scope `genie`。请求体：`content`（必填，消息文本）、`enable_visualization`（可选布尔）。返回 `message_id` 与初始状态的 `message` 对象。**消息异步处理，需轮询 Get a conversation message 直到 `status` 为 `COMPLETED`、`FAILED` 或 `CANCELLED`。**([来源](https://docs.databricks.com/api/genie/v1/genie-start-conversation))
- **在已有会话中发消息**：`POST /api/2.0/genie/spaces/{space_id}/conversations/{conversation_id}/messages`，GA，scope `genie`；AI 响应会使用该会话中此前所有消息。([来源](https://docs.databricks.com/api/genie/v1/genie-create-conversation-message))
- **消息状态枚举**：`FETCHING_METADATA`、`FILTERING_CONTEXT`、`ASKING_AI`、`PENDING_WAREHOUSE`、`EXECUTING_QUERY`、`FAILED`、`COMPLETED`、`SUBMITTED`、`QUERY_RESULT_EXPIRED`、`CANCELLED`。([来源](https://docs.databricks.com/api/genie/v1/genie-start-conversation))
- **响应中的 attachments**：每个 attachment 承载响应的一部分。
  - `text`：AI 生成文本；`purpose` 字段区分 `TEXT_ATTACHMENT_PURPOSE_ANSWER`（最终答案/摘要）与 `FOLLOW_UP_QUESTION`（澄清追问）。([来源](https://docs.databricks.com/api/genie/v1/genie-create-conversation-message))
  - `query`：生成的 SQL，含 `title`、`query`、`description`、`parameters`（`keyword`/`value`/`sql_type`）、`statement_id`（Statement Execution API 的 statement id）、`query_result_metadata`（`row_count`、`is_truncated`）、`thoughts`（**Public Preview**，含 `THOUGHT_TYPE_DESCRIPTION` / `UNDERSTANDING` / `DATA_SOURCING` / `INSTRUCTIONS` / `STEPS`）。([来源](https://docs.databricks.com/api/genie/v1/genie-create-conversation-message))
  - 另有 `suggested_questions`（Genie 建议的追问）与可视化信息（可视化名称、来源 query attachment 的 ID）。([来源](https://docs.databricks.com/api/genie/v1/genie-create-conversation-message))
- **获取查询结果**：`GET /api/2.0/genie/spaces/{space_id}/conversations/{conversation_id}/messages/{message_id}/attachments/{attachment_id}/query-result`，GA；仅在消息状态为 `EXECUTING_QUERY` 或 `COMPLETED` 时可用；返回 `statement_response`（SQL Statement Execution 响应，含 `statement_id`、状态 `PENDING`/`RUNNING`/`SUCCEEDED`/`FAILED`/`CANCELED`/`CLOSED`）。([来源](https://docs.databricks.com/api/genie/v1/genie-get-message-attachment-query-result))
- **其他 Chat mode 端点**（均列在 Conversation API 参考页）：列出会话、删除会话、列出/获取/删除会话消息、给消息加评论、列出评论、发送消息反馈、执行 attachment SQL、启动完整查询结果下载、查询下载状态、下载 attachment 可视化。([来源](https://docs.databricks.com/api/genie/v1/conversation))
- **轮询最佳实践（官方）**：API 不会替你重试失败请求，需自建队列与指数退避；每 1–5 秒轮询一次直到收到终态；多数查询把轮询限制在 10 分钟内；轮询间隔用指数退避最大到 1 分钟；**每个会话（session）新开一个 conversation**，避免跨会话复用线程降低准确率；记录 API 请求与响应以便调试、监控用量与成本；用 `GET /api/2.0/genie/spaces/{space_id}/conversations` 与 `DELETE .../conversations/{conversation_id}` 管理会话以保持在 200,000 会话上限内。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))
- **子 agent 与 API**：要得到使用 subagent（Beta）的答案，必须通过 Agent mode API 向父 agent 发 prompt；Conversation API 的消息端点与 Genie Agent MCP server **不返回子 agent 结果**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))

### 3.3 Agent mode API

- `POST /api/2.0/genie/agents/{agent_id}/responses`：向 Genie agent 提问并通过 **Server-Sent Events（SSE）** 流式返回；省略 `conversation_id` 即新建会话，提供则续接；断开流**不会**取消响应，需用 cancel 端点停止。scope `genie`。([来源](https://docs.databricks.com/api/genie/v1/agent-mode-create-response))
- 请求体：`input`（数组，恰含一个 `type: message`、`role: user` 的项，`content` 为 `{"type":"input_text","text":"..."}`；或 `elicitation_response` 项用于回答 prompt）、`conversation_id`、`execution_mode`（`STANDARD` / `FLASH`，**stage: beta**；会话创建时确定，后续轮次不一致会 `BAD_REQUEST`）、`enable_viz`（默认 false）。([来源](https://docs.databricks.com/api/genie/v1/agent-mode-create-response))
- 事件流：每个事件带单调递增 `sequence_number`；`response.created`、`response.output_item.added/updated/done`、`response.completed`（成功）、`response.incomplete`（等待调用方，如工具审批或登录）、`response.failed`（失败）；**服务端超时 30 分钟**。([来源](https://docs.databricks.com/api/genie/v1/agent-mode-create-response))
- 输出项类型：`reasoning`（推理文本）、`function_call`（名为 `execute_sql` 的 SQL 调用）、`function_call_output`（查询结果，output 含查询标题 + Markdown 表）、`message`（用户问题/助手报告/系统错误）、`mcp_call`（MCP 连接器工具调用，**连接器输出不返回**）、`elicitation`（`tool_call_approval` 或 `oauth_login`）。([来源](https://docs.databricks.com/api/genie/v1/agent-mode-create-response))
- 取消端点：`POST /api/2.0/genie/agents/{agent_id}/conversations/{conversation_id}/responses/{response_id}/cancel`；另有 List conversation items 端点。([来源](https://docs.databricks.com/api/genie/v1/conversation)、[来源](https://docs.databricks.com/api/genie/v1/agent-mode-create-response))

### 3.4 Management API（两种格式）

**A. `serialized_space`（字符串）格式 —— Genie API `/api/2.0/genie/spaces`**

- 创建：`POST /api/2.0/genie/spaces`（GA）；请求体 `warehouse_id`（必填，16 位十六进制）、`parent_path`（可选）、`serialized_space`（必填，JSON 字符串，配置至少要含一个 table / metric view / volume / MCP connection / sub-agent 数据源）、`title`、`description`。([来源](https://docs.databricks.com/api/genie/v1/create-space))
- 列出：`GET /api/2.0/genie/spaces`（GA，`page_size` 默认 20、上限 100，支持 `page_token`）。([来源](https://docs.databricks.com/api/genie/v1/genie-list-spaces))
- 获取：`GET /api/2.0/genie/spaces/{space_id}`（GA），`include_serialized_space=true` 时返回配置与 `etag`，需至少 CAN EDIT。([来源](https://docs.databricks.com/api/genie/v1/genie-get-space))
- 更新：`PATCH /api/2.0/genie/spaces/{space_id}`（GA），设置 `serialized_space` 会整体替换配置。([来源](https://docs.databricks.com/api/genie/v1/update-space))
- `serialized_space` 结构：`version`（新 agent 用 `2`）、`config.sample_questions`、`data_sources`（`tables`、`metric_views`、`mcp_connections`）、`instructions`（`text_instructions`、`example_question_sqls`、`sql_functions`、`join_specs`、`sql_snippets` 的 filters/expressions/measures）、`benchmarks.questions`。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))
- **校验规则（严格）**：
  - 所有 ID 必须是 **32 位小写十六进制**（无连字符 UUID）。
  - 含 ID/identifier 的集合**必须预先排序**，未排序会被拒绝（tables/metric_views 按 `identifier`；column_configs 按 `column_name`；sample_questions、text_instructions、example_question_sqls、sql_functions、join_specs、sql_snippets、benchmarks.questions 按 `id`）。
  - 唯一性：sample_questions 与 benchmarks.questions 的 ID 跨两个集合唯一；指令类 ID 全局唯一；`(table_identifier, column_name)` 组合唯一。
  - 长度与数量：单个字符串元素上限 25,000 字符；重复字段上限 10,000 项；**每个 agent 最多 1 条 text instruction**。
  - join spec 的 `sql` 必须恰好两个元素：反引号别名的 join 条件 + 关系类型注解（如 `"--rt=FROM_RELATIONSHIP_TYPE_MANY_TO_ONE--"`），可选值 MANY_TO_ONE / ONE_TO_MANY / ONE_TO_ONE / MANY_TO_MANY；缺失注解会被拒绝。多列 join 需为每对关系单独建 join spec。
  - 表标识必须是三级命名空间 `catalog.schema.table`；每条 benchmark 必须恰有一个 `format: SQL` 的答案；snippets 的 SQL 字段不能为空。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))
- `mcp_connections` 对象的字段：`connection_name`（MCP 服务全名）、可选 `guidance`、可选 `disabled_tools`（省略或空数组表示全部工具开启；工具名保存时不校验）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))

**B. `definition`（结构化 JSON）格式 —— Genie Agents API `/api/2.0/genie/agents`**

- 创建 `POST /api/2.0/genie/agents`（**GA**，scope `genie-agents`），可用 `?genie_agent_id=` 自定 ID（32 位小写十六进制、非全零；已被占用含回收站中的会返回 `ALREADY_EXISTS`）。([来源](https://docs.databricks.com/api/genie-agents/v1/create-genie-agent))
- 列出 `GET /api/2.0/genie/agents`（GA），`view=GENIE_AGENT_VIEW_FULL` 才返回 `definition`；**由集成（如仪表板）创建的 Genie Agent 不在列表中**。([来源](https://docs.databricks.com/api/genie-agents/v1/list-genie-agents))
- 更新 `PATCH ...?update_mask=<field>`（只改命名字段；`definition` 整体替换；可用 `etag` 做乐观并发，冲突返回 `ABORTED`）；删除 `DELETE` 会移入回收站，ID 在回收站期间保留。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/manage-using-api))
- `definition` 四部分：`config.sample_questions`；`resources`（`tables` + 可选 `column_configs`、`volumes`、`mcp_connections`、`sql_functions`）；`instructions`（一条 `text_instruction` + `example_question_sqls`、`join_specs`、`sql_snippets`）；`benchmarks.questions`。创建时 `resources` 至少要有一个 table、volume 或 MCP connection。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/manage-using-api))
- 与 `serialized_space` 的差别：`definition` 是结构化 JSON，无需转义为字符串，没有 version 字段。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/manage-using-api))
- 限制：新建 agent 需短暂时间才出现在 list 结果中；definition 中列表未排序或 ID 格式不对会返回 `INVALID_PARAMETER_VALUE`。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/manage-using-api))

### 3.5 Benchmark 评测 API

- `POST /api/2.0/genie/spaces/{space_id}/eval-runs`，**Launch stage: Beta**；异步执行，用 Get a benchmark evaluation run 轮询到终态；请求体 `benchmark_question_ids`（空则评测全部）、`execution_mode`（workspace 不支持的模式会被拒绝）。([来源](https://docs.databricks.com/api/genie/v1/genie-create-eval-run))
- 相关端点还有 Get benchmark evaluation run、Get benchmark evaluation result details、List results for a benchmark evaluation run、List benchmark evaluation runs。([来源](https://docs.databricks.com/api/genie/v1/conversation))

### 3.6 Genie One API

- **Beta**，需 workspace 管理员在 Previews 页开启 “Genie One API” preview。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))
- `POST /api/2.0/genie/one/responses`：向 Genie One 提问并以 SSE 流式返回；scope `genie`；workspace 必须开启 Genie One API access。([来源](https://docs.databricks.com/api/genie-one/v1/create-response))
- 请求体 `input`（非空字符串，或恰含一条 user message 的数组）、可选 `conversation_id`、`warehouse_id`、`user_timezone`（IANA 时区，用于解释相对日期）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))
- 事件：`response.created`（保存 `response.id` 与 `response.conversation_id`）、`response.output_item.added/updated/done`、`response.completed` / `response.failed` / `response.incomplete`，流以 `data: [DONE]` 结束；每条助手消息有 `phase`（`commentary` 为进度，`final_answer` 为答案）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))
- 断线恢复：`GET /api/2.0/genie/one/conversations/{conversation_id}/responses/{response_id}`；**不要重发 POST**（每次 POST 都会新建一个 response）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))
- 引用：每个 `output_text` 的 `annotations` 含 `title`、`asset_type`（如 `TABLE`、`NOTEBOOK`、`WEB`）、`identifier`、`index`。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))
- 会话管理：`GET /api/2.0/genie/one/conversations`（`page_size` 默认 20、上限 100）、`GET .../conversations/{id}`、`GET .../conversations/{id}/items`、`DELETE .../conversations/{id}`；API 创建的会话属于调用用户/服务主体，并出现在其 Genie One 聊天历史中。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))
- 限制：单次请求一个问题，上限 25,000 UTF-8 字节；不支持图片、文件与多条消息；一个会话同时只能有一个 active response（新问题返回 HTTP 409）；按 workspace 限流，超限返回 429。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))
- 权限要求：调用方需能使用 Genie One（Consumer access 或更高 entitlement）、对所用 Unity Catalog 数据有 `SELECT`；指定 warehouse 需至少 CAN USE，不指定则由 Genie One 选择。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))
- 读取已保存的 response 或会话历史只返回存储内容，**不会重跑查询或重新校验底层数据权限**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))

### 3.7 权限与认证要求（API）

- 发送 prompt（Chat mode 或 Agent mode API）需要：至少 CAN VIEW 的 Genie Agent 权限；对 agent 所用 Unity Catalog 对象至少 `SELECT`（Genie 用你自己的 Unity Catalog 权限评估数据访问）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))
- 用 Management API 创建/更新 agent 需要：Databricks SQL access entitlement；至少 CAN USE 的 pro 或 serverless SQL warehouse；对所用数据对象至少 `SELECT`；对被更新的 agent 至少 CAN EDIT。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))
- 认证：生产环境有浏览器用户时用 OAuth U2M；无浏览器时用服务主体 OAuth M2M（服务主体必须有权访问所需数据与 SQL warehouse）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))
- Genie One API 接受带 `genie` scope 的 OAuth access token。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))

### 3.8 SDK、CLI、IaC

- 可用 Azure Databricks SDK 调用这些 API。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))
- Genie One API 的 Python 示例用 Databricks SDK for Python 解析认证（兼容 OAuth U2M / M2M / 配置 profile），再用 `requests` 发请求。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))
- Declarative Automation Bundles 支持 `genie_agents` 资源，用与 `definition` 相同的结构写成 YAML，需 Databricks CLI 1.29.0 及以上与 direct deployment engine。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/manage-using-api))
- 官方建议用 Declarative Automation Bundles 定义、部署、版本化 Genie Agent（可复现部署、变更历史、跨环境晋升）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/best-practices))
- Genie Agents API GA 时同时提供了 `databricks_genie_agent` Terraform 资源。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
- Genie Code CLI 使用 Databricks CLI（含 `databricks genie` 命令，如 `databricks genie ask`）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/genie-code-cli))

### 3.9 MCP 作为接入方式

- **Genie Agent MCP server**（**Public Preview**，需 workspace 管理员开启 Managed MCP Servers preview）：URL `https://<workspace-hostname>/api/2.0/mcp/genie/{genie_agent_id}`，OAuth scope `genie`；只读；**不经过 Unity Gateway**（Unity Gateway 的 tracing、MCP grants、policy、guardrail 都不适用）；**不自动带会话历史**，默认每次调用新开会话，需手动传 `conversation_id` 续接；按 Databricks SQL 定价。([来源](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-agent))
- **Genie One MCP server**（`system.ai.genie_one_mcp`，GA）：经 Unity Gateway 调用，URL `https://<workspace-hostname>/ai-gateway/mcp-services/system.ai.genie_one_mcp?o=<workspace-id>`，OAuth scope `ai-gateway`；权限需 `EXECUTE` on `system.ai.genie_one_mcp`（securable type 为 `mcp_service`）+ `USE CATALOG` on `system` + `USE SCHEMA` on `system.ai` + workspace 分配。([来源](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-mcp))
- Genie One MCP 工具：`genie_ask`、`genie_poll_response`、`genie_get_query_result`、`genie_cancel_response`、`view_ask`（MCP Apps 客户端）；另有 Unity Ontology 工具集。([来源](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-mcp))
- 旧 Beta 端点 `https://<workspace-hostname>/api/2.0/mcp/genie` 已弃用，**2026-11-30 停止服务**。([来源](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-mcp))
- 官方提供 Databricks Genie 插件/连接器，用于 ChatGPT、Claude、Grok Bot/Cursor 接入 Genie One MCP。([来源](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-mcp))
- 多 agent 系统：可用 Custom Agents + Genie Agents 搭建（**Public Preview**），官方对新 agent 推荐 Agent Bricks CLI；支持 on-behalf-of-user 授权。([来源](https://learn.microsoft.com/en-us/azure/databricks/agents/custom-agents/model-serving/multi-agent-genie))

### 3.10 嵌入方式

- **iframe 嵌入**：workspace 管理员必须先在 Genie access management 设置中配置允许的嵌入面；agent 作者需至少 CAN MANAGE，在 Share 对话框生成 iframe 代码；终端用户必须对 agent 及其底层数据有明确访问权，未登录 Azure Databricks 的用户会被提示认证；嵌入用户可发 prompt 但不能编辑 agent 配置。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/embed))
- 为完整功能（复制 CSV、复制会话链接）需在 iframe 上加 `allow="clipboard-write"`。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/embed))
- 管理员嵌入策略三档（同时作用于仪表板与 Genie Agent）：Allow（任意域）、Allow approved domains（仅白名单域）、Deny（禁止）。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/admin/embed))
- 仪表板自带的 Ask Genie 按钮仅在 basic embedding 下可用，外部嵌入场景需改用 Genie Conversation API。([来源](https://learn.microsoft.com/en-us/azure/databricks/dashboards/genie-spaces))
- 无 Databricks 账号的终端用户（如应用的客户）可由应用通过服务主体 + OAuth custom identity claim 查询 agent，再用 ABAC 策略只返回各终端用户的行。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- OpenSharing 可把 Genie Agent 分享给组织外用户。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))

---

## 4. Genie Code

### 4.1 面向谁

- 面向开发者与技术从业者（developers and technical practitioners），运行在 Azure Databricks workspace 内。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/))
- 面向数据分析师/业务用户的 Genie One 与面向数据团队的 Genie Agents 是另外两个产品；Genie Code 是「AI coding and data assistant」。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/))

### 4.2 能做什么

- 生成并运行代码、构建 pipeline 与 AI/BI 仪表板、调试错误、直接使用 Unity Catalog 的表/列/血缘。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/))
- 覆盖的产品面（官方表格）：notebook 中的数据科学与 ML、Lakeflow 中的 pipeline 开发、文档处理（解析/分类/抽取非结构化文档）、仪表板中的数据分析、MLflow 中的可观测性与评估、Genie Migrate 的代码迁移。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/features-capabilities))
- 内置代码辅助能力：聊天（带 Databricks 文档引用）、内联建议与自动补全、Quick fix、Diagnose error、`/slash` 命令、命令快捷键、自然语言过滤数据、Unity Ontology 检索（用于写更准确的 SQL）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/features-capabilities))
- 更多用法：定时任务（结果可发邮件/Slack/Teams）、示例数据探索、聊天分支与编辑（`/btw`、fork）、公共 Web 搜索（带引用）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/features-capabilities))
- 自主 agent 行为：规划方案、检索相关上下文、运行代码、利用 cell 输出改进结果、自动修错。默认由一个 AI 分类器批准执行你请求所需的工具动作，并设计为阻止超出请求范围的动作。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/))
- 数据科学场景：可在 notebook 与 SQL Editor 中自动化多步数据科学工作流；可用 `@table_name` 引用表。([来源](https://learn.microsoft.com/en-us/azure/databricks/notebooks/ds-agent))
- 数据工程场景：在 Lakeflow Pipelines Editor 中端到端规划并生成 pipeline，或加速已有 pipeline；可用工具搜索表、编辑 SQL/Python 源文件、运行 pipeline 更新、读取 pipeline 数据集。([来源](https://learn.microsoft.com/en-us/azure/databricks/ldp/de-agent))
- 仪表板场景：规划方案、检索资产、创建可视化、配置多页布局、应用过滤器、自动修错；可读取 Unity Catalog metric view 上声明的关系（Beta）并加入仪表板。([来源](https://learn.microsoft.com/en-us/azure/databricks/dashboards/manage/dashboard-agent))
- 也用于 Genie Agent 的创建与调试：创建 agent 时 Genie Code 自动启动并建议上下文；回答出错时用 Genie Code 诊断并修改 agent 上下文；benchmark 跑完后用 Genie Code 整体分析并建议上下文改进。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))

### 4.3 与仓库和 Unity Catalog 的交互

- Genie Code 受你的 Unity Catalog 权限治理，只能访问你有权限的数据、执行你有权限的操作；通过 RBAC assume role 时使用角色权限，角色拥有你创建的聊天与资产。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/))
- 使用 Unity Catalog 元数据（表、列、描述、公司常用数据资产）提供个性化响应。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/features-capabilities))
- 发送给模型的内容：prompt、相关上下文（含表名与列名、描述、正在处理的代码），均在你的 Unity Catalog 权限内；**开启 partner-powered AI features 时还会发送表的数据样本与 cell 输出**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/))
- 上下文来源：当前 notebook cell 或 SQL editor tab 的代码/查询、表与列名及描述、之前的 prompt、收藏与活跃的表；diagnose error 还会用错误输出的 stack trace。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/tips))
- **自动发现并读取 workspace 中的 `AGENTS.md` 与 `CLAUDE.md`**：打开 notebook 或文件时沿目录树向上查找并把找到的指令文件注入上下文，无需配置。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/instructions))
- 指令体系：user instructions（`.assistant_instructions.md`，位于 `/Users/<username>`）与 workspace instructions（`Workspace/.assistant_workspace_instructions.md`，仅 workspace 管理员可增改）；一般优先 workspace 指令；指令文件上限 **20,000 字符**；指令适用于所有响应，**但 Quick Fix 与 Autocomplete 不考虑指令**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/instructions))
- 附件：支持 `.png`、`.jpg`、`.jpeg`、`.gif`、`.webp`、`.pdf`、`.csv`、`.xlsx`、`.xls`、`.json`、`.jsonl`；默认只在当前聊天使用、不保存到 workspace 文件系统。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/navigate-genie-code))
- 工具审批：Ask first（每次审批）或 Auto-approve（默认，LLM judge 在每次需审批的工具调用前评估风险，安全则运行、风险则阻止）。**官方明确 Auto-approve 是生产力功能而非安全边界**，judge 是 best-effort 启发式，可能批准不安全动作或阻止安全动作；不得依赖它强制安全、合规或访问控制。创建/编辑集群、发布仪表板、MCP server 要求审批的工具调用等在 Auto-approve 下仍会询问。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/navigate-genie-code))
- 模型与 effort：可选 Auto（默认，优先质量）、Cost optimized，或指定具体模型与推理 effort；可选模型取决于 workspace，不可用模型显示为禁用；会话中切换模型可能影响 prompt cache 并增加下一条消息成本。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/navigate-genie-code))
- 分享聊天：可分享给用户、组或服务主体（Can View 权限）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/navigate-genie-code))

### 4.4 限制

- 生成的代码面向 Databricks 计算环境优化，**不是通用编程助手**；在能由 Databricks 文档、Unity Catalog 与 workspace 内用户代码回答的问题上表现最好。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/features-capabilities))
- 官方建议：**始终在运行前审阅 Genie Code 生成的任何代码**，因为它有时会出错。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/features-capabilities))
- 指令文件 20,000 字符上限，超出部分不使用；Quick Fix 与 Autocomplete 不应用指令。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/instructions))
- Genie Code 不会基于指令主动去取额外信息，关键细节需直接写进指令。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/instructions))
- 关闭 partner-powered AI features 后，**Genie Code 的 agentic 能力不可用**（仍可用非 agentic 能力，改用 Azure Databricks 托管模型）。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/partner-powered))
- 存在公平使用限制（fair usage limits）以防滥用，但不影响大多数用户。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/))
- **Genie Code CLI 的限制**：仅支持 OAuth U2M（不支持 M2M 与 PAT）；不支持 SSH tunnel 会话；只从本地文件夹加载 skills（不加载 workspace 或 Unity Catalog 中的 skills/指令）；用 access token 连接 Azure Databricks 上的 MCP server 时 token 过期后调用会 401，需重启并更新环境变量。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/genie-code-cli))
- Genie Code CLI 与 workspace 内的 Genie Code 是**独立体验**，各有自己的工具/skills/指令，暂不共享，且尚未包含 workspace UI 的全部能力。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/genie-code-cli))
- 官方文档中**未给出** Genie Code 的上下文窗口大小、token 上限、并发上限等具体数值（除 20,000 字符指令上限外）。

---

## 5. 安全与治理

### 5.1 权限继承（Unity Catalog、row filter、column mask）

- Genie Agent 用两套独立凭证：计算用作者嵌入的 warehouse 凭证；数据访问由 Unity Catalog **以终端用户自身身份**评估，每条查询在 query history 与 agent 监控页归属终端用户。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 因此 Unity Catalog 中定义的 **row filter 与 column mask 自动按用户生效**；row filter 会让只涉及被过滤行的问题返回空结果，column mask 返回掩码函数产生的值。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 挂载源所需权限（官方表格）：
  - 表与视图（含 metric view）：对每个挂载的表/视图都要 `SELECT`；缺任何一个则**用户无法向 agent 发送消息**（即使问题只涉及部分表）。
  - Volumes：`READ VOLUME`；缺失则 agent 跳过该 volume。
  - MCP 连接：`EXECUTE` on the MCP + 父 catalog 的 `USE CATALOG` + 父 schema 的 `USE SCHEMA` + 在被连接工具中的账号；缺失则跳过。
  - Subagents：至少 CAN VIEW；缺失则跳过。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- RBAC：用户 assume role 时，Unity Catalog 按角色而非用户检查数据访问；角色需具备挂载源所需权限，并拥有用户以该角色发起的会话。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- Genie Agent ACL 层级：CAN MANAGE / CAN EDIT / CAN RUN / CAN VIEW；创建者自动拥有 CAN MANAGE。新 agent 默认保存在用户文件夹并继承所在文件夹权限。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- 使用 agent 需具备：Consumer access 或 Databricks SQL workspace entitlement；至少 CAN VIEW/CAN RUN 的 agent 权限；对所有挂载表/视图的 `SELECT`。仅 consumer access 的用户在使用基于 HTTP connection 的 Unity Catalog 函数或 `vector_search()` 时还需要 Workspace access entitlement。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- **创建/编辑 agent 需要**：Databricks SQL workspace entitlement（仅 consumer access 的用户不能创建）；至少一个 pro 或 serverless SQL warehouse 的 CAN USE；对所有挂载表/视图的 `SELECT`；至少 CAN EDIT。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- Genie One 无独立数据权限体系，直接执行 Unity Catalog 权限、workspace 资产权限与外部源权限；查询以用户身份运行，Unity Catalog 权限、row filter、column mask、catalog-workspace binding 同样生效；workspace 级 Genie One 支持 RBAC，账号级不支持。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/admin-guide))
- 发送给模型的数据也遵守 Unity Catalog 权限：用户无权访问的数据不会发给模型。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- Unity Ontology 的 snippet 受源资产权限约束；用户只能看到由其有权访问的资产派生的 snippet。([来源](https://learn.microsoft.com/en-us/azure/databricks/unity-ontology/))

### 5.2 数据不出域 / 数据驻留

- Databricks AI assistive features 是 **Designated Services**，遵守数据驻留边界；使用 Databricks Geos 管理处理客户内容时的数据驻留。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- 流量路由取决于区域与是否启用 cross-Geo processing。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- 各 Geo 可用性（Designated Services 表格，列含 United States / Canada / Brazil / Mexico / Asia Pacific / Japan / South Korea / Australia / EU Data boundary / United Kingdom / UAE / Qatar / India / South Africa）：
  - Genie Code agentic capabilities（Azure AI Services and Anthropic on Databricks）：美国与 EU Data boundary 为 Available，其余多为 Available*（需启用 cross-Geo processing）。
  - Genie Agents chat mode（Azure AI Services）：美国、加拿大、巴西、EU Data boundary、英国、日本、韩国、澳大利亚等为 Available，部分为 Available*。
  - Genie Agents Agent mode（Anthropic on Databricks）与 Chat in Genie One（Anthropic on Databricks）：美国与 EU Data boundary 为 Available，其余多为 Available*。([来源](https://learn.microsoft.com/en-us/azure/databricks/resources/designated-services))
  - `*` 表示仅在 workspace 上启用 cross-Geo processing 后可用。([来源](https://learn.microsoft.com/en-us/azure/databricks/resources/designated-services))
- Flash：US 与 EU workspace 为 in-Geo 可用；其他 workspace 仅在启用 cross-Geo processing 后可用。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- Genie Code CLI 在 Genie pay-as-you-go 计费不可用的区域不可用：Azure West Central US、Qatar Central、AWS Asia Pacific (Jakarta) 以及政府区域。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/genie-code-cli))
- Genie Code CLI 在澳大利亚的 workspace 若关闭 cross-Geo processing，可用模型更少、上下文窗口更小。([来源](https://learn.microsoft.com/en-us/azure/databricks/resources/designated-services))
- 账号级 Genie One：Databricks 生成的元数据（资产标识、用量信号、审计事件）**可能在美国处理**；客户数据与元数据存储在 workspace 所在区域，但按 Geo 设置处理（关闭 cross-Geo 则在同 Geo 处理，否则可跨 Geo）。若政策不允许元数据发往美国服务，可关闭账号级 Genie One。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/enable-genie-one))
- 账号级 Genie One 会自动在账号中预配一个名为 `databricks-system-workspace` 的托管 workspace；不聚合或处理启用 compliance security profile 的 workspace 的数据。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/enable-genie-one))
- 账号级 Genie One 支持前端 Private Link（Beta）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/enable-genie-one))
- 传输与静态加密：Databricks 与模型伙伴之间的流量用行业标准 TLS 加密传输；Azure Databricks workspace 内存储的数据为 AES-256 加密。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))

### 5.3 模型训练 / 数据留存政策

- Databricks **不会**使用提交到这些功能或由其输出的数据、prompt、响应来训练 Databricks 向第三方提供的生成式基础模型。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- 模型伙伴**不保留**你通过这些功能提交的数据，即使是滥用监控也不保留；partner-powered AI assistive features 使用模型伙伴的 **zero data retention 端点**。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- 通过 Databricks 使用伙伴模型时，伙伴模型提供商不存储 prompt 或响应。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- 存储位置：Genie Agent 响应与已批准的 AI 生成注释存放在 Databricks 控制平面数据库（AES-256 加密）；Genie Code 聊天历史与其他 notebook 内容存放在同一位置；Genie One 聊天会话存放在 Databricks 控制平面数据库（AES-256 加密）。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- 谁能看聊天历史：用户可看自己的 Genie Code 聊天；管理员有直接链接时可看；分享后接收者可看。Genie Agent 管理者可看其他用户的消息，但**看不到其查询结果**（遵循会话分享设置）。Genie One 聊天可只读分享给账号内任何人。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- 会话分享三档：Private、Reviewable by agent managers（新会话默认）、All account users。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 上传文件无固定保留期、无可配置生命周期策略，直到被移除或会话被删除。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/chat))

### 5.4 各功能发送给模型的数据（官方逐项列举）

- **Genie Code**：当前 notebook cell 或 SQL editor tab 的代码与查询、表名与列名及描述、之前的问题、收藏的表；开启 partner-powered AI features 后作为 agent 还可分析 cell 输出并读取表的数据样本。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- **Genie Agents**：自然语言 prompt、表名与描述、相关值、general instructions、示例 SQL 查询、SQL 函数。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- **Genie One**：自然语言问题与相关元数据（表名与列名、描述、样本值）；通过路由到 Genie Agents 与搜索你有权访问的数据资产作答；连接外部源（Google Drive、Microsoft 365、Slack 等）时还会发送这些源的内容。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- **Unity Ontology**：模型化知识（Unity Catalog 语义，如 metric view 与 domain）+ Genie 自动从现有资产与使用中构建维护的 learned knowledge；抽取的 ontology snippet 遵守源资产权限；learned knowledge 的来源包括 metric view、仪表板、SQL 查询与 Genie Agents。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))

### 5.5 审计

- Genie Agent 事件记录在 workspace 级，服务名 `aibiGenie`；**该服务无法通过 Azure diagnostic settings 获取，需启用 audit log system table**。动作包括 `createSpace`、`getSpace`、`listSpaces`、`updateSpace`（含 title、description、warehouse_id、table_identifiers、run_as_type）、`trashSpace`、`cloneSpace`、`addDataSources`、`removeDataSources`、`updateGenieColumnConfigs`、`createFile`、`deleteFile`、`genieGetSpace`、`createGenieAgent`、`getGenieAgent` 等。([来源](https://learn.microsoft.com/en-us/azure/databricks/admin/account-settings/audit-logs))
- Genie One 聊天事件服务名为 `genieChat`（workspace 级），另有账号级 `genieChat` 事件；动作包括 `createGenieChatResponse`、`cancelGenieChatConversation`、`deleteGenieChatConversation`、`deleteGenieChatWorkspaceData`（管理员删除某 workspace 关联的全部 Genie One 聊天数据）、`getGenieChatConversationQueryResult`、MCP 工具调用（每次调用一条事件）、代码执行沙箱事件、反馈事件等。([来源](https://learn.microsoft.com/en-us/azure/databricks/admin/account-settings/audit-logs))
- Genie Code 定时任务事件服务名为 `scheduledInsights`。([来源](https://learn.microsoft.com/en-us/azure/databricks/admin/account-settings/audit-logs))
- 账号级开启/关闭 partner-powered AI features 会作为账号事件记录在审计日志中。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/partner-powered))
- **统一 trace 表（Genie Agent tracing，Beta）**：把 Genie Agent 的每一轮（谁问、哪个 agent 答、prompt、响应、结果、耗时，以及执行 SQL、调用 MCP 工具等动作及其参数与结果）以 OpenTelemetry span 写入 Unity Gateway unified trace table；覆盖 Chat mode 与 Agent mode、workspace 与 API。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-gateway/genie-agent-traces))
  - 启用要求：账号启用 Unity Gateway；账号管理员开启 Enhanced Unity Gateway beta；metastore 管理员为该 metastore 设置 unified trace table；workspace 管理员开启 Genie Agents Tracing preview。任一条件缺失则不写入。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-gateway/genie-agent-traces))
  - **重要风险提示**：trace 含用户 prompt 全文、agent 响应、生成的 SQL、查询结果与被追踪工具调用的输出；**任何对 trace 表有 `SELECT` 的人都能读到这些内容，包括他们在 Genie Agent 或源表中无权打开的数据**；写入后只有 trace 表权限可控；metastore 管理员可给自己授权。官方建议只把 `SELECT` 授予允许查看该 workspace 全部 Genie Agent 会话的人，并在开启前设置保留策略。删除 Genie One 会话不会删除其 trace。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-gateway/genie-agent-traces)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/admin-guide))
  - 开启后只导出新轮次，**不回填**历史。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-gateway/genie-agent-traces))

### 5.6 管理员控制项

- **Partner-powered AI features**（默认对所有 workspace 开启，含启用 CSP 的 workspace）：可在账号级或 workspace 级关闭；账号管理员可用 Enforce 设置阻止 workspace 覆盖。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/partner-powered))
- 各功能在开启/关闭该设置时的托管方（官方表格）：
  - Genie Code Autocomplete：Azure Databricks / Azure Databricks（两种情况都用 Databricks 托管模型）。
  - Genie Code agentic capabilities：Azure OpenAI service 或 Databricks, Inc.-hosted Models / **关闭后不可用**。
  - Genie Code non-agentic：Azure OpenAI service 或 Databricks, Inc.-hosted Models / 非 CSP workspace 用 Azure Databricks；CSP workspace 仅在 HIPAA 合规标准下可用。
  - Genie Agents Chat mode：Azure OpenAI service 或 Databricks, Inc.-hosted Models / **关闭后不可用**。
  - Genie Agents Agent mode：Databricks, Inc.-hosted Models / **关闭后不可用**。
  - Genie One：Azure OpenAI service 或 Databricks, Inc.-hosted Models / **关闭后 Genie One 的 chat 不可用**（仍可访问 Genie One 并与数据资产交互）。
  - Genie App Builder：关闭后不可用。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/partner-powered))
- 关闭 partner-powered AI features 后，具备 Databricks SQL entitlement 的用户仍能看到侧栏的 Genie Agents 图标，但无法访问任何 Genie Agent。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- 账号管理员可在账号控制台 Settings > Feature enablement 中开关 Genie（账号级 Genie One 的总开关，不影响 workspace 级）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/enable-genie-one))
- 管理员控制项还包括：Genie One workspace instructions（应用于该 workspace 每个聊天会话的自定义指令）、Genie One 首页定制（品牌色、logo、Markdown 欢迎语、置顶内容）、MCP 连接器访问与工具范围、移动应用管理、嵌入面白名单、Web search 开关（Previews 页）、各类 Tracing preview 开关。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/admin-guide)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/chat)、[来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/admin/embed))
- 预算与成本控制：账号管理员可创建 Genie 预算（Unity Gateway 资源类型 + `databricks-product: genie` 资源标签），支持共享阈值（仅月度，最多 4 个）与按用户阈值/覆盖（可为日、月或两者；最多 100 个 per-user override），阈值动作可选发邮件、触发 webhook、阻止用量；账号最多 1,000 个预算。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/budgets))
- 合规：可在启用 compliance security profile 的情况下对处理受监管数据（PHI、PCI、IRAP、FedRAMP）的表使用 AI assistive features，需在 CSP 配置中加入相应合规标准。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))

### 5.7 代码执行与只读性

- Genie Agents 对客户数据是**只读访问**，只能生成并运行只读 SQL 查询。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- Genie One chat 同样只读，只对你有权访问的数据生成并运行只读 SQL。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- Genie Code 可以在 notebook 与 SQL editor 中运行代码；默认 Auto-approve。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- 使用 Azure OpenAI 时还会使用 Azure OpenAI content filtering；使用 Anthropic 模型时依赖 Anthropic 内置安全机制与额外加固；Databricks 已用数千次模拟用户交互做评估。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))

---

## 6. 质量保障

### 6.1 Benchmarks 机制

- 每个 Genie Agent 最多 **500 条 benchmark 问题**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- Benchmark 问题**以新会话运行**，不带线程对话上下文；每个问题作为新查询处理，使用 agent 中定义的指令（含示例 SQL 与 SQL 函数）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- 两种运行模式：Chat mode；Agent mode（**默认**）。模式在运行 benchmark 时选择（右上角 toggle），对该次运行的所有问题生效。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- 定义正确答案的两种方式（可只用其一或两者都用）：
  - **Evaluation note**：给 LLM judge 的自然语言判据（应使用哪些表/列、必须应用的计算、最终答案格式、可接受的差异）。
  - **SQL Answer**：结果集即正确答案的 SQL 查询，judge 用该查询及其结果作参照；可自己写（含 Unity Catalog SQL 函数），也可点 Generate SQL 让 Genie 生成后审阅。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- 至少 CAN EDIT 权限的用户可随时运行评测；可运行全部或选中问题，也可重跑上次结果中的选中问题；运行期间可离开页面。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))

### 6.2 评分方式（LLM judge）

- 两种模式下都由 **LLM judge** 审阅整个响应并评为 **Good 或 Bad**；审阅范围包括 Genie 运行的每条 SQL 及其结果、从 volume 检索到的任何文件、其他工具调用，以及用户最终看到的答案。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- judge 判断响应是否正确且完整地回答了 benchmark 问题；对照 evaluation note 的判据，并把 SQL Answer 及其结果作为正确答案示例。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- 若问题既无 evaluation note 也无 SQL Answer，judge 只依据问题本身评分；官方建议至少加其一以获得更可靠的评分。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- judge 按语义评分：默认接受不改变答案的差异（列名/别名、列或行顺序、列数据类型、小的舍入差异）；可在 evaluation note 中写明更严或更宽（如 “Extra columns are acceptable” 或 “The answer must use the `orders_fact` table”）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- 每条结果 judge 都用自然语言解释评分理由（Judge analysis）；人工可覆盖 judge 的评分（标为 Good 或 Bad）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- **评测结果中的响应内容只保留一周**，一周后不再可见；生成的 SQL 语句与示例 SQL 语句保留。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- 可用 “Update ground truth” 把 Genie 生成的 SQL 存为该问题的 SQL Answer。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- 可用 Genie Code 分析整次 benchmark 运行，找出差距并建议指令与上下文改进。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))

### 6.3 准确率相关说明

- Evaluations 标签页按次列出评测：评测名称（时间戳）、执行状态（completed / paused / unsuccessful）、**Accuracy（跨所有 benchmark 问题的数值准确率）**、创建者。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- **Agent Overview** 把 agent 分三个阶段：
  - Prepare context：除数据外无上下文。
  - Evaluation：需要**至少 5 条 benchmark 问题**，且**最近一次全量 benchmark 运行至少答对 80%**。
  - Ready：通过两项 benchmark 检查，可分享。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- 官方对准确性的总体表述：AI 模型会出错、误解意图、产生幻觉或给出错误答案；Databricks 已基于预期用例与模拟用户输入对所有 AI assistive features 做大量测试，但 AI 是新兴技术，可能给出不准确或不恰当的响应。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust))
- **非确定性**：与其他 LLM 一样，Genie 可能表现出非确定性行为，同一 prompt 多次提交可能得到不同输出；提供示例 SQL 可帮助提高一致性。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- **反馈不会自动改变 agent 行为**：「Your Genie Agent's behavior does not change based on user feedback alone」；反馈只用于识别改进机会。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 官方建议的策展优先级：**优先 SQL 表达式与示例 SQL，文本指令作为最后手段**；结构化 SQL 定义比自然语言更可靠、更可维护。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/best-practices))
- 官方建议起点规模：表越少越好，**建议 5 张及以下**（硬上限 50 张表/视图/metric view）；超过 50 张时先预 join 成视图或 metric view。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/best-practices))
- API 文档建议：至少 5 条经过测试的示例 SQL 查询、至少 5 条基于预期用户问题的 benchmark。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api))
- Databricks 官方博客的内部基准（**厂商自测，非第三方**）：28 道真实企业数据分析题，Genie 首次尝试正确率 84.5%，最强通用编码 agent 为 52.4%，最弱为 25%；Genie 速度约为最强编码 agent 的 2 倍。来源标注为 “internal Databricks benchmark — 28-question real-world data-analysis suite, June 2026. Competing coding agents are anonymized.”([来源](https://www.databricks.com/blog/introducing-genie-one-genie-ontology-and-genie-agents))
- 官方文档**未给出**任何关于 Genie 准确率的通用承诺值或 SLA（除 Agent Overview 的 80% benchmark 门槛这一内部就绪判据外）。

### 6.4 官方文档中列出的已知限制

**Genie Agents 通用**
- 上限：50 张表/视图/metric view；100 条 instruction；200 条 knowledge store snippet；500 条 benchmark；200,000 会话 / 每会话 10,000 消息；120 个 entity matching 列 × 1,024 值 × 127 字符；10 个 MCP 连接；50 个子 agent、5 层嵌套、20 次子 agent 运行。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools))
- 超时：SQL 5 分钟、消息 30 分钟。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/troubleshooting))
- **Token 上限**：接近上限会出现警告；Genie 用上下文过滤优先保留最相关 token，警告出现时质量可能下降；**超过上限后无法再在该 agent 中发送或接收消息**。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/troubleshooting))
- Chat mode 不能分析非结构化文件、不能用 MCP 连接器或子 agent、不能多步拆解。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- Chat mode 不解释查询结果、不给建议。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- CSV 下载约 1 GB 上限；启用存储防火墙时 5,000 行上限。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 查询结果保留 30 天；benchmark 响应结果保留 1 周。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- 已知问题类型（官方故障排查页）：误解业务黑话、用错表/列、过滤值错误（缺 prompt matching）、join 错误（UC 未定义外键）、foreign table 列注释不同步、指标计算错误、时间/时区推断错误、忽略指令、长查询导致响应慢或超时。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/troubleshooting))
- Prompt matching 的排除规则对视图与 dynamic view 不生效，需手动关闭 format assistance 与 entity matching。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- 仪表板链接的 Genie Agent 不会继承仪表板过滤器（仅 Databricks 自动随仪表板创建的 agent 会应用过滤上下文）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/best-practices))
- 随仪表板自动创建的 Genie Agent 不出现在文件浏览器或 Genie 列表页，也不能作为子 agent。([来源](https://learn.microsoft.com/en-us/azure/databricks/dashboards/genie-spaces)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- 仪表板 Ask Genie 的重要提示：观众提问时答案来自**完整数据集查询结果**；若数据集查询包含敏感列或行，即使可视化中未显示，这些数据也会对 Genie 可用。([来源](https://learn.microsoft.com/en-us/azure/databricks/dashboards/genie-spaces))
- 某些区域需启用 cross-Geo processing 才能使用 Genie。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/troubleshooting))
- 作者离职导致嵌入凭证失效。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/troubleshooting))
- Genie Agent MCP server：只读、不自动带会话历史、不经 Unity Gateway。([来源](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-agent))
- Genie Agent 文件上传：PDF 仅 UI 可用、不支持 API 上传。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/file-upload))

**Genie One**
- 拥有大量 Genie Agent 的 workspace 路由准确率可能下降。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/chat))
- 移动端不支持文件上传。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/chat))
- 跨 workspace chat 限制：不支持跨 metastore 与跨区域查询；绑定到特定 workspace 的 catalog 不可访问；执行查询的 workspace 关闭结果下载时无法保存/下载结果；Genie One MCP server 不支持跨 workspace chat；启用 compliance security profile 的 workspace 被排除。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/enable-genie-one))
- 账号级 Genie One 不支持 RBAC。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/admin-guide))
- Genie One API：单问题 25,000 字节上限、不支持图片/文件/多消息、单会话单 active response、workspace 级限流。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))
- 外部连接仅在 Unity Gateway 支持的区域可用。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/external-sources))
- Genie One 只支持 MCP Apps 规范的子集（App 不能向会话发消息或更新模型上下文）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/external-sources))
- Genie One MCP 的 `genie_ask` / `genie_poll_response` 返回截断的查询结果以保护模型上下文窗口；需要完整结果时用 `genie_get_query_result`，超大结果仍受大小限制会被截断。([来源](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-mcp))
- Artifacts 存储数据快照，**任何能查看 artifact 的人都能看到该数据，即使其无权访问源表**。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))

**Genie Code / Genie 预算**
- 预算不能取消用户的免费月度用量；service principal 无免费额度、全部计费；预算只跟踪 LLM 用量，运行查询的计算（如 SQL warehouse）单独计费、不计入 Genie 预算；阻止用量为近似执行，实际花费可能高于或低于阈值；进行中的 Genie 请求不会被中断；`system.billing.usage` 是实际计费用量的唯一可信来源。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/budgets))

---

## 7. 状态、区域与计费

### 7.1 GA / Preview / Beta 状态

| 产品/能力 | 状态 | 来源 |
|---|---|---|
| Genie Agents（原 Genie Spaces）基础能力 | GA（2024-12-19，preview 开关已移除） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2024) |
| Genie One | GA（2026-01-20） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| Genie Code（含 Genie Code CLI） | 官方博客称已 GA（2026-06-16）；Learn 文档未给出独立的 GA 声明 | [链接](https://www.databricks.com/blog/introducing-genie-one-genie-ontology-and-genie-agents) |
| Agent mode（原 Research Agent） | GA（2026-07-02） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| Flash（Agent mode 选项） | GA（2026-12-11） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| Genie Agents API（`/api/2.0/genie/agents`） | GA（2026-12-18 发布说明） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026)、[链接](https://docs.databricks.com/api/genie-agents/v1/create-genie-agent) |
| Chat mode Conversation API（start-conversation / send message / get query result） | GA | [链接](https://docs.databricks.com/api/genie/v1/genie-start-conversation)、[链接](https://docs.databricks.com/api/genie/v1/genie-create-conversation-message) |
| Genie spaces 管理 API（create/list/get/update space） | GA | [链接](https://docs.databricks.com/api/genie/v1/create-space) |
| Benchmark eval run API | Beta | [链接](https://docs.databricks.com/api/genie/v1/genie-create-eval-run) |
| Agent mode API 的 `execution_mode`（STANDARD/FLASH）字段 | stage: beta | [链接](https://docs.databricks.com/api/genie/v1/agent-mode-create-response) |
| Conversation API 的 `thoughts` 字段 | Public Preview | [链接](https://docs.databricks.com/api/genie/v1/genie-create-conversation-message) |
| Genie One API | Beta（需 workspace 管理员开启 preview） | [链接](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api) |
| Genie Agent MCP server | Public Preview | [链接](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-agent) |
| Genie One MCP server（`system.ai.genie_one_mcp`） | GA（旧 Beta 端点 2026-11-30 EOL） | [链接](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-mcp) |
| Subagents（子 agent） | Beta（需管理员开启 preview） | [链接](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts) |
| Inspect（SQL 复核） | Public Preview | [链接](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts) |
| Analyze files in volumes | GA（2026-12-04） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| MCP tools in Genie Agents | GA（2026-11） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| File upload（Genie One 与 Genie Agents） | GA（2026-10） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| Genie for Industries | GA（2026-12-10） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| Genie Agent tracing / Genie Code 与 Genie One tracing（unified trace table） | Beta | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-gateway/genie-agent-traces)、[链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| Genie App Builder | Beta（博客称 private preview；Beta 期间不收费） | [链接](https://learn.microsoft.com/en-us/azure/databricks/dev-tools/databricks-apps/genie-app-builder)、[链接](https://www.databricks.com/blog/introducing-genie-one-genie-ontology-and-genie-agents) |
| Genie ZeroOps | Beta（需管理员开启 preview） | [链接](https://learn.microsoft.com/en-us/azure/databricks/zeroops/) |
| Genie One Artifacts / Slides | Beta | [链接](https://learn.microsoft.com/en-us/azure/databricks/genie-one/artifacts) |
| Code execution in Genie One | Beta | [链接](https://learn.microsoft.com/en-us/azure/databricks/genie-one/chat) |
| Genie One Chrome 扩展 | Beta | [链接](https://learn.microsoft.com/en-us/azure/databricks/genie-one/) |
| Genie One 桌面应用（macOS 与 Windows） | GA | [链接](https://learn.microsoft.com/en-us/azure/databricks/genie-one/desktop) |
| Genie 移动应用推送通知（iOS/Android） | Public Preview | [链接](https://learn.microsoft.com/en-us/azure/databricks/genie-one/mobile) |
| Genie One 语音输入 | GA（仅 US 与 EU 区域） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| Genie One memory | GA（2026-09） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| Account-only user access to Genie One | GA（2026-11） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| 多 agent 系统中的 Genie（Model Serving） | Public Preview | [链接](https://learn.microsoft.com/en-us/azure/databricks/agents/custom-agents/model-serving/multi-agent-genie) |
| Databricks 提供的 MCP 连接器（Genie One 与 Genie Code） | GA（2026-09） | [链接](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026) |
| Glean 连接器 | Beta | [链接](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools) |
| Power BI / Tableau Cloud 连接器（Genie Code） | Public Preview | [链接](https://learn.microsoft.com/en-us/azure/databricks/genie-code/mcp) |

发布说明页面注明：发布是分阶段的，账号可能在首次发布日后一周或更久才更新。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/))

### 7.2 区域

- Genie 属 Designated Services，使用 Databricks Geos 管理数据驻留；部分区域必须由账号管理员启用 cross-Geo processing 才能使用。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/troubleshooting))
- 逐 Geo 可用性见第 5.2 节表格；Genie Agents 于 2026-02-02 在日本与韩国 Azure Geographies 变为 in-Geo 可用（不再需要 cross-Geo processing）。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
- Partner-powered AI features 于 2026-02-04 在加拿大、巴西、英国 Azure Geographies 支持在关闭 cross-Geo processing 时使用同 Geo 托管的模型。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
- Genie App Builder 支持区域（Azure）：`australiaeast`、`brazilsouth`、`canadacentral`、`centralindia`、`centralus`、`eastus`、`eastus2`、`francecentral`、`germanywestcentral`、`japaneast`、`northcentralus`、`northeurope`、`southcentralus`、`southeastasia`、`uksouth`、`westeurope`、`westus`、`westus2`；不支持 Azure China 区域。([来源](https://learn.microsoft.com/en-us/azure/databricks/dev-tools/databricks-apps/genie-app-builder))
- Genie Code CLI 不可用区域见第 5.2 节。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/genie-code-cli))
- Genie One Web search 的合格 Geo 为美国与欧盟 Azure Geographies。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/chat))
- Genie One 语音输入仅 US 与 EU 区域可用。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))

### 7.3 计费

- **模式**：Genie Code（含 Genie Code CLI）采用 pay-as-you-go，每用户每月有免费 LLM 用量额度，超出部分按底层 LLM 用量以 DBU 计费；免费额度只适用于具名用户，不适用于服务主体。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/budgets))
- **免费额度**：每位用户每月 **150 DBU** 的免费用量（覆盖 Genie One、Genie Agents、Genie Code），150 DBU 在 US East 约合 **$10.50**，美元等值随区域变化。UI 与 API 共用同一个 150 DBU 池，不是各 150。([来源](https://www.databricks.com/product/pricing/genie))
- **服务主体**：不享受免费额度，全部 LLM 用量计费；自 2026-09-24 起按标准 Genie pay-as-you-go 定价计费。([来源](https://www.databricks.com/product/pricing/genie)、[来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
- **无席位费**：Genie 无按席位或按用户的费用，按实际 LLM 用量计费。([来源](https://www.databricks.com/product/pricing/genie))
- **计算单独计费**：150 DBU 免费额度只覆盖 Genie 的 LLM 用量；运行 Genie 的查询与仪表板还会使用计算（如 SQL warehouse），照常单独计费。([来源](https://www.databricks.com/product/pricing/genie))
- **账单 SKU**：该服务用量在账单中归入 **Serverless Real-time Inference SKU**。([来源](https://www.databricks.com/product/pricing/genie))
- **指定模型的定价**：预定义模式（如 Auto）使用上述 DBU 价格并享 150 DBU 免费额度；选定具体模型时按该模型 list price 的 **1.2 倍**计费（input、output、cache-read、cache-write token），且**不享受 150 DBU 免费额度**。选定的模型运行主对话、其子 agent 以及它调用的任何 Genie Agent；Genie 会为摘要等旁路任务挑选更便宜更快的模型，这些也按选定模型用量（更便宜模型 list price 的 1.2 倍）计费。([来源](https://www.databricks.com/product/pricing/genie))
- **Azure 上可选模型**：开启 Partner Powered AI（默认）时可选 OpenAI 与 Anthropic 模型；其他模型（Gemini、Grok、开源模型）需要 Azure Databricks Integration Services (ADI)；两条路径价格相同。([来源](https://www.databricks.com/product/pricing/genie))
- **工具用量**：Genie 使用工具（如 web search）时，工具按 Genie 用量以 DBU 计费，遵循同样规则（含 150 DBU 免费额度与 Genie 预算）。([来源](https://www.databricks.com/product/pricing/genie))
- **促销与免费期**：
  - 2026-07-08 00:00 UTC 起 Genie Agents 改为 pay-as-you-go（含每月 150 DBU 免费 LLM 用量）。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
  - 2026-07-15 起 Genie One 与 Genie Agents 的计费暂停，**用户用量免费至 2027-01-31**；促销仅覆盖用户，不覆盖服务主体；Genie Code 不在促销内。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie/))
  - 2026-08-03 促销延长至 2027-01-31（原定 7-31 结束），促销期间预算控制不生效；Genie Code 每用户每月 150 免费 DBU，超出部分享 25% 促销折扣至 2027-01-31。([来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
  - 2026-12-15 起（on or after），只有使用 Auto、Cost optimized 或 Flash 的请求才计入免费月度额度；使用具体模型的请求不计入；现有 Genie 促销对所有请求继续适用至 2027-01-31。([来源](https://learn.microsoft.com/en-us/azure/databricks/release-notes/whats-coming))
- **用量追踪**：Genie Code 用量通过 Unity Gateway 追踪；Genie Code CLI 用量在 `system.billing.usage` 中以 `usage_metadata.genie.surface = GENIE_CODE_CLI` 标识。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/budgets)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/genie-code-cli))
- **Genie Agent MCP server** 按 Databricks SQL 定价；**Genie One MCP server** 按 Chat in Genie One 定价；**Genie One API** 请求与 Genie One chat 同价。([来源](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-agent)、[来源](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-mcp)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/api))
- **Unity Ontology**：当前策展 ontology snippet 不计费，但 Azure Databricks 可能随时通过通知或更新定价页调整定价。([来源](https://learn.microsoft.com/en-us/azure/databricks/unity-ontology/))
- 官方定价页：<https://www.databricks.com/product/pricing/genie>

---

## 8. 平台依赖

### 8.1 Genie 自身能力 vs 平台提供

**Genie 自身（产品层）能力**
- 自然语言 → SQL 的复合 AI 系统与 Chain-of-Thought 推理。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- knowledge store（agent 级元数据/同义词/join 关系/SQL 表达式/prompt matching）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality))
- instructions、示例 SQL、trusted assets、benchmarks 与 LLM judge、Agent Overview 就绪度判定。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- Chat mode / Agent mode（含 Flash）/ Inspect / 子 agent 编排。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts))
- 结果可视化生成与编辑、摘要生成、建议追问、澄清提问、PDF 报告导出。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie))
- 监控页（Monitor）、Weekly digest、反馈与复核流程、会话分享。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor))
- Genie One 的跨资产路由、文档/artifacts/定时任务、skills、个性化记忆。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/chat))
- Genie Code 的自主 agent 循环、工具审批（Auto-approve / Ask first）、指令/skills/MCP 定制、模型与 effort 选择。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/navigate-genie-code))

**平台提供（Genie 依赖的 Databricks 组件）**
- **Unity Catalog**：数据必须注册到 Unity Catalog；元数据（表/列名与描述、PK/FK）、权限、row filter、column mask、catalog-workspace binding、governed tag（`system.certification_status`）、managed volume（存放上传文件）、SQL 函数（trusted assets）都由 Unity Catalog 提供。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/chat))
- **SQL warehouse**：Genie Agents 必须使用 pro 或 serverless SQL warehouse（官方推荐 serverless 以获得最佳性能）；作者需至少 CAN USE；计算凭证被嵌入 agent。Genie One chat 需要用户对至少一个 SQL warehouse 有 CAN USE（默认 Auto compute 自动选择）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/chat))
- **Unity Gateway（AI Gateway）**：治理 MCP（授权每次工具调用、策略、审计日志写入 system table）、Genie 预算与用量追踪、unified trace table。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie/budgets)、[来源](https://learn.microsoft.com/en-us/azure/databricks/ai-gateway/genie-agent-traces))
- **Unity Ontology / Unity Catalog semantics（metric views、domains、pages、certification）**：为 Genie One 与 Genie Code 提供共享业务上下文。([来源](https://learn.microsoft.com/en-us/azure/databricks/unity-ontology/))
- **Unity Search**：连接外部源（Google Drive、Jira、Confluence 等）供 Genie 检索。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie/))
- **Databricks Apps**：Genie One 可运行 Databricks Apps；Genie App Builder 用 Databricks AppKit 构建并部署到 App Space（隔离的按需 serverless 计算）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/)、[来源](https://learn.microsoft.com/en-us/azure/databricks/dev-tools/databricks-apps/genie-app-builder))
- **Model Serving / Custom Agents / Agent Bricks**：把 Genie Agent 接入多 agent 系统；支持 on-behalf-of-user 授权。([来源](https://learn.microsoft.com/en-us/azure/databricks/agents/custom-agents/model-serving/multi-agent-genie))
- **Foundation Model APIs、`ai_parse_document`、Lakebase**：volume 文件分析的必要依赖（区域可用性要求）。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/volumes))
- **模型托管方**：Azure OpenAI service、Databricks, Inc. 及其子处理者托管的模型（含 Anthropic on Databricks）、Azure Databricks 托管模型；由 partner-powered AI features 开关控制。([来源](https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/partner-powered))
- **Databricks Geos / Designated Services**：数据驻留与 cross-Geo processing。([来源](https://learn.microsoft.com/en-us/azure/databricks/resources/designated-services))
- **OAuth（U2M / M2M）、service principal、personal access token**：API 与 MCP 认证。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api)、[来源](https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-mcp))
- **Databricks SDK、Databricks CLI、Declarative Automation Bundles、Terraform**：调用与 IaC。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/manage-using-api)、[来源](https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026))
- **审计日志 system table、query history、`system.billing.usage`、workspace 文件系统（agent 存放与继承文件夹权限）**：可观测性与治理。([来源](https://learn.microsoft.com/en-us/azure/databricks/admin/account-settings/audit-logs)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie/budgets)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up))
- **AI/BI 仪表板**：发布仪表板默认自带一个 Genie Agent（基于仪表板数据集与可视化自动生成），也可链接已有 agent。([来源](https://learn.microsoft.com/en-us/azure/databricks/dashboards/genie-spaces))
- **Entitlements（Consumer access / Databricks SQL / Workspace access）与 RBAC 角色**：决定谁能创建、使用 Genie。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-one/enable-genie-one))

### 8.2 技术要求汇总（Genie Agents）

- Unity Catalog：数据必须注册到 Unity Catalog；最多 50 张表/视图/metric view。
- Compute：需要 pro 或 serverless SQL warehouse；配置者需至少 CAN USE。
- 容量：最多 200,000 会话，每会话最多 10,000 条消息。
- Subagents（Beta）：最多挂载 50 个其他 Genie Agent。
- Partner-powered AI features 必须在账号与 workspace 级开启。
- MCP 要求：Unity Catalog 启用、Agent mode 在区域内可用、Unity Gateway 在区域内可用、非 account-only 用户、每个用户在每个被连接工具中有账号。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up)、[来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools))

### 8.3 技术要求汇总（Genie Code）

- 使用 agentic 能力需要：账号与 workspace 均开启 partner-powered AI features；workspace 在受支持区域（Genie Code 是 Designated Service，用 Geos 管理数据驻留）。
- 关闭 partner-powered AI features 后 Genie Code 仍可用，但**没有 agentic 能力**，改用 Azure Databricks 托管模型；启用 compliance security profile 的 workspace 可用性取决于合规标准。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/))
- Genie Code CLI 额外要求：Unity Catalog 启用；OAuth U2M 认证。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-code/genie-code-cli))

### 8.4 官方文档未说明的事项（明确标注）

- Genie Agents / Genie One / Genie Code 的**上下文窗口大小与 token 上限具体数值**：官方文档只说存在 token 上限、超限后无法收发消息，未给出数值。([来源](https://learn.microsoft.com/en-us/azure/databricks/genie-agents/troubleshooting))
- Genie Agents 的**并发/吞吐配额与 API 速率限制具体数值**：Genie One API 明确“按 workspace 限流、超限返回 429”，但未给出具体 QPS；Genie Agents Conversation API 未给出速率限制数值。
- **Genie Code 的 GA 日期**：Learn 文档未给出独立的 GA 声明，只有官方博客称已 GA。
- **「AI/BI Genie」这一名称的官方定义**：当前 Microsoft Learn Azure Databricks 文档中不存在该产品名。
- **Genie 准确率的通用承诺值 / SLA**：官方文档未给出。
- **数据留存的具体天数**（除查询结果 30 天、benchmark 响应结果 1 周外）：控制平面数据库中会话数据的保留期限未在所抓取页面中说明。

---

## 来源清单

### Microsoft Learn — Genie 家族
1. https://learn.microsoft.com/en-us/azure/databricks/getting-started/free-trial
2. https://learn.microsoft.com/en-us/azure/databricks/genie/
3. https://learn.microsoft.com/en-us/azure/databricks/genie/budgets
4. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/
5. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/concepts
6. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/set-up
7. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/tune-quality
8. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/monitor
9. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/talk-to-genie
10. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/best-practices
11. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/troubleshooting
12. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/volumes
13. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/file-upload
14. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/external-tools
15. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/embed
16. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/conversation-api
17. https://learn.microsoft.com/en-us/azure/databricks/genie-agents/manage-using-api
18. https://learn.microsoft.com/en-us/azure/databricks/genie-one/
19. https://learn.microsoft.com/en-us/azure/databricks/genie-one/chat
20. https://learn.microsoft.com/en-us/azure/databricks/genie-one/admin-guide
21. https://learn.microsoft.com/en-us/azure/databricks/genie-one/enable-genie-one
22. https://learn.microsoft.com/en-us/azure/databricks/genie-one/api
23. https://learn.microsoft.com/en-us/azure/databricks/genie-one/external-sources
24. https://learn.microsoft.com/en-us/azure/databricks/genie-one/genie-for-industries
25. https://learn.microsoft.com/en-us/azure/databricks/genie-one/mobile
26. https://learn.microsoft.com/en-us/azure/databricks/genie-one/desktop
27. https://learn.microsoft.com/en-us/azure/databricks/genie-one/artifacts
28. https://learn.microsoft.com/en-us/azure/databricks/genie-code/
29. https://learn.microsoft.com/en-us/azure/databricks/genie-code/features-capabilities
30. https://learn.microsoft.com/en-us/azure/databricks/genie-code/navigate-genie-code
31. https://learn.microsoft.com/en-us/azure/databricks/genie-code/instructions
32. https://learn.microsoft.com/en-us/azure/databricks/genie-code/mcp
33. https://learn.microsoft.com/en-us/azure/databricks/genie-code/tips
34. https://learn.microsoft.com/en-us/azure/databricks/genie-code/genie-code-cli
35. https://learn.microsoft.com/en-us/azure/databricks/zeroops/
36. https://learn.microsoft.com/en-us/azure/databricks/unity-ontology/

### Microsoft Learn — 平台、治理、发布说明
37. https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/
38. https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/databricks-ai-trust
39. https://learn.microsoft.com/en-us/azure/databricks/databricks-ai/partner-powered
40. https://learn.microsoft.com/en-us/azure/databricks/resources/designated-services
41. https://learn.microsoft.com/en-us/azure/databricks/admin/account-settings/audit-logs
42. https://learn.microsoft.com/en-us/azure/databricks/ai-gateway/genie-agent-traces
43. https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-agent
44. https://learn.microsoft.com/en-us/azure/databricks/agents/mcp-tools/genie-mcp
45. https://learn.microsoft.com/en-us/azure/databricks/agents/custom-agents/model-serving/multi-agent-genie
46. https://learn.microsoft.com/en-us/azure/databricks/ai-bi/
47. https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/
48. https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2026
49. https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2025
50. https://learn.microsoft.com/en-us/azure/databricks/ai-bi/release-notes/2024
51. https://learn.microsoft.com/en-us/azure/databricks/ai-bi/admin/embed
52. https://learn.microsoft.com/en-us/azure/databricks/dashboards/genie-spaces
53. https://learn.microsoft.com/en-us/azure/databricks/notebooks/ds-agent
54. https://learn.microsoft.com/en-us/azure/databricks/ldp/de-agent
55. https://learn.microsoft.com/en-us/azure/databricks/dashboards/manage/dashboard-agent
56. https://learn.microsoft.com/en-us/azure/databricks/dev-tools/databricks-apps/genie-app-builder
57. https://learn.microsoft.com/en-us/azure/databricks/migration/genie-migrate/convert
58. https://learn.microsoft.com/en-us/azure/databricks/release-notes/whats-coming

### Databricks 官方文档（REST API 参考）
59. https://docs.databricks.com/api/genie/v1/conversation
60. https://docs.databricks.com/api/genie/v1/genie-start-conversation
61. https://docs.databricks.com/api/genie/v1/genie-create-conversation-message
62. https://docs.databricks.com/api/genie/v1/genie-get-message-attachment-query-result
63. https://docs.databricks.com/api/genie/v1/agent-mode-create-response
64. https://docs.databricks.com/api/genie/v1/genie-create-eval-run
65. https://docs.databricks.com/api/genie/v1/create-space
66. https://docs.databricks.com/api/genie/v1/genie-list-spaces
67. https://docs.databricks.com/api/genie/v1/genie-get-space
68. https://docs.databricks.com/api/genie/v1/update-space
69. https://docs.databricks.com/api/genie-agents/v1/create-genie-agent
70. https://docs.databricks.com/api/genie-agents/v1/list-genie-agents
71. https://docs.databricks.com/api/genie-one/v1/create-response
72. https://docs.databricks.com/api/genie-one/v1/conversation

### Databricks 官方博客与定价页
73. https://www.databricks.com/blog/introducing-genie-one-genie-ontology-and-genie-agents （发布日期 2026-06-16）
74. https://www.databricks.com/product/pricing/genie
