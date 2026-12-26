# Databricks 产品对标调研（只读，Free Edition）

> 调研方式：owner 已登录的 Databricks 工作区，GUI 只读巡检（`orca computer`，后台驱动；2026-12-27 owner 授权后有两次切到前台打开弹层，见第 14 节）。
> 调研日期：2026-12-26 至 2026-12-27。事实与推断分开写；没亲眼看到的标「未验证」。
> 本报告不含 owner 的数据（行数据、邮箱、令牌、连接串、内部主机名），只记界面结构、功能、文案、字段名、URL 路径。

## 0. 结论速览

> 范围说明：本速览与第 11 节基于已巡检的第 1—5、9 节（Genie / Genie Agents / Metric view / Genie Code / Catalog / 顶栏与侧栏入口）。第 6—8、10 节（SQL Editor、Dashboards、AI/ML、权限与身份）只有入口名称，页面内容未巡检，见第 13 节。

1. **事实**：Genie 的资产在界面上叫 `Genie Agent`，入口是侧栏 Analytics → Genie Agents（`/genie`），详情 URL 仍是 `/genie/rooms/<id>`。Databricks 用横幅把 **Genie One** 定位成「面向业务团队的 AI 同事，跨 agent、dashboard、文档的统一对话入口」。
2. **事实**：agent 的知识上下文是「资产 + 字段级元数据」两层。Resources → Knowledge 里表与 metric view **平级**；点进单资产配置后，metric view 被拆成 **Measures** 与 **Fields** 两组分别治理，字段级有 description、`Synonyms`、`Format assistance`、`Entity matching` 四类标签。
3. **事实**：Genie 消费 metric view 的方式是生成 `MEASURE(`度量名`)` 的 SQL，自己不写聚合；owner 的 Examples 却直接对物理表写普通聚合 SQL（示例与 metric view 可以脱节）。
4. **事实**：Instructions 只有一个自由文本 Markdown 编辑器（`General instructions`），口径、数据限制、时间约定全靠人写；没有字段化表单。
5. **事实**：Examples 分 `QUERY` / `MEASURE` / `JOIN` 三类，分别对应「整问 SQL / 单指标口径 / 表关联条件」。
6. **事实**：答案呈现是 `Thought process`（自然语言步骤 + 显式列出命中的数据资产）→ 自然语言正文 → 结果表卡片（下载、加看板、`Show code`）→ 自动可视化 → 反馈行。**没有**独立的「口径说明」区块，也没有置信度提示。
7. **事实**：反馈行除 `Yes` / `No` 外还有 `Request Review` 与 `Diagnose with Genie Code`，答错的会话可以直接进复核/诊断闭环。
8. **事实**：评测门槛是「≥5 道基准题 + 基准准确率 ≥80%」，做成产品内的三段进度条 **Prepare context → Evaluation → Ready**（`Agent trust phases`），每段带门槛与推荐动作，另有三个 `Assisted …` 向导。
9. **事实**：一道基准题 = 问题 + 自然语言评估标准（rubric）+ 可选 ground truth SQL；Run details 里每题一个评分标签（见到 `Good`，带铅笔可人工改判），汇总成 `N / N correct (%)`。
10. **事实**：Monitor 的 `Activity digest` 四个指标是 Total questions / Unique users / Thumbs up / Thumbs down（带环比）；`Question history` 按 Conversation type / Rating / Request / User / Status 筛选。
11. **事实**：拒答没有结构化机制——owner 把「无法计算的口径要说明并给替代分析」写进 instructions；基准里这样答的「毛利率」题被判 `Good`。
12. **事实**：agent 绑定一个 SQL Warehouse（`Serverless Starter Warehouse`）；Chat 支持附件（CSV、XLSX）；`Connectors` 接外部应用（见到 Slack、Google Drive 图标）。
13. **事实**：Catalog 侧 metric view 详情页同样按 **Measures (N) / Fields (N)** 分组，表格列 `Name` / `Comment` / `Tags` / `Row details`；Row details 弹层给出 `Type`、`Format`（结构化：类型 + 币种 + 缩写 + 小数位）、`Synonyms`、`Expression` 和复制全限定名。
14. **事实**：Catalog 侧**没有** Genie 的 `Format assistance` 与 `Entity matching` 两类标签——它们是 Genie 知识配置层的概念；Catalog 的 `Format` 是 metric view YAML 里定义的展示格式。
15. **事实**：metric view 定义是声明式 YAML（`version` 1.1 / `source` / `joins` / `dimensions` / `measures`，度量项含 `name`、`expr`、`comment`、`display_name`、`format`、`synonyms`）。详情页只有 5 个页签（Overview / Details / Permissions / Lineage / Insights），**没有版本历史、没有 History / Quality / Sample Data**（表详情页有）。
16. **事实**：权限是 Unity Catalog 的 privilege 模型（`Principal` / `Privilege` / `Object`；`MANAGE` / `MODIFY` / `READ METADATA` / `SELECT`），按 catalog 继承；治理动作名有 `Assign certification`、`Manage access request destinations`、`Create wiki`。Lineage 把下游 `Genie Agent` 列为正式的下游资产类型。
17. **事实**：Catalog 树里 metric view 与表同在 schema 的 `Tables (N)` 分组下，靠图标与类型标签区分；同 schema 还有 `Skills (N)` 分组。筛选维度 `Type` / `Tag` / `Domain` / `Location` / `Owners` / `Certification` + `Show only objects I can query`。
18. **事实**：度量与字段的 Comment 有 `AI generate` 入口（未点）。
19. **事实**：SQL Editor（`/editor/queries/<id>?contextId=sql-editor`）与 Genie Code 同壳：工具栏有 `Run query`、`Change catalog` / `Change schema`、warehouse 选择器、调度、`Save`、`Comments`、`Share`；编辑器内 `Generate with Genie Code`（⌘+I）；参数化查询是一等能力（`Add parameter` / `Parameters panel`）；查询有 `Version history`。
20. **事实**：Dashboards 列表页（`/sql/dashboards`）的筛选维度有 `Domain`、`Certified`、`Popular`、`Favorited`、`Owned by me`、`Modified this week`；每行有 `Preview` 与 `Summarize`；创建入口支持从文件、Tableau、Power BI 导入。
21. **事实**：Queries 列表页（`/sql/queries`）与 Dashboards 是同一套列表骨架（搜索、快速筛选开关、排序、视图、行内 `Favorite` / `Preview` / `Summarize`），筛选维度只有 `Owned by me` / `Modified this week` / `Favorited`。
22. **事实**：Query History（`/sql/history`）按 `User` / 日期范围 / `Compute` / `Duration` / `Status` / `Statement` / `Source` / `Statement ID` 筛选，列 `Query` / `Started at` / `Duration` / `Source` / `Compute` / `User` / `Insights`；**在 Catalog Explorer 浏览资产详情会留下系统生成的 `describe` 查询**，来源标 `Databricks Catalog Explorer`。
23. **事实**：AI/ML → Agents（`/ml/agents`，Beta）是面向开发者的代码化 agent 框架 Agent Bricks（CLI、本地热重载、自动 tracing、一键部署受治理受监控的 agent，另有 `Agents (Legacy)`），与 Analytics → Genie Agents 的业务问数是两套东西。

## 1. Genie（Analytics → Genie）

### 1.1 入口与列表页（事实）

- 侧栏路径：Analytics → **Genie Agents**（侧栏只有这一项，没有单独的「Genie」项；点进去 URL 是 `/genie?o=<workspaceId>`，页面标题 **Genie Agents**）。
  - 推断：Databricks 已把「Genie space」统一改叫 **Genie Agent**；space 详情页 URL 仍是 `/genie/rooms/<roomId>?o=<workspaceId>`（room = space）。
- 列表页结构：
  - 标题 `Genie Agents` + 右上 `New`（下拉，未展开，未验证菜单项）。
  - 搜索框 `Search Genie Agents...`；筛选条：漏斗按钮 `Show all filters`、`Domain` 下拉、`Owned by me`、`Modified this week`、`Favorited`、`Certified`、`Popular`。
  - 横幅（Databricks 自己的文案）：**「Take your agents further in Genie One — Genie One is the AI coworker for business teams. Start a conversation across all your agents, dashboards, documents, and more.」** + `Explore Genie One` + 关闭。
    - 事实：Databricks 把 **Genie One** 定位成「面向业务团队的 AI 同事」，是跨 agent / dashboard / 文档的统一对话入口。与我们「Genie One 视图」的命名和定位高度重合。
  - `Suggested` 卡片区（4 张卡片：名称 + `Genie Agent` 副标题 + 缩略图）。
  - `All Agents` 表格：列 `Name`（带 Popularity 图标）/ `Description` / `Modified` / `Owner` / `Tags`，可排序（Name、Modified）、可 `Select columns`、可切 `Relevance` 排序与 `List` 视图；行尾有 `Favorite` 开关与 `Preview` 按钮。
  - 资产类型标签：`Genie Agent`（列表里没有第二种类型）。
- owner 工作区里的 agent 共 4 个（3 个中文业务 agent + 1 个英文示例 agent），描述字段是自然语言长文（含能力、示例问题、限制），说明「agent 描述」本身就是给用户看的说明文档。

### 1.2 space / agent 详情页（事实）

URL：`/genie/rooms/<roomId>?o=<workspaceId>`（owner 的 agent：`01f1e9a6c445184c8d0effe8aaec7b10`）。

顶栏（从左到右）：
- 三段式视图切换：**Chat / Monitor / Benchmark**（radio group）。
- 会话动作：`New chat`、`History`（开关，展开历史会话列表）。
- **Agent Overview** 按钮，带进度文案：`Evaluation, 67% complete, recommended actions available`（未展开，见 1.6）。
- **Configure / Share** 切换（Configure = 编辑配置；Share = 权限）。
- `Data Room actions`（⋮，未展开）。

主区（Chat 视图）：
- agent 图标、名称、Favorite 星标、描述全文。
- 提问框 `Ask your question...`，左下 `Chat` 下拉（未展开，推断是模式/模型选择），右下 `Attach Files (CSV, XLSX)` 与发送按钮（空输入时 disabled）。
- 下方提示条 `Connect apps to your agent` + `Add connector`（Slack、Google Drive、31、Drive 图标）+ 关闭。
- 免责文案：`Always review the accuracy of responses.`
- 下方是历史会话骨架屏（未读）。

右侧配置面板（Configure），四个页签：**About / Resources / Instructions / Examples**，可 `Close`，有 `splitter` 可拖宽。

**About**
- `Description`（带 Edit）
- `Common questions`（带 Edit；owner 这个 agent 为空）
- `About this agent`（带 Edit）：字段 `Name` / `Owner` / `Agent ID` / `Warehouse`（`Serverless Starter Warehouse`）/ `Tags` / `Thumbnail`（Default agent thumbnail）。

**Resources**（文案：`Knowledge and connectors your agent can use.`）
- `Knowledge`（计数 5）：`Attach data, files, functions, and sub-agents.` + `Add knowledge` 下拉。
  - 列表项：4 张表（`samples.bakehouse.*`）+ 1 个 metric view（`lakewatch.default.sales_transactions_metric_view`）；每项有 `Remove` 与 `Configure`。
  - 事实：metric view 与普通表在 Knowledge 列表里**平级**，图标不同（metric view 有 `.00` 角标）。
- `Connectors`（计数 0）：`Connect apps and tools to your agent.` + `Add connector`；空态文案 `Connect your everyday tools` / `Give your agent context and ability to take actions.`
- 顶部有 `Filter resources` 搜索框。

**Resources → Configure（单资产知识配置，URL 参数 `&sp=context.data.<catalog>.<schema>.<asset>`）**
- 头部：返回、资产图标、资产名、外链按钮（跳 Catalog）。
- `Description`（可 Edit；metric view 显示 `No description`）。
- 勾选框 `Select all columns`。
- **Measures (5)**：metric view 的度量逐条列出，每条有名称、描述或 `No description`、标签（`Synonyms`）、`Edit` 铅笔、`Column actions`（⋮）。
  - `count` 度量有平台自动生成的描述（`Represents the total number of rows in the dataset. Use this measure to count all…`）——事实：平台给内置度量自动写了描述。
- **Fields (15)**：维度/字段逐条列出，带 `Search columns` 搜索框、分页（每页 10 条）。
  - 字段级标签有两类：**`Format assistance`**（几乎所有字段都有，推断是日期/数值格式提示）与 **`Entity matching`**（`product`、`paymentMethod` 这类枚举/实体字段才有，推断是取值匹配/同义词字典）。
  - 字段级可配置项（从 UI 推断）：description、synonyms、format assistance、entity matching。
- 事实：**Genie 的知识上下文是「资产 + 字段级元数据」两层**，metric view 进来后被拆成 Measures 与 Fields 两组分别治理；没有看到独立的 ontology / 术语表 / 知识图谱入口（见 12 未验证）。

**Instructions**（URL 参数 `&sp=context.instructions`）
- 只有一项：**General instructions**（文案 `Add general instructions on how you want this Genie Agent to behave.`）。
- 形态：单个 monospace Markdown 编辑器 + `Save`（未改动时 disabled）。
- owner 的写法是分节的自由文本：`# 业务背景与口径` / `## 指标口径` / `## 数据限制（重要）` / `## 时间约定` / `## 关联约定`（结构事实；具体内容属 owner 数据，不抄）。
- 事实：instructions 是**非结构化自由文本**，没有字段化表单；「口径」全靠人写进 Markdown。

**Examples**（文案 `Teach your agent how to answer questions with curated examples.`）
- `Add` 下拉、搜索框 `Search examples...`、类型筛选 `Filter examples by type`（当前 `All (8)`）。
- 示例有**三种类型标签**：`QUERY`（自然语言问题 → 一段完整 SQL）、`MEASURE`（指标名 → 聚合表达式，如 `SUM(...)`、`COUNT(...)`、`AVG(...)`）、`JOIN`（表对 → 连接条件，如 `a.id = b.id`）。
  - owner 的 8 条：1 条 QUERY、4 条 MEASURE、3 条 JOIN。
- 每条示例有 `Edit example` 铅笔。
- 事实：示例 SQL 里直接写 `samples.bakehouse.sales_transactions` 物理表，**没有**用 metric view 的 `MEASURE()` 写法（owner 的示例是手写的普通聚合 SQL）。

### 1.3 问数答案呈现（事实，来自 Monitor → Question history 里一条已完成的两轮会话）

会话详情在右侧抽屉打开（URL 参数 `&mc=<conversationId>`），顶部 `Go to conversation` / `Delete conversation`（未点）/ 关闭。一条会话由多个 `Human message` + `Genie response` 组成（追问在同一会话内追加）。

**Human message**：`Copy link`、`Delete`（未点）。

**Genie response** 的结构（自上而下）：
1. `Thought process`（默认折叠，折叠时副标题 `Calculated an answer based on these steps`）。展开后有三段：
   - 一句对问题意图的复述（自然语言）；
   - `Found relevant data` + 命中的资产名（本次是两张表名）；
   - `Calculated an answer based on these steps` + **编号步骤列表**（每步一句自然语言，如「计算每个产品线的总销售金额作为营收」）。
   - 事实：推理过程展示的是**自然语言步骤**，不是 SQL；命中的数据资产会显式列出。
2. 自然语言答案正文（Markdown，支持项目符号列表；owner 的 agent 按 instructions 要求用中文作答）。
3. **结果表卡片**：标题 `Result table (300 rows)`；动作 `Download all rows (up to 1GB)`、`Add to dashboard`、`Show code` / `Hide code`、`Response actions`（⋮，未展开）、`Collapse table`。表格带行号、列排序图标、横向滚动。
4. **Show code**：在表格上方展开一个**可编辑的 SQL 代码编辑器**（`Chat response SQL query`，带行号、语法高亮）+ 右下 `Run` 按钮（未点）。
   - 事实（关键）：对 metric view 提问时，Genie 生成的 SQL 是 `MEASURE(`total_revenue`) AS `total_revenue`` `FROM `lakewatch`.`default`.`sales_transactions_metric_view``（CTE 里按维度 GROUP BY，再与维度表 join）。**Genie 消费 metric view 的方式就是 `MEASURE()`**，不是自己写聚合。
5. **可视化卡片**：自动生成图表（Vega 渲染，accessibility 节点名 `Vega visualization`），标题可编辑（`editable widget title`），动作 `Download as PNG`、`Add to dashboard`、`Edit visualization`。owner 这条会话里两张图分别是按客户名的柱状图和按客户 ID 的面积图。
6. **反馈行**：`Yes` / `No`（点赞/点踩开关）、`Request Review`、`Diagnose with Genie Code`。
   - 事实：点踩之外还有「请求人工复核」与「用 Genie Code 诊断」两个动作——把答错的会话直接送进诊断/优化闭环。

**没有看到的**：答案里没有单独的「口径说明」区块（口径只在 Thought process 的步骤与自然语言正文里）；没有「追问建议」chips（未验证，可能在 Chat 视图里）；置信度/不确定性提示未见到。

### 1.4 答不了 / 歧义问题（部分事实）

- 事实：owner 的 instructions 里专门写了「数据限制（重要）」一节，规定「无法计算毛利率、利润率」这类问题要**明确说明数据不支持并主动提供最接近的替代口径**（结构事实，原文不抄）。说明 Genie 本身没有「拒答/澄清」的结构化机制，拒答策略靠人写 instructions。
- 事实：Monitor → Question history 的筛选器里有 `Status`（状态图标有 `Completed`），推断存在失败/未完成状态；`Request` 列与 `Request Review` 动作对应「请求复核」。
- 未验证：Genie 遇到歧义问题时是否反问澄清；答错时的原文呈现；`Status` 的枚举值。


### 1.5 权限角色（只看到入口，角色名未验证）

**事实**
- agent 详情页顶栏有 `Configure / Share` 切换，**Share 就是权限入口**（未展开）。
- Agent Overview 的 Ready 阶段文案是 `Your agent is ready to share with other users. Monitor usage to add benchmarks and context.`——「可分享」是评测流程的终点，评测与权限挂钩。
- 编辑者动作的存在说明至少有两类能力：Resources 每项有 `Remove` / `Configure`，Examples 有 `Edit example`，Instructions 有 `Save`，Benchmark 有 `Add benchmark` / `Delete evaluation run`；而 Chat 视图只有提问与附件。
- 列表页有 `Owned by me` 筛选；行尾有 `Favorite` 开关与 `Preview` 按钮。
- Monitor → Question history 有 `User` 列与 `User` 筛选，平台按用户记录使用。

**推断**
- 存在「可编辑」与「只提问」两类角色；具体角色名、是否还有「可管理/可运行」等中间档未验证。

**未验证**
- Share 面板里的角色名称与权限粒度（对象级 / 行级 / 列级）。
- Genie One 用户能看到哪些 agent（是否有独立的「可使用」授权）。
- `Data Room actions`（⋮）菜单里的动作；`New` 下拉菜单项。

### 1.6 评测 / 基准 / 监控（事实）

**Agent Overview**（URL 参数 `&sp=overview`；按钮上直接带进度：`Evaluation, 67% complete, recommended actions available`）
- 三段进度条 **Agent trust phases**：`Prepare context` → `Evaluation` → `Ready`。
  - Prepare context：`Your agent has minimal context. Add instructions and examples to your agent.` 门槛：`Add agent context (instructions, SQL examples, etc.)`。推荐动作：`Assisted agent setup`、`Add representative benchmarks`。
  - Evaluation：`Continue editing context to improve accuracy on your benchmarks.` 门槛两条：`Add at least 5 benchmarks: 5 saved.`（已过）、`Reach 80% benchmark accuracy: No full run yet. A run on Nov 30, 2026 covered 1 of 5 benchmarks`（未过）。推荐动作：`Assisted agent optimization`、`Add more representative benchmarks`（Optional）。
  - Ready：`Your agent is ready to share with other users. Monitor usage to add benchmarks and context.` 推荐动作：`Assisted monitoring review`、`Run assisted optimization on new benchmarks`。
- 事实：**Databricks 的「可分享」门槛是 ≥5 道基准题 + 基准准确率 ≥80%**（我们的试点门槛是 60 题 ≥90%，更严）。
- 事实：平台提供三个「Assisted …」向导（setup / optimization / monitoring review），都带 `Start` 按钮（未点，属会改对象的操作）。

**Monitor**（URL `/genie/rooms/<id>/monitoring`，面包屑 `<agent 名> / Monitoring`）
- `Activity digest`：日期范围选择（起止日期 + `Select a dynamic value` 动态值）、`Compared with <上一周期>` 对比文案、四个指标卡：**Total questions / Unique users / Thumbs up / Thumbs down**，每个带环比（`No change`）。
- `Question history`（文案：`History of the activities within your agent. Understand the errors, feedback, and results the agent is returning.`）：日期范围 + 筛选 `Conversation type` / `Rating` / `Request` / `User` / `Status`；表格列 `Question`（带状态图标 `Completed`）/ `Type`（值有 `Chat`、`Agent`）/ `Rating` / `Request` / `Comment` / `User` / `Created`；分页 `50 / page`。
  - `Type` 出现 `Chat` 与 `Agent` 两种，推断分别对应「在 space 内对话」与「经由 Agent 入口（如 Genie One）提问」，未验证。
- 点问题行打开会话抽屉（见 1.3）。

**Benchmark**（URL `/genie/rooms/<id>/benchmarks`；运行详情 `/genie/rooms/<id>/benchmarks/<runId>`）
- 顶部动作：`Generate with Genie`（用 Genie 自动生成基准题，未点）、`Assisted agent optimization`、`Add benchmark`。
- 运行：`Run all benchmarks` + 下拉（`Open dropdown`，未展开，推断是「只跑选中/新增的题」）。
- 两个页签：`Questions (5)` / `Runs`。
- **Questions**：搜索框 `Search questions and answers`；表格列 `Question` / `Evaluation criteria` / `Actions`。
  - 一道基准题 = **问题 + 评估标准（自然语言 rubric）+ SQL example（可选，ground truth SQL）**。
  - 评估标准是自由文本（owner 写了「必须两级关联」「必须明确说明数据限制并给替代分析」「必须指出最高/最低是谁」这类可判定的句子），SQL 以代码块展示（`Show all N lines` / `Copy SQL`）。
  - 表单（`Update question`，已取消未保存）：`Question`（占位符 `e.g. "What was our ARR over the last 4 years?"`）、`Evaluation criteria`（占位符 `e.g. "Check that the response includes year-over-year comparison"`，带 `More information` 提示）、`Run`（试跑 SQL，未点）、`SQL example (optional)`（说明：`The ground truth SQL statement that correctly answers your benchmark question`）。
- **Runs**：表格列 `Status`（`Completed`）/ `Run`（时间戳链接）/ `Mode`（`Agent`）/ `Accuracy`（`1 / 1 correct (100%)`、`4 / 4 correct (100%)`）/ `Created by` / `Actions`（`Delete evaluation run`，未点）；支持勾选批量删除。
- **Run details**：面包屑 `<agent> / Benchmarks / Run details`；标题 = 运行时间 + `Agent` 模式标签；右上 `4 / 4 correct (100%)` + `Start new run (0)`（disabled）。
  - 左栏：`Filter: All scores`、`Select all`、题目列表（每题带评分图标）。
  - 右栏：题目标题 → `Assessment:` + 评分标签 **`Good`**（带铅笔，可人工改判）+ `Show evaluation criteria` → 该次运行的完整回答（`Thought process`、正文、图表、`Show code`、末尾 `1 source` 引用）。
  - 事实：评分是**每题一个标签**（`Good`；其他取值未验证），汇总成 `N / N correct (%)`；评估依据是自然语言 rubric + ground truth SQL。
- **答不了的问题在基准里的呈现（事实）**：owner 的「毛利率」基准题，回答的结构是「明确说明无法计算 + 原因 → 替代分析（图表 + 排名 + 关键发现）→ 建议（需要补什么数据）」，被判 `Good`。说明 Genie 的「拒答」是模型按 instructions 自组织的长文，没有固定的拒答模板/结构化字段。

**对标我们**：我们的 60 题 ≥90% 与 Databricks 的「≥5 题 + ≥80%」是同一类门槛，但 Databricks 把门槛做成了**产品内的阶段进度条（Prepare context → Evaluation → Ready）**，并把「评测不过 → 推荐动作 → 一键优化」串成闭环；这比一个 CI 数字更产品化。

## 2. Genie Agents

- 事实：侧栏「Genie Agents」与 Genie space 是**同一个入口**（`/genie`），资产类型叫 `Genie Agent`；space 详情 URL 仍是 `/genie/rooms/<id>`。owner 的「财务与成本KPI分析专家」就是 `/genie/rooms/01f1e9a6c445184c8d0effe8aaec7b10`。
- 事实：Genie Agent 的定义 = Description + Common questions + About（Name/Owner/Agent ID/Warehouse/Tags/Thumbnail）+ Resources（Knowledge：data / files / functions / sub-agents；Connectors：外部应用）+ Instructions（General instructions 自由文本）+ Examples（QUERY / MEASURE / JOIN）。
- 事实：Agent 绑定一个 SQL Warehouse（`Serverless Starter Warehouse`）——问数要跑在指定 warehouse 上。
- 事实：Chat 视图支持上传附件（CSV、XLSX）作为上下文。
- 未验证：Agent 与「Genie space」是否有新旧两套对象、能否互转；`Add knowledge` 里 sub-agents / functions 的具体形态；Connectors 具体支持哪些应用。

## 3. Metric view

> 本轮（2026-12-27 00:56 起）窗口 147 已可读，巡检路径：侧栏 Catalog → `/explore/data` → Suggested 里的 metric view，详情 URL `/explore/data/<catalog>/<schema>/<metric_view>?o=<workspaceId>`（页签用 `&activeTab=overview|details|permissions|lineage|insights`）。以下为 **Catalog 侧** metric view 详情页；Genie 侧单资产配置见 1.2。

### 3.1 页面骨架（事实）

- 面包屑：`Catalog Explorer > <catalog> > <schema>`；标题行：`Metric view <name>` + 复制全名按钮 + `Favorite` 星标。
- 顶部动作（从左到右）：`Actions`（⋮ 菜单）、`Use with BI tools`（下拉）、`Edit`、`Share`（下拉）、`Create`（下拉）。
- 页签（5 个）：**Overview / Details / Permissions / Lineage / Insights**。
- 左侧是 Catalog 树：`Tables (1)` 分组下有 `Metric view` 图标的条目，同 schema 下还有 `Skills (1)` 分组；可见 metric view 在 Catalog 里归在 `Tables` 分组、类型标签是 `Metric view`。

### 3.2 Overview 页签（事实）

自上而下：

1. **Wiki 推广横幅**：`New` + `Create rich documentation for your team and agents with our new wiki authoring experience. Learn more` + `Create wiki` + 关闭。
   - 事实：Databricks 在资产详情页推「wiki 文档」作为给团队与 agent 用的富文档入口。
2. **Description**：`Add description`（空态；资产级描述与 Genie 侧共用同一个字段位）。
3. **Measures (N)**：标题带 `Filter` 搜索框与 **`AI generate`** 按钮（带 sparkle 图标）；表格列 **`Name` / `Comment` / `Tags` / `Row details`（ⓘ）**。
   - 每行可 `Add comment on <name> column`（已有注释时显示 `Update comment on <name> column`）、`Add tags on <name> column`、点 ⓘ 打开 **Row details** 弹层。
   - 表格有独立内滚动（可见约 3 行，需在表内滚动才能看到全部）。
   - 事实：平台给 `count` 度量自动生成了 Comment（与 Genie 侧看到的自动描述一致）；`distinct_customers` 有手写 comment；其余度量为空。
   - 事实：**`AI generate` 是度量/字段级注释的 AI 生成入口**（未点，避免改数据）。
4. **Fields (N)**：与 Measures 同构（`Filter` + `AI generate`；列 `Name` / `Comment` / `Tags` / `Row details`），带分页（5 条/页，owner 这个 view 15 个字段共 3 页）。
   - 字段含维度字段与 `expr: source.*` 透传出来的原始列（如主键、时间、枚举、数值列）。
5. **About this metric view**（右栏）：`Owner` + `Edit owner`、`Popularity`（小柱图）、`Source`（基表链接 + `(+ 1 join)` 链接）、`Filter`（`None`）、`Relationships`（`No relationships`）、`Tags` + `Add tags`、`Insights`（`Top users`、`No tables joined in past 30 days`、`Related assets` 里列出引用它的 `Genie Agent`）+ `Insights` 按钮。
   - 事实：metric view 的「来源」既有基表也有 join；`Filter` / `Relationships` 是独立的结构位（owner 这个 view 都为空）。

### 3.3 Row details 弹层（事实）

点 Measures / Fields 行的 ⓘ 打开弹层 `Row details`：

- 标题 = 字段/度量名 + `Copy <catalog>.<schema>.<view>.\`<name>\``（复制全限定名）。
- `Definition` 小节，逐行：
  - `Type`（如 `bigint`）
  - `Format`（如 `Currency ⸱ USD ⸱ $1,234.56`，或 `none`）
  - `Synonyms`（有同义词时才出现，逗号分隔；度量上可见，普通字段未配置时不出现）
  - `Expression`（如 `SUM(source.totalPrice)`、`SUM(source.totalPrice) / COUNT(*)`、`source.customerID`）
  - `Show full details` 按钮（点击后弹层收起，展开内容未读到，未验证）。

**与 Genie 侧字段级标签的对照（事实）**

- Catalog 侧字段/度量的元数据位是：**Comment（=description）、Tags、Synonyms、Format（结构化：类型 + 币种 + 缩写 + 小数位）、Expression、Type**。
- **没有**看到 Genie 侧那两个标签名 **`Format assistance`** 与 **`Entity matching`**；它们是 Genie 知识配置层（Resources → Configure）的概念，不是 Catalog 资产元数据。Catalog 的 `Format` 是 metric view YAML 里定义的展示格式，与 `Format assistance` 不是同一个东西（推断：Genie 的 Format assistance 是在消费端对日期/数值格式的提示，Catalog 的 Format 是定义侧的 format 声明）。
- `Synonyms` 在 Catalog 侧出现在 **Row details 弹层**与 **YAML 的 `synonyms:` 键**里，不在 Overview 表格的列上（Overview 表格只有 Comment / Tags 两列可编辑）。Tags 是独立的治理标签（`Tags` 列 + 右栏 `Tags` + `Add tags`）。

### 3.4 Details 页签（事实：版本与定义）

- 内容只有 `Definition` + `YAML` 切换 + `Copy code to clipboard`。
- YAML 以行号展示，默认折叠（`... N more lines` 可展开）；owner 这个 view 是 58 行。
- YAML 顶层键（结构事实，不抄 owner 的具体取值）：`version`（值 `1.1`）、`source`、`joins`（每项 `name` / `source` / `"on"`）、`dimensions`（`expr: source.*` 透传 + `name`/`expr` 派生项）、`measures`（`name` / `expr` / `comment` / `display_name` / `format`{`type`、`currency_code`、`abbreviation`、`decimal_places`} / `synonyms`）。
- **版本/历史**：只看到 YAML 里的 `version: 1.1` 字段；**没有**版本号列表、历史版本、变更记录或「History」页签（Actions 菜单里也没有）。**未验证**：Edit 编辑器里是否有版本/校验/历史。
- 事实：metric view 定义是**声明式 YAML**（version / source / joins / dimensions / measures），Comment、Format、Synonyms、Display name 都写在定义里，因此 Catalog Overview 里的注释/标签/格式与 YAML 同源（推断）。

### 3.5 Permissions 页签（事实：权限与治理名称）

- 动作：`Grant`、`Revoke`（disabled）。
- 筛选：`Privileges`（多选）、`Inherited`（多选）、`Filter by principal or object`（多选）。
- 表格列：`Principal` / `Privilege` / `Object`；行首复选框在继承行上是 disabled。
- owner 这个 view 只显示从 catalog 继承下来的权限行（`All account users` 对 catalog 的 `MANAGE` / `MODIFY` / `READ METADATA` / `SELECT`），没有看到 metric view 自身的直接授权行。
- 顶部 `Share` 下拉：`Within my org` → `Manage permissions`；`To external orgs` → `Share via OpenSharing`、`Publish to Marketplace`（disabled）、`View all shares`。
- `Actions`（⋮）菜单项：`Rename`、`Manage access request destinations`、`Create wiki`、`Delete`、`Assign certification`。
  - 事实：治理相关动作名是 **`Assign certification`（认证标记）**、`Manage access request destinations`（访问申请去向）、`Create wiki`（文档）；权限粒度是 Unity Catalog 的 privilege 模型（MANAGE / MODIFY / READ METADATA / SELECT 等），对象级（catalog/schema/table/view），未见列级/行级权限入口。
- `Use with BI tools` 右侧下拉只有 `Publish to Power BI`。

### 3.6 Lineage 页签（事实）

- 筛选：`Filter lineage by text`、`Filter by lineage asset type`（`All assets`）、`Filter by lineage direction`（`Up and Downstream`）、`Filter by lineage retention period`（`Last year`）；`Refresh lineage data`；开关 `Conduct impact analysis`；按钮 `See lineage graph`。
- 表格列：`Name` / `Direction` / `Type` / `Last activity` / `Actions`。
- owner 这个 view 的行：2 张 `Upstream` `Table`（`samples.bakehouse.*`）+ 1 个 `Downstream` `Genie Agent`（引用它的 agent）。
- 事实：**Catalog 的 Lineage 把下游 `Genie Agent` 作为正式的下游资产类型列出**（与 3.2 右栏 `Related assets` 呼应）。

### 3.7 Insights 页签（事实）

- 标题 `Table usage in the last 30 days` + 信息图标 + 时间序列图。
- 五个卡片：`Frequent users`、`Frequent dashboards`、`Frequent notebooks`、`Frequent joined tables`、`Frequent queries`；无数据时给空态文案（如 `No dashboards used this table in the last 30 days`、`No tables were joined to this one in the last 90 days`）。
- 事实：metric view 被当作「表」做使用分析（标题就叫 Table usage / Frequent tables）。

### 3.8 未验证 / 未做

- `Edit` 进入的编辑器界面（YAML 编辑、校验、保存流程）未打开（避免误改）。
- `AI generate` 的生成流程与是否写回 Comment 未点。
- `Create wiki` 的编辑器未打开；`Assign certification` 的认证表单未打开。
- `Show full details` 展开后的内容未读到（点击后弹层关闭，可能因元素索引漂移点到了页签）。
- `Tags` 标签的取值体系/是否与 Genie 的 Entity matching 同源未验证。
- 打开 Catalog 详情页时右上出现 `Serverless Starter Warehouse has started.` 通知（页面行为，非主动运行查询或点启动，见 14）。

## 4. Genie Code

### 4.1 入口与两种形态（事实）

- 入口：顶栏右侧 `Genie Code` pop up button（侧栏没有 Genie Code 项）。
- 点击后在**右侧打开停靠面板**（不离开当前页面）；面板右上 `Open full page` 可切到**全页**。
- 全页 URL：`/editor/folders/workspace?mode=chat&agent_session=virtual-1&contextId=workspace&o=<workspaceId>`，页面标题 `Genie Code`；切全页时顶部弹通知 `Opened in full page` + `Always open in full page` / `Don't ask again` / `Close notification`。
- 事实：Genie Code 复用 **Editor / Workspace** 的壳（全页里 `New tab`、`Exit full page`、`Show editor`、`Hide top navigation bar`、`Workspace` / `Catalog`、`Add asset`），定位是「在编辑器的对话模式里跑多步数据与 AI 任务」。

### 4.2 停靠面板结构（事实）

- 面板顶栏：`Open full page`、`Chats ▾`、`New chat`、`Schedules`、`More options`（⋮）、`Close`。
- 会话标签：`New chat`（带 `More actions`）+ 历史会话标签页（可横向滚动）+ `N more open chats` 下拉。
- 空态主体：Genie Code 图标 + 标题 `Genie Code` + 副标题 **`Run multi-step data and AI tasks`**。
- 输入框：`Genie Code Input Box`，占位提示 **`@ for objects, / for commands, ↑↓ for history`**；左下 `Add to chat`（`+`），右下 `Submit prompt`（空输入 disabled）。
- 建议按钮（空态）：`What can Genie Code do?`、`Browse this catalog`、`Find tables`（会带上当前 Catalog 上下文）。

### 4.3 全页结构（事实）

- 左侧聊天栏：`Genie Code` 标题、`Search chats`、`Close chat bar`、`More options`、`New chat`、`Schedules`、`Customizations`。
- 主区空态：标题 **`What can I help you build?`**；输入框同上（`@ for objects, / for commands, ↑↓ for history`）；上下文选择器 **`Space`**（菜单项：`No Spaces yet`（disabled）、`New space`）；按钮 `Assets`、`Data`、`Customize`。
- 建议按钮：`What can Genie Code do?`、`Find some data`、`Analyze some data`、`Schedule a task`。
- 事实：Genie Code 的产品形态是「带 `@` 对象引用 / `/` 命令 / 历史 / 定时任务 / 自定义 / Space 上下文的对话式数据工程助手」，与 Genie Agent（面向业务问数）是两套入口；Genie 的反馈行有 `Diagnose with Genie Code` 说明它也被当作问数排障工具（见 1.3）。

### 4.4 未验证（按只读规则未发 prompt）

- Genie Code 实际执行链路（生成 SQL/Notebook/Job、是否自动启动计算、产物落点）。
- `Schedules` / `Customizations` / `More options` 菜单内容；`Space` 的具体作用（推断是任务上下文/工作区）。
- 历史会话标签的具体内容（owner 数据，不抄）。

## 5. Catalog

### 5.1 入口与首页（事实）

- 入口：侧栏 `Catalog` → URL `/explore/data?o=<workspaceId>`，页面标题 `Catalog Explorer`。
- 布局：左侧 Catalog 树 + 右侧内容区；内容区标题 `Catalog`。
- 内容区右上动作：`⋮`（Actions，菜单只有 `Send feedback`）、`Govern ▾`、`Connect ▾`、`Share ▾`、`Create ▾`。
- 内容区页签（radio）：`Suggested` / `Favorites` / `Recents` + `Filter` 搜索框。
  - `Suggested` 表格列：`Name`（名称 + `catalog.schema` 归属）/ `Reason for suggestion`（如 `You viewed • N days ago`）/ `Type`；资产类型值见到 `Metric view` / `Table` / `View` / `Volume` / `Schema` / `Catalog`。
- 左侧 Catalog 树：
  - 顶部：`Catalog ▾` 下拉（菜单项 `Catalog` / `For you`）、`Collapse all`、`Type to search` 搜索框、漏斗按钮 `Add filter`。
  - 顶层分组：`My organization`（下挂 `workspace`、`system`、`lakewatch` 等 catalog）与 `Shares received`（下挂收到的 `samples` catalog）。
  - 层级：`catalog → schema → 对象分组（Tables (N) / Skills (N)）→ 资产`；schema 下按对象类型分组并带计数；树节点图标区分 `Catalog` / `Schema` / `Table` / `Metric view` / `Skill` / `Volume`。
  - 事实：`metric_view` 与普通表同放在 schema 的 **`Tables (N)`** 分组下，靠图标与类型标签 `Metric view` 区分；同一 schema 下还有 `Skills (N)` 分组（见到一个 `Skill` 类型资产）。
- `Add filter` 弹层（截图读取，a11y 树未暴露）：筛选项 `Type` / `Tag` / `Domain` / `Location` / `Owners` / `Certification`（均带二级菜单）+ 开关 `Show only objects I can query`（带说明图标）。
- 顶部 `Settings` 菜单分组：`Share`（`OpenSharing`）、`Connect`（`External locations` / `Credentials` / `Connections`）、`Govern`（`Governed Tags` / `Metastore`）。
- `Govern ▾` 菜单：`Governed Tags`（Tag usage controls）、`Data Quality Monitoring`（Monitor data quality at scale）、`Data Classification`（Automatically detect sensitive data）、`Tag Automations`（Beta，Author business rules for tagging at scale）。
- `Connect ▾` 菜单：`External locations`（Access to cloud storage）、`Credentials`（Authorize cloud access）、`Connections`（Access external systems）、`External metadata`（disabled，Manage external lineage）。
- `Share ▾` 菜单（首页）：`OpenSharing`（OpenSharing protocol）。

### 5.2 Catalog 级详情页（事实）

URL `/explore/data/<catalog>?o=<workspaceId>`（示例：`lakewatch`）。

- 标题：`Catalog <name>` + 复制全名 + `Favorite`；动作：`Actions ▾`、`Share ▾`、`Create schema`。
- 页签（5）：`Overview` / `Details` / `Permissions` / `Policies` / `Workspaces`。
- Overview：
  - `Description` + `AI generate` + `Add`（资产描述也支持 AI 生成）。
  - `Schemas` 表：`Filter schemas` + `N schemas`；列 `Name` / `Owner` / `Created at`。
  - `About this catalog`：`Owner` + `Edit owner`、`Tags` + `Add tags`、`Policies`（`More information` + `New policy`）、`Data Classification`（`More information` + `Disabled` / `Edit <catalog> Data Classification settings`）。
- Permissions 页签（catalog 级）：`Grant` / `Revoke`（disabled）、筛选 `Privileges` / `Inherited` / `Filter by principal or object`；表格列 `Principal` / `Privilege` / `Object`；行是 `All account users` 对 catalog 的一组 privilege（见到 `CREATE DATASOURCE` / `CREATE RULE` / `CREATE SCHEMA` / `CREATE SECRET` / `CREATE TABLE` 等，均为 UC privilege 名）。
- 事实：治理入口按「Catalog 级（Policies / Data Classification / Tags / Permissions / Workspaces）+ 全局菜单（Governed Tags / Data Quality Monitoring / Data Classification / Tag Automations / Metastore）」组织。

### 5.3 资产详情页：Table vs Metric view（事实对比）

| 项 | Table（`/explore/data/<catalog>/<schema>/<table>`） | Metric view（`/explore/data/<catalog>/<schema>/<metric_view>`） |
|---|---|---|
| 页签 | **8 个**：`Overview` / `Sample Data` / `Details` / `Permissions` / `History` / `Lineage` / `Insights` / `Quality` | **5 个**：`Overview` / `Details` / `Permissions` / `Lineage` / `Insights`（无 Sample Data / History / Quality） |
| 顶部动作 | `Actions ▾`、`Open in a dashboard` + 下拉、`Create ▾` | `Actions ▾`、`Use with BI tools` + 下拉、`Edit`、`Share ▾`、`Create ▾` |
| Overview 结构 | `Description` + `Columns` 表（列 `Column` / `Type` / `Comment` / `Row details` / `Select columns`；`Filter columns...`）+ `About this table`（`State` / `Owner` / `Type` / `Data source`（如 `Delta`）/ `Last updated` / `Size` / `Tags`） | `Description` + `Measures (N)` / `Fields (N)` 两张分组表（列 `Name` / `Comment` / `Tags` / `Row details`）+ 右栏 `About this metric view`（见 3.2） |
| 字段级 | 列有 `Type`、`Comment`、`Row details`；无 `Measures/Fields` 分组、无 `Tags` 列 | 度量与字段都可有 `Comment`、`Tags`、`Synonyms`、`Format`、`Expression` |
| History / Quality | `History` 页签存在（owner 的 `samples` 表显示 `Table history is not available for samples catalog`）；`Quality` 页签存在（`Data quality is not available for the samples catalog.`） | 无这两个页签 |
| Permissions | 存在（`samples` 表显示 `Permissions can not be viewed or edited on samples data.`） | 存在（见 3.5） |
| Details | `About this table`（`Created at/by`、`Delta runtime properties kv pairs`、`Provisioning info`、`Storage location`、`Table ID`、`Type`（`MANAGED`）、`Updated at/by`）+ `Properties`（`delta` / `spark` / `view` 键值） | `Definition` YAML（见 3.4） |

- 事实：**表详情页是「列清单 + 表属性 + 版本/质量页签」，metric view 详情页是「Measures/Fields 分组 + YAML 定义」，两者页面骨架明显不同**；metric view 没有 `History` / `Quality` / `Sample Data` 页签，也没有版本历史入口。
- 事实：表详情页顶部没有 `Edit` / `Share` 按钮（`samples` 表为只读样例），metric view 详情页有 `Edit` 与 `Share`。
- 未验证：schema 级详情页、`Policies` / `Workspaces` / `Quality` 页签的实际内容（只看到页签名或空态文案）；`Sample Data` 页签（会跑预览查询，按只读规则未点）。

## 6. SQL Editor / Queries / Query History

### 6.1 SQL Editor（事实，2026-12-27 owner 点进页面后读取）

- URL：`/editor/queries/<queryId>?o=<workspaceId>&contextId=sql-editor`；页面标题是查询名。
- 编辑器壳的顶栏：`Workspace`（`Ctrl + Option + E`）、`Catalog`（`Ctrl + Option + C`）两个切换按钮、`SQL Editor` 下拉。
  - `SQL Editor` 下拉的菜单项：`Home`、`SQL Editor`、当前打开的其它编辑器标签（owner 的条目，不抄）、`Move open tabs to…`、`Create space`、`Send feedback`、`Learn more`。
- 编辑区：查询标签页（每页带 `Suggest a title`，提示 `Press ctrl+alt+w to close the tab`）、`Create new`、`Add split view`（`Ctrl+Option+\`）、`Tab actions`。
- 工具栏（从左到右）：`Run query` + `Run query menu`、`Change catalog`（当前显示 `.`）、`Change schema`、`Open menu`、`Generate with Genie Code`（`⌘ + I`）、warehouse 选择器（`Serverless Starter Warehouse`）、调度按钮（查询为空时 disabled，提示 `Saved query text is empty. Please enter and save a query before scheduling.`）、`Save`、`Comments` 开关、`Share`。
- 编辑器：`Cell 1`，占位文案 `Start typing or generate with AI (⌘ + I)...`；下方 `Add parameter`、`Parameters panel: OFF`。
- 右侧面板开关：`Show top navigation bar`、`Version history`、`Info`、`Genie Code`、`Command palette`。
- 事实：SQL Editor 与 Genie Code 同壳（右侧停靠 Genie Code 面板，编辑器内有 `Generate with Genie Code`）；**查询有 `Version history`**，与 metric view 没有版本历史形成对照；参数化查询是一等能力（`Add parameter` / `Parameters panel`）。
- 按只读规则未做：未运行查询、未保存、未调度、未改 catalog/schema 选择。

### 6.2 Queries（事实，2026-12-27 owner 点进页面后读取）

- URL：`/sql/queries?o=<workspaceId>`；标题 `Queries`；右上 `Create query` 链接。
- 搜索与筛选：`Search queries...` 搜索框、`Show all filters` 按钮、开关 `Owned by me` / `Modified this week` / `Favorited`。
- 列表：`All queries` 标题、`Send feedback`、排序 `Relevance`、视图 `List`；表格列 `Name` / `Owner` / `Modified` / `Tags` / `Select columns`。
- 每行：查询名链接、`Favorite` 开关、`Preview` 按钮、`Summarize` 按钮。
- 事实：Queries 与 Dashboards 列表页是同一套列表骨架（搜索 + 快速筛选开关 + 排序 + 视图 + 行内 `Favorite` / `Preview` / `Summarize`），差别只在筛选维度：Queries 没有 `Domain` / `Certified` / `Popular`。
- 按只读规则未做：未打开查询详情、未运行查询；`Show all filters` 展开后的完整筛选项未读到；`Preview` / `Summarize` 未点。

### 6.3 Query History（事实，2026-12-27 owner 点进页面后读取）

- URL：`/sql/history?userId=<userId>&o=<workspaceId>`（默认按当前用户过滤）；标题 `Query History`。
- 动作：`More`（⋮）、`Refresh`、`Refresh interval.`（自动刷新间隔）。
- 筛选（从左到右）：`User`（多选，默认 `Me`）、日期范围（`Filter by date range`，占位 `Last 7 days`；结束日期；`Select date range preset`）、`Compute`（多选）、`Duration`、`Status`（多选）、`Statement`（多选）、`Source`（按钮）、`Statement ID`（文本）；旁边显示 `N queries` 计数与 `Reset filters`。
- 表格列：`Query` / `Started at` / `Duration`（可排序）/ `Source` / `Compute` / `User` / `Insights` / `Select columns`。
- 每行：查询文本可折叠（`Collapse toggle query text`）、开始时间、时长（按钮）、来源、计算资源（链接到 warehouse）、用户。
- 事实：**在 Catalog Explorer 里浏览资产详情会在 Query History 里留下系统生成的查询**（注释行 `-- This is a system generated query from catalog explorer`，形态是 `describe table extended <catalog>.<schema>.<asset> as json` 与 `describe detail <catalog>.<schema>.<asset>`），来源标 `Databricks Catalog Explorer`。即目录浏览本身被当作查询记入历史。
- 事实：历史的筛选维度是「谁（User）/ 从哪来（Source）/ 在哪个资源（Compute）/ 什么状态（Status）/ 哪条语句（Statement、Statement ID）/ 多久（Duration）/ 什么时间」，是执行审计，不是业务口径审计。
- 按只读规则未做：未展开单条查询详情，未点 `More` / `Source` / `Refresh interval` 菜单。

### 6.4 SQL Warehouses

- 事实（入口）：侧栏 Lakehouse 分组下有 `SQL Warehouses`。
- 未巡检：界面结构与动作名称（见第 13 节）。

## 7. Dashboards

### 7.1 列表页（事实，2026-12-27 owner 点进页面后读取）

- URL：`/sql/dashboards?o=<workspaceId>`；标题 `Dashboards`；右上 `View samples gallery` 链接。
- 动作：`Create dashboard` 按钮 + 右侧下拉（菜单项：`Create dashboard`、`Import dashboard from file`、`Import from Tableau`、`Import from Power BI`）。
- 搜索与筛选：`Search dashboards...` 搜索框、`Show all filters` 按钮、`Domain filter` 下拉、开关 `Owned by me` / `Modified this week` / `Favorited` / `Certified` / `Popular`。
- 列表：`All dashboards` 标题、`Send feedback`、排序 `Relevance`、视图 `List`；表格列 `Name` / `Modified` / `Owner` / `Tags` / `Select columns`。
- 每行：仪表盘名链接 + `Popularity` 图标、`Favorite` 开关、`Preview` 按钮、`Summarize` 按钮。
- 事实：仪表盘列表的筛选维度里有 `Certified`（认证）与 `Domain`（业务域），与我方目录的认证/业务域维度同类；每行有 `Summarize`（AI 摘要入口）。
- 按只读规则未做：未打开任何仪表盘详情（打开会触发其数据集查询）；`Show all filters` 展开后的完整筛选项未读到；`Preview` / `Summarize` 未点。

### 7.2 详情页

- 未巡检（见第 13 节）。

## 8. AI/ML

### 8.1 Agents（事实，2026-12-27 owner 点进页面后读取）

- URL：`/ml/agents?o=<workspaceId>`；标题 `Agents`，带 `Beta` 标记。
- 动作：`Agents (Legacy)` 按钮（切换到旧版）、`New agent` 下拉。
- 定位文案：`Agent Bricks allows you to develop custom agents on Databricks infrastructure.` + `Learn more`。
- `Get started with agents` 引导（可折叠）：三条卖点——`Ship agents as code with a single CLI.`、`Run locally with hot-reload and automatic tracing.`、`Deploy governed, monitored agents in one command.`
- 引导内容分两个页签：`AI Assistant`（默认）与 `CLI`；`AI Assistant` 页签给一段可复制的提示词（`Copy prompt`），内容是让 AI 助手用 Agent Bricks CLI 安装与部署 agent（`pip install databricks-agentbricks`、`agentbricks login --profile <profile>` 等）。
- Agent 列表：`Search agents`（占位 `Search by name`）、`Type: All types` 筛选、`Created by me` 开关、`Status` 筛选；空态 `No agents yet.`。
- 事实：**AI/ML → Agents 是面向开发者的代码化 agent 框架（Agent Bricks，Beta），与 Analytics → Genie Agents（面向业务问数）是两套东西**；前者强调 CLI、本地热重载、自动 tracing、一键部署「受治理、受监控」的 agent。
- 按只读规则未做：未点 `New agent`、未展开 `Agents (Legacy)`、未复制提示词。

### 8.2 其余入口

- 事实（入口）：侧栏 `AI/ML` 分组下还有 `Playground`、`AI Gateway`、`Experiments`、`Features`、`Models`、`Serving`。
- 未巡检：各入口页面结构（见第 13 节）。

## 9. 其余入口

**事实（侧栏与顶栏结构，2026-12-26 19:56 读取）**

- 顶栏（从左到右）：`Toggle navigation`、`Databricks Free Edition`（链接）、`Search`（combo box，占位文案 `Search data, notebooks, recents, and more...`，快捷键提示 `⌘ + P`）、`Verify identity`（按钮，按规则不点）、`workspace`（pop up button）、`Genie Code`（pop up button）、`Switch apps`（pop up button）、用户菜单（pop up button，标签是 owner 的邮箱，不抄）。
- 侧栏顶部：`New`（pop up button，未展开）。
- 侧栏主项：`Home`、`Learn`、`Workspace`、`Recents`、`Catalog`、`Jobs & Pipelines`、`Compute`、`Discover`、`Marketplace`。
- 侧栏分组 `Analytics`：`Dashboards`、`Genie Agents`、`Alerts`、`Visual Data Prep`。
- 侧栏分组 `Lakehouse`：`SQL Editor`、`Queries`、`Query History`、`SQL Warehouses`。
- 侧栏分组 `Data Engineering`：`Runs`、`Data Ingestion`。
- 侧栏分组 `AI/ML`：`Playground`、`Agents`、`AI Gateway`、`Experiments`、`Features`、`Models`、`Serving`。
- 侧栏没有独立的「Genie」「Genie One」「Genie Code」「Governance / 治理」项（Genie Code 在顶栏）。

**未验证**：各入口页面结构；`New` 菜单项；`Switch apps` 与 `workspace` 菜单内容。

## 10. 权限与身份

- 事实（入口名称）：顶栏有 `Verify identity` 按钮、`workspace` pop up button、用户菜单 pop up button；Genie agent 详情页有 `Share`（见 1.5）。
- 按硬规则不进入 Verify identity、账户设置、计费、身份相关页面，因此角色/权限入口的页面内容未巡检（见第 13 节）。

## 11. 对标建议（P0 / P1 / P2）

> 依据：来自第 1—5、9 节的已巡检事实（第 6—8、10 节未巡检）。每条写「借鉴什么 → 对我们的含义」；我方判断标「推断」。

### P0（目录两类资产 tables + metric_view；Genie One 零 SQL 问数）

1. **借鉴**：Genie 把 metric view 与表在 Knowledge 里平级，但配置时拆成 **Measures** 与 **Fields** 两组，字段级有 description、`Synonyms`、`Format assistance`、`Entity matching`。
   **对我们的含义**：目录只保留 `tables` 与 `metric_view` 时，metric_view 详情不能只列列名与类型；应按「度量 / 维度」分组，每个度量与维度至少有 description 与同义词两个字段位。这是「口径来自受治理的 metric view」的前提——治理的最小单位是度量/维度级元数据，而不是资产级注释。
   *注：Catalog 侧 metric view 详情页已巡检（见 3.2），同样按 Measures / Fields 分组；但 Catalog 侧只有 Comment / Tags / Synonyms / Format / Expression / Type，没有 `Format assistance` 与 `Entity matching`（见 3.3）。*

2. **借鉴**：Genie 对 metric view 提问时生成 `MEASURE(...)` SQL，不自己写聚合；但 owner 的 Examples 直接对物理表写普通聚合 SQL。
   **对我们的含义**：零 SQL 问数要让 agent 只能引用度量名，聚合由 metric view 定义决定。我方需要一条可检查的规则（推断）：生成 SQL 或示例 SQL 里出现对 metric_view 底层表的聚合，即视为口径越界。Databricks 侧未看到这类校验。

3. **借鉴**：答案的 `Thought process` 显式列出命中的数据资产（`Found relevant data` + 资产名），步骤是自然语言；答案里没有独立的口径区块。
   **对我们的含义**：Genie One 视图不暴露 SQL，但应把「用了哪个 agent、哪些资产、哪些度量」做成答案里的结构化引用，而不只是自然语言里提一句。这与我们「已确认的语义差异必须在产品里可见、不得静默降级」是同一类要求：口径信息要有固定位置。

4. **借鉴**：平台给内置度量（`count`）自动生成了描述。
   **对我们的含义**：metric_view 接入目录时，缺 description 的度量/维度由平台生成草稿描述并标「自动生成，待确认」，降低治理起步成本。（我方设计，推断。）

5. **借鉴**：Catalog 侧 Row details 把一个度量的元数据收敛成 `Type` / `Format` / `Synonyms` / `Expression` 四项，并提供全限定名复制（见 3.3）。
   **对我们的含义**：P0 的 metric_view 详情里，每个度量与维度的字段位定为：显示名、口径说明（comment）、同义词、格式、类型、表达式（只读展示）；全限定名可复制，供 SQL 工作区的受管查询引用。表达式只读展示、不在此处编辑——口径定义的编辑权在后端。

6. **借鉴**：metric view 没有版本历史页签，只有 YAML 里的 `version` 字段（见 3.4）。
   **对我们的含义**：我们的 `revision` + `publication` 版本协商（ADR-009 决策 5）比 Databricks 现状更严；目录详情页要把 revision 与发布时间显式展示，并标出答案引用的是哪个 revision，不能只显示定义。

7. **借鉴**：Lineage 把下游 `Genie Agent` 列为正式的下游资产类型（见 3.6）；权限页只有对象级 privilege，没有列级/行级入口（见 3.5）。
   **对我们的含义**：目录详情页把「被谁引用」（agent、仪表盘、受管查询）做成正式关系；行级过滤与列掩码由后端按用户执行是我们的差异点，Genie One 的答案在命中受限时要说清原因，不能静默少行。

### P1（评测、监控、反馈闭环）

5. **借鉴**：评测门槛做成产品内的阶段进度条 **Prepare context → Evaluation → Ready**，每段有门槛与推荐动作；门槛是「≥5 题 + ≥80%」。
   **对我们的含义**：60 题 ≥90% 是验收门槛；产品里可以先展示一个轻量的「上下文准备度」（instructions、示例、基准题覆盖），不必等评测跑完才有反馈。

6. **借鉴**：一道基准题 = 问题 + 自然语言评估标准 + 可选 ground truth SQL；Run details 里每题一个评分标签（`Good`），带铅笔可人工改判。
   **对我们的含义**：评测记录保留「判分依据」与「人工改判」，让 60 题结果可追溯；评估标准写成可判定的句子。

7. **借鉴**：反馈行 `Yes` / `No` 之外有 `Request Review` 与 `Diagnose with Genie Code`。
   **对我们的含义**：点踩之后要有复核入口；问数页的错误反馈不应止于一个计数。

8. **借鉴**：Monitor 的 `Activity digest` 四指标（Total questions / Unique users / Thumbs up / Thumbs down，带环比）与 `Question history` 的多维筛选。
   **对我们的含义**：监控页至少这四个指标；Thumbs up / down 与我们已有的反馈对应。

9. **借鉴**：Examples 分 `QUERY` / `MEASURE` / `JOIN` 三类。
   **对我们的含义**：示例按「整问 SQL / 单指标口径 / 表关联」分类治理；`JOIN` 对应我们的表间关联约定。

10. **借鉴**：Instructions 是单一自由文本，owner 自己分节写了「指标口径 / 数据限制 / 时间约定 / 关联约定」。
    **对我们的含义**：短期自由文本够用，但要意识到拒答与限制靠人写；中期把「数据限制」「时间约定」提成结构化字段，才能在答案里可靠呈现。

### P2（定位与外围能力）

11. **借鉴**：Databricks 把 Genie One 定位成「跨 agent、dashboard、文档的统一对话入口」。
    **对我们的含义**：命名与定位重合；我们当前只有路由 + 委派，能力边界要在产品里写清楚，避免承诺大于实现。

12. **借鉴**：结果表与可视化都有 `Add to dashboard`，可视化有 `Download as PNG`。
    **对我们的含义**：问数结果加入仪表盘的路径已有，可对照动作命名与粒度。

13. **借鉴**：agent 绑定一个 SQL Warehouse，问数跑在指定 warehouse 上。
    **对我们的含义**：执行资源（我们对应 Doris / 执行身份）应显式展示在 agent 详情里。

14. **借鉴**：`Connectors` 接外部应用（Slack、Google Drive 等）、Chat 支持附件（CSV、XLSX）。
    **对我们的含义**：暂不跟进，记为能力差距。

## 12. 看不到的清单

**未巡检（不是权限不足；原因见第 13 节 A）**
- SQL Warehouses 的界面结构与动作名称（只看到侧栏入口名；SQL Editor、Queries、Query History 已巡检，见第 6 节）。
- Dashboards 详情页结构（列表页已巡检，见第 7 节；打开详情会触发数据集查询，按只读规则未做）。
- AI/ML 其余入口（`Playground`、`AI Gateway`、`Experiments`、`Features`、`Models`、`Serving`）的页面结构（只看到侧栏入口名；Agents 已巡检，见第 8 节）。
- 权限与身份：角色/权限入口的页面内容（只看到 `Verify identity`、`workspace`、用户菜单、`Share` 这些入口名称）。
- Genie 的 `Add knowledge` 里能否直接选 metric view、以什么形态出现（只看到已加入后的 Knowledge 列表形态）。

**按硬规则主动不看**
- Verify identity、账户设置、计费、身份相关页面。

**没展开的菜单（存在但未打开）**
- Genie 列表页 `New` 下拉、`Show all filters`。
- agent 详情页 `Data Room actions`（⋮）、`Chat` 下拉（提问框左下）。
- 答案里 `Response actions`（⋮）、`Column actions`（⋮）。
- `Add knowledge` 下拉、`Add connector`。
- `Explore Genie One`（横幅按钮，可能跳转 Genie One）。
- Benchmark 的 `Run all benchmarks` 下拉。

**版本/权限边界**
- 只看了 owner 的 Free Edition 工作区；付费版或 Preview 能力未覆盖。

## 13. 未验证清单

**A. 巡检受阻与中断记录**
- 第一轮（12-26 约 19:34—19:45）：Mac 屏幕锁定或休眠，`orca computer get-app-state` 对 Chrome 窗口 147 连续返回 `screen_locked`。
- 第二轮（12-26 19:56 起）：屏幕已解锁，但 Chrome 窗口 147 在另一个 Space（`isOffscreen: true`），页面不渲染；键盘输入与菜单被 `orca computer` 以 `background_unavailable` 拒绝。只补到入口名称与 URL（第 9 节）。
- 第三轮（12-27 00:56 起）：owner 解锁并授权切到前台后，窗口可读，第 3 节 Metric view、第 5 节 Catalog、第 4 节 Genie Code 巡检完成（见各节）。之后三轮接续 worker 先后因模型额度中断（MiniMax 429；WorkBuddy deepseek 429；OpenCode Zen Free 429），第 6—8、10 节未继续。
- 第 6—8、10 节未能巡检的直接原因：侧栏分组（Analytics / Lakehouse / AI/ML）里的入口在 accessibility 树里只暴露为一个纯文本容器，没有可点的链接元素；地址栏 `set-value` 写入 `/sql/editor` 后 `Return` 未触发导航（前后台各试一次）。要继续需要 owner 在 Chrome 里点进对应页面，或由能占前台的 worker 操作。
- 继续条件：owner 把窗口切到 AI/ML 其余入口或 SQL Warehouses 页面后告知（Agents 已于 12-27 读取，见第 8 节；SQL Editor、Queries、Query History 与 Dashboards 列表页同批读取，见第 6、7 节）。

**B. 看到了但语义未确认（推断）**
- 字段级 `Format assistance`（推断是日期/数值格式提示）与 `Entity matching`（推断是取值匹配/同义词字典）的确切作用与配置形态。
- Monitor → Question history 的 `Type` 列 `Chat` 与 `Agent` 的区别（推断是「space 内对话」与「经 Genie One 提问」）。
- `Status` 的枚举值（只见到 `Completed`）。
- 基准评分的其他标签取值（只见到 `Good`）。
- 基准判分由谁执行（推断是模型按 rubric 判，未确认）。
- Genie space 与 Genie Agent 是否两套对象、能否互转。
- Chat 视图是否有「追问建议」chips（Monitor 抽屉里的回答没有）。
- 答案是否有置信度/不确定性提示（未见到）。

**C. 需要交互才能验证、但按只读规则未做**
- Genie 遇到歧义问题是否反问澄清；答错时的原文呈现。
- `Add knowledge` 里 functions / sub-agents / files 的形态。
- Connectors 支持的应用清单。
- metric view 的 `Edit` 编辑器（YAML 编辑、校验、保存流程）、`AI generate`、`Create wiki`、`Assign certification` 表单（见 3.8）。

## 14. 越界风险记录

**实际发生的写操作：无。** 本次调研全程只读巡检，未创建、修改、删除任何对象，未保存、未发布、未上传、未改设置，未运行查询，未启动计算资源。

**已取消的对话框**
- Benchmark 的 `Update question` 表单：打开看过字段后取消，未保存。

**看到但没有点的、可能改对象或触发执行的按钮**
- 答案区：`Show code` 里的 `Run`、`Add to dashboard`、`Edit visualization`、`Download all rows`、`Download as PNG`、`Request Review`、`Diagnose with Genie Code`、`Yes` / `No` 反馈。
- 会话：`Delete conversation`、`Delete`、`Copy link`。
- Benchmark：`Run all benchmarks`、`Generate with Genie`、`Add benchmark`、`Assisted agent optimization`、`Delete evaluation run`、题目 `Run`、评分铅笔。
- Agent Overview：三个 `Assisted …` 向导的 `Start`。
- 配置：各 `Edit`、`Add knowledge`、`Add connector`、`Add`、`Remove`、`Save`。
- 身份/账户/计费：按规则不进入。

**其他**
- 12-26 全程未加 `--restore-window`。12-27 owner 授权「切到前台」后加了两次：打开度量 Row details 弹层、点 `Show full details`；另有两次 `Return` 按键尝试地址栏导航（未触发导航）。除这几次外窗口在后台操作。
- 打开 Catalog 详情页时右上出现 `Serverless Starter Warehouse has started.` 通知，是页面自身行为，未主动启动计算资源。
- 截图只落在本地临时路径，未提交仓库。
- 报告只写界面结构、功能、文案标签、字段名、URL 路径；未抄行数据、数值、邮箱、令牌、连接串、内部主机名、owner 的 instructions 原文。
