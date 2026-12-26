# Proposal

## Why

`genie-web-mvp` 归档前的 verify 报告留下 13 条 WARNING 与 14 条 SUGGESTION。其中一部分是实现与规格不一致（有成员的组删不掉、可信资产调用不显示 SQL、打开会话后看不到入口、刷新后不回到原会话、步骤里的对象引用大多不可点击、失败的调用没有审计或没有资源），一部分是实现偏离了设计（数据表格没有虚拟滚动、表单没有用 React Hook Form + Zod），还有 6 个场景与 1 个错误码没有自动化测试。它们都不影响演示，但会让"人机同一套动作""URL 即页面状态""失败可追溯"这些承诺打折，需要在继续演进前一次补齐。

## What Changes

动作层与审计（W1、W2、W9、S6）

- 人工新建、覆盖、删除 agent 定义改为走动作层：新增 `agent.delete`（删除类），`agent.save` 可直接接收完整定义；界面与 Genie Code 由此是同一实现、同样留审计与修订。
- 治理的整表保存改为动作 `policy.save`（删除类），清空 SQL 历史改为动作 `sql.clear_history`（删除类），都不再由路由直接写。
- 删除组时连带把用户从该组移出，权限按剩余组重算；整表保存里引用不存在的组仍然被拒绝。
- 动作失败时审计记录带上所针对的资源（由动作声明），入参不符合 schema 的 Genie Code 调用也写入失败审计。

身份与归属（S4）

- **BREAKING**：执行历史按身份隔离，每个身份只看自己的历史，清空只清自己的。
- **BREAKING**：保存的查询仍然所有人可见可打开，但只有创建者能覆盖或删除（示例查询对所有人只读）；名称仍然全局唯一。

问数与 Genie Code（W3、W4、W5、W7、W8、S8、S9、S10）

- 可信资产调用显示资产名称、参数与 SQL（CLI 同样显示）；会话打开时仍列出入口；选中会话写入地址栏，刷新后回到原会话；新建仪表盘并加入后直接打开该仪表盘。
- 步骤里的 agent 草稿、评测、策略、执行历史引用可点击并定位到对象。
- 切换身份时停止进行中的问数与 Genie Code 流，不残留上一身份的数据。
- 选中对象与页面摘要改放在系统提示里；撤销不再丢弃之后的修订：后面的步骤改过同一资源时，前面的步骤不提供撤销。

数据表格、表单与编辑器（W10、W11、S2、S3、S5）

- 结果表格改用 TanStack Table + react-virtual，行数多时只渲染可见区域；Agent 定义表单、新建 Agent 对话框与策略编辑改用 React Hook Form + Zod。
- 列补全覆盖当前身份可访问的所有表（新增一次取全量列的目录接口）；SQL 与 Agent 草稿在防抖窗口内刷新也不再丢最后一次输入；样例行数恰好等于上限时不再显示"达到上限"。

接口约定与启动（W12、S1、S13）

- 5 个已有接口（`/api/v1/agents*`、`/api/v1/one/ask`）的 422/404/405/500 错误体恢复为原状，平台新接口继续用统一错误体。
- `create_app` 负责首次启动写入示例数据（可关闭），不再只由 `genie serve` 写入；删除没有调用方的 `execute_for_user`。

仪表盘、数据目录与壳（W6、S7、S11、S12）

- 仪表盘已应用的筛选值写进地址栏，刷新后仍在；组件级重试只重新执行该组件的查询（新增按组件取数接口）；窄窗口下不再提供无效的折叠按钮；目录页"去问数"可选择 agent。

测试（W13、S14）

- 补齐 6 个场景的自动化测试（切换身份后提问、切换回 Chat 模式后执行一轮、Genie Code 刷新页面、问数加入仪表盘取消、仪表盘刷新页面、仪表盘服务重启），以及新增用户名 409 的后端测试。

## Capabilities

### New Capabilities
- `platform-api`: 平台 HTTP 接口的跨页面约定——统一错误体适用于哪些接口、已有接口的兼容、首次启动的示例数据。

### Modified Capabilities
- `genie-chat`: 入口选择（打开会话时仍列出入口）、会话持久化（刷新回到原会话）、SQL 调用与结果（可信资产显示 SQL）、结果表格（大量行虚拟滚动）。
- `cli-session`: 显示 SQL 工具事件（可信资产显示名称、参数与 SQL）。
- `sql-workspace`: SQL 编辑（所有表的列补全）、结果浏览（虚拟滚动）、草稿自动保存（保存前刷新不丢）、保存查询与执行历史（按身份）。
- `dashboards`: 按查看者身份取数（组件级重试）、持久化（已应用的筛选值刷新后仍在）。
- `data-catalog`: 从表跳到问数（选择 agent）、样例行数上限（恰好等于上限时不提示）。
- `genie-code`: 页面关联（上下文放在系统提示）、操作步骤可见（所有对象可点击）、撤销（不丢弃之后的修订）、操作审计（入参不合法也记录）。
- `agent-builder`: 定义草稿（保存前刷新不丢）、删除 Agent（Genie Code 可删除）。
- `governance`: 组与数据规则（删除组连带移出成员）、操作审计（人工操作走动作层，失败记录带资源）。
- `web-shell`: 身份切换（切换时停止进行中的流）、窄窗口下的导航（不提供无效的折叠按钮）。

## Impact

- 后端：`src/genie/actions/`（新增 `agent.delete`、`policy.save`、`sql.clear_history`，动作声明资源）、`src/genie/policy/`、`src/genie/api/`（错误处理按路径区分、目录补全接口、组件取数接口、路由改走动作）、`src/genie/session/`（可信资产 SQL）、`src/genie/code/`（系统提示、撤销、审计）、`src/genie/workspace/`（修订、种子）、`src/genie/runtime/query.py`。
- 前端：`web/` 新增依赖 `@tanstack/react-table`、`@tanstack/react-virtual`、`react-hook-form`、`zod`、`@hookform/resolvers`；问数、SQL 工作区、仪表盘、数据目录、Agent 构建器、治理、壳与 Genie Code 面板均有改动。
- API：新增 `GET /api/v1/catalog/completion`、`POST /api/v1/dashboards/{dashboard_id}/widgets/{widget_id}/data`；`DELETE /api/v1/queries/history` 走动作；已有 5 个接口的错误体恢复；历史与保存查询的可见范围按身份变化。
- 测试：新增上述场景的用例；修订、种子、错误体、跨身份访问相关的现有断言需要更新。
