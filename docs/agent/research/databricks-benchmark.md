# Databricks 产品对标调研（只读，Free Edition）

> 调研方式：owner 已登录的 Databricks 工作区，GUI 只读巡检（`orca computer`，后台驱动，未升前台）。
> 调研日期：2026-12-26。事实与推断分开写；没亲眼看到的标「未验证」。
> 本报告不含 owner 的数据（行数据、邮箱、令牌、连接串、内部主机名），只记界面结构、功能、文案、字段名、URL 路径。

## 0. 结论速览

（调研进行中，边看边补）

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


### 1.5 权限角色（待补）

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

## 4. Genie Code

## 5. Catalog

## 6. SQL Editor / Queries / Query History

## 7. Dashboards

## 8. AI/ML

## 9. 其余入口

## 10. 权限与身份

## 11. 对标建议（P0 / P1 / P2）

## 12. 看不到的清单

## 13. 未验证清单

## 14. 越界风险记录
