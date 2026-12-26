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

### 1.3 问数答案呈现（待补）

### 1.4 答不了 / 歧义问题（待补）

### 1.5 权限角色（待补）

### 1.6 评测 / 基准 / 监控（待补）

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
