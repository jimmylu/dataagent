# Proposal

## Why

产品负责人已定：数据目录只保留 `tables` 与 `metric_view` 两类资产，metric_view 的定位等同 genie ontology（数据知识上下文层），口径定义、版本与裁决唯一在后端。今天平台数据目录只有 `tables`（来自平台 DuckDB 元数据），没有 metric_view 概念；后端已有 metric view 的 YAML、编译、版本、发布与血缘，却没有「读已发布模型口径结构的只读端点」，平台对后端零 HTTP 调用。口径因此在平台侧被双写（`agents/*/agent.yaml` 的 `knowledge_store.sql_expressions`、`instructions` 里的口径规则、`trusted_assets`），产品里也看不到口径来源与已确认的语义差异。试点门槛里的「metric view 口径一致」「越权 0」「审计可导出」缺少产品侧可判定的落点。

本变更只写规格：把两类资产的目录行为、按身份过滤、口径来源回指、平台侧口径定义冻结与语义差异可见写成可判定的产品要求，并写明平台需要后端提供哪些能力（不定合同细节）。

## What Changes

数据目录（`data-catalog`）

- 目录只出现 `tables` 与 `metric_view` 两类资产；后端返回的其他类型（视图、外部目录对象等）不进目录。
- 新增 metric_view 列表项与详情：后端限定名 + 显示名、revision 与发布时间、发布状态、按「度量 / 维度」分组的口径结构（每个度量与维度含显示名、口径说明、同义词、格式、类型、表达式；只读展示，缺项显示「未提供」）、来源表、血缘、「被谁引用」（只读列表）。
- 新增 metric_view 的版本浏览与血缘浏览。
- 列表与详情按最终用户身份过滤；不可见资产的处理方式（403 还是 404）标为开放问题，留给安全与治理工程师会签。
- 已确认的语义差异（DuckDB 与 Spark/Doris）在 metric_view 详情里可见；后端未给出差异判定时显示「未评估」，不得显示「无差异」，不得静默降级。
- 目录数据只能来自后端 HTTP 合同：平台不直连后端元数据库，不把后端资产复制成权威；过渡期内平台本地演示数据必须标注来源，不作为口径权威。

问数（`genie-chat`）

- 任何答案与查询记录都能指回 metric_view 限定名 + revision（口径来源），口径说明在产品里可见；Genie One 答案的结构化引用标出所用 revision；不经 metric_view 的自由 SQL 标为「无口径来源」。
- Genie One 视图零 SQL：Genie One 会话不向用户暴露 SQL；Genie Agent 会话归 Analytics and AI 视图，显示后端生成的受管查询 SQL；两个视图的智能体路径都只用受管查询工具，自由 SQL 留在 SQL 工作区由人写。

Agent 构建器（`agent-builder`）

- **BREAKING**：平台侧不再新增口径定义。`knowledge_store.sql_expressions`、`knowledge_store.synonyms`、`knowledge_store.joins`、`knowledge_store.column_values`、`instructions`（过渡期整字段只读）、`example_sql`、`trusted_assets`、`benchmarks` 收敛为引用而非删除；冻结落到全部写入路径（`agent.set_knowledge`、`agent.add_example`、`agent.add_trusted_asset`、`agent.add_benchmark`、`agent.update_definition`、`agent.save` 与草稿路由），前端对应字段编辑禁用。
- Agent 定义可引用后端 metric_view（后端限定名 + revision），引用在目录里可跳转；装配与提示词注入仍在智能体与平台层。

治理（`governance`）

- 审计可按 metric_view 限定名 + revision 检索相关答案与查询记录，并能导出。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

- `data-catalog`: 资产类型收敛为两类；新增 metric_view 列表、详情（按度量 / 维度分组，revision 与发布时间，被谁引用）、版本、血缘、按身份过滤、语义差异可见；目录数据来源限定为后端 HTTP 合同。
- `genie-chat`: 新增口径来源可见（结构化引用带 revision）与 Genie One 零 SQL；SQL 调用与结果改为按口径来源呈现。
- `agent-builder`: 新增口径定义冻结与 metric_view 引用；配置定义中口径相关字段改为只读。
- `governance`: 新增口径来源可审计与可导出。

## Impact

- 规格：`openspec/specs/data-catalog`、`genie-chat`、`agent-builder`、`governance` 四份主规格在归档时更新。
- 平台层（后续实现切片，本变更不改代码）：`src/genie/api/`（目录读、agent 写路径）、`src/genie/actions/agents.py`（`agent.set_knowledge`、`agent.update_definition`、`agent.save`）、`src/genie/agents/definition.py`、`src/genie/semantic/`、`src/genie/tools/`、`src/genie/chat/`、`web/src/features/catalog/`、`web/src/features/agents/knowledge-section.tsx`。
- 跨层依赖：目录读、metric_view 口径结构读、版本与血缘读、按最终用户过滤、查询结果携带口径来源，都依赖尚未存在的跨层 HTTP 合同；身份相关的部分依赖身份透传切片。合同细节（路径、错误体、身份头、版本协商、`end_user` 与 `actor` 的映射）由数据架构师主责，本变更不写。
- 后端：本变更只提出能力需求，其中「读已发布 metric_view 口径结构的只读端点」是后端纯新增能力；后端侧改动走 `specs/` 切片，与本变更互相引用。
- 文档：需要 `docs/PROJECT.md` 补充的内容见本变更报告与 `design.md` 的「文档待补」一节。
