# Proposal

## Why

平台目前只有命令行和一组偏底层的 HTTP 接口，问数能力要靠 `genie ask` 或手工拼请求才能用，既看不出产品形态，也无法让模型之外的普通用户自助使用。后端骨架（Genie One 路由、Genie Agents、SQL guard、行列级策略）已经稳定，正是把它变成一个可运行产品的时候。

目标是仿 Databricks Data+AI 平台做一个完整可运行的 Web MVP，并且从一开始就把“AI agent 与人同样能操作产品”做成产品能力：在任何页面打开 Genie Code，它带着该页面的上下文，可以直接生成或修改这个页面，而不只是聊天。

## What Changes

- 新增 Web 应用（React，深色专业控制台）：工作台壳与导航、问数、SQL 工作区、仪表盘、数据目录、Agent 构建器、治理后台。
- 问数页面提供 Genie One 与 Genie Agents 两个入口，支持 Chat 与 Agent 两种模式；回答、命中的 agent、SQL 调用与结果实时流式呈现，结果可切换表格与图表。
- 新增平台 API：目录浏览、查询的保存与执行、仪表盘与组件的增删改查、Agent 定义的创建/校验/评测、用户与策略的管理、操作审计，以及统一的流式对话接口。
- 平台元数据（仪表盘、保存的查询、对话记录、草稿、审计日志）落盘保存，重启不丢；Agent 定义与用户策略仍以 YAML 文件为准。
- 新增 Genie Code：每个页面登记自己的上下文与可执行动作，Genie Code 打开时自动关联当前页面，调用与界面按钮相同的动作来生成或修改页面内容，并在界面上显示每一步操作。
- 人与 agent 共用同一套动作与同一套权限：界面按钮能做的，Genie Code 才能做；每次由 agent 发起或人工发起的变更都进入审计日志。
- 身份沿用演示级方案：页面顶部可切换演示用户（alice / bob / carol / dave），所有查询按该用户的策略执行。
- 前端、API 与 Genie Code 均有自动化测试；现有 CLI 与已有 HTTP 接口保持不变。

范围外（后续需求）：真实认证与多租户、协作与评论、移动端适配、接入外部数据源、作业调度、Marketplace、把动作层通过 MCP 暴露给外部 agent。

## Capabilities

### New Capabilities
- `web-shell`: Web 应用的工作台壳——导航、页面布局、身份切换、主题、全局搜索与命令面板、统一的加载与错误呈现。
- `genie-chat`: 对话式问数——Genie One 与 Genie Agents 入口、Chat 与 Agent 模式、流式事件呈现、SQL 与结果、表格与图表、多轮会话管理。
- `data-catalog`: 数据目录——浏览库与表、查看列与注释、预览样例数据、检索表，并从表跳转到问数或 SQL。
- `sql-workspace`: SQL 工作区——编写与执行只读 SQL、浏览结果、保存与复用查询、执行历史。
- `dashboards`: 仪表盘——创建与编辑仪表盘、组织图表与指标组件、筛选与刷新、按查看者身份计算数据。
- `genie-code`: 页面级 Genie Code——从任意页面打开、携带页面上下文、生成与修改当前页面内容、展示操作步骤、支持撤销。
- `agent-builder`: Agent 构建与评测——创建与配置 Genie Agent、校验定义、对话式生成、运行基准评测。
- `governance`: 治理——用户、组与数据策略的管理，以及人与 agent 操作行为的审计。

### Modified Capabilities

无。`cli-session` 的行为不变。

## Impact

- 新增 `web/`（Vite + React + TypeScript 前端）与 `tests/web/`（前端测试）。
- `src/genie/api/` 扩展为多个路由模块；新增 `src/genie/workspace/`（元数据持久化）、`src/genie/code/`（Genie Code agent，替换现有占位说明）。
- 后端新增少量依赖（文件锁、静态资源）；前端依赖独立于 Python 依赖管理。
- 不改变现有 CLI 命令与已有 HTTP 接口的行为；`genie serve` 在构建过前端后可直接提供 Web 界面。
