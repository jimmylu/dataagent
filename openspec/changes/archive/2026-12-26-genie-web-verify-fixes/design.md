# Design

## Context

`genie-web-mvp` 已归档，平台有 8 份主规格与 82 条需求；verify 报告留下的 13 条 WARNING 与 14 条 SUGGESTION 见 proposal.md 的 Why。本设计只说明怎么改，不重复要改成什么（见 `specs/`）。

当前实现里与本设计相关的事实：

- 动作层（`src/genie/actions/`）已经是"人机同一套动作"的唯一实现，REST 路由通过 `act()` 薄包装调用；但 agent 定义的新建/覆盖/删除、策略整表保存、清空执行历史仍由路由直接写存储，Genie Code 因此做不了这些操作，这些操作也没有审计与修订。
- `ActionRegistry.invoke` 失败时写审计但资源为 `None`；Genie Code 的入参校验发生在 LangChain 的工具包装层，失败时根本到不了 `invoke`。
- `Revisions.restore` 恢复某条修订时会连带删除该资源之后的全部修订。
- Genie Code 把页面标题、选中对象与页面摘要拼进 `HumanMessage`；`genie-web-mvp` 的 design.md 第 142 行要求它们在系统提示里。
- 结果表格是手写的 `<table>`，没有虚拟滚动；11 个表单都是受控 `useState`，没有 schema 校验。
- 5 个已有接口定义在 `src/genie/api/app.py` 内联，平台的新接口在 `/api/v1/agent-definitions` 等前缀下，两者路径不重叠。

已由用户拍板的四点：W12 恢复原状（已有接口回到框架默认错误体）；S4 历史私有、查询共享（仅创建者可覆盖或删除）；W6 已应用的筛选值写进 URL；W2 删除组连带移除成员。

## Goals / Non-Goals

**Goals:**

- 让"人机同一套动作""URL 即页面状态""失败可追溯"三条承诺在剩余的缺口上成立。
- 每一处行为变化先有失败的测试，再有实现。
- 不改变已有接口的对外契约，不迁移已有工作区数据。

**Non-Goals:**

- 不把 11 个表单全部改造，只改 3 个多字段表单（见决策 12）。
- 不为撤销实现"重放之后的修订"，只做"之后的步骤改过同一资源则不提供撤销"（见决策 8）。
- 不引入真实认证；身份仍是演示级。
- 不改变仪表盘"恢复上一版"语义（它走 `pop`，天然只弹最新一条）。

## Decisions

### 1. 写操作全部收进动作层（W1、W9、S6）

- `agent.save` 增加可选的 `definition` 入参：传入完整定义时直接创建或覆盖，不再依赖草稿；另有可选的 `only`（`create` / `update`）声明意图。REST `POST /api/v1/agent-definitions` 转为 `agent.save(agent_id=body["id"], definition=body, only="create")`，`PUT /{agent_id}` 转为 `agent.save(agent_id, definition=body, only="update")`。`only="create"` 时标识已被占用返回 409，`only="update"` 时 agent 不存在返回 404；不传 `only` 时保持原有的"有则覆盖、无则新建"。`only` 是实施中补上的：主规格"创建 Agent"要求标识重复时保存被拒绝，而 `agent.save` 本身是创建或覆盖，不声明意图就会让 `POST` 静默覆盖已有定义。
- 新增 `agent.delete`（删除类）。`PUT /{agent_id}` 与 `DELETE /{agent_id}` 改为调用动作。
- 新增 `policy.save`（删除类，入参 `policy`，模型允许额外字段以接受读接口返回的 `demo`/`notice`），`PUT /api/v1/policy` 改为调用它，去掉路由里手写的审计。请求体作为映射传给 `act`（`act` 增加可选的映射参数），否则请求体里出现 `platform`、`actor` 这类键会与 `act` 自身的参数名冲突而变成 500。
- 新增 `sql.clear_history`（删除类），`DELETE /api/v1/queries/history` 改为调用它。
- 草稿路由（`/{agent_id}/draft`）继续直接写存储：草稿不是正式定义，不进修订、不进审计。

替代方案：保留路由直写、只补审计调用。否决——仍然是两套实现，Genie Code 依旧删不了 agent。

### 2. 动作声明它针对的资源（W9、S6）

`Action` 增加 `resource` 声明（资源类型 + 可选的标识入参名）。`ActionRegistry.invoke` 的失败路径据此填 `ResourceRef`，不再写 `None`；动作名未知时仍为 `None`（现有断言保留）。Genie Code 的入参校验失败由 `CodeTurnStream._finished` 补一条失败审计，资源同样取自动作声明；`_started` 里已有的"未知动作"审计保持不变。

替代方案：在每个 handler 里各自抛带资源的错误。否决——handler 只在成功路径返回资源，失败路径拿不到。

### 3. 删除组连带移除成员（W2）

`_remove_group` 在删除组的同时把该组从每个用户的组列表中移除；权限每次由 `PolicyService.permissions(user)` 从文档重算，无需额外处理。整表保存的校验不变：引用不存在的组仍然返回 422。现有"有成员的组删除返回 422"的测试改为断言级联。

### 4. 历史私有、查询共享（S4，BREAKING）

- 执行历史：列表只返回 `user_id` 等于当前身份的条目；清空只删自己的。
- 保存的查询：列表与打开对所有身份可见；覆盖与删除要求 `owner` 等于当前身份，否则返回 403。示例查询没有 owner，对所有人只读。名称仍然全局唯一。

替代方案：查询也按身份隔离。否决——用户选择了共享，查询是需要协作的资产。

### 5. 可信资产调用带上 SQL（W3）

`TurnStream._from_tool_call` 处理 `run_trusted_asset` 时，从入口 agent 的可信资产、或本轮最后一个被委派 agent 的可信资产里解析出该资产的 SQL，填入 `SqlCall.sql`；`asset` 与 `params` 保持不变。解析不到时 `sql` 留空，界面与 CLI 仍显示资产名称与参数。`tests/test_session_stream.py` 中钉死 `SqlCall` 相等的断言随之更新。Web 与 CLI 共用这一层，两端同时生效。

### 6. 页面状态写进地址栏（W4、W5、W6）

- 问数：选中的会话标识写入查询参数，刷新后按地址栏重新打开该会话；入口列表在任何状态下都显示，不再只在"没有会话"时出现。
- 保留结果时选择"新建仪表盘并加入"：创建成功后直接导航到新仪表盘。
- 仪表盘：已应用的筛选值写入查询参数，刷新后按地址栏恢复；清除筛选时同步移除。后端不变。

### 7. Genie Code 的页面上下文放进系统提示（W7）

每轮在输入前拼一条 `SystemMessage`，包含页面标识、页面标题、选中对象与页面内容摘要；`HumanMessage` 只保留"自上次回答以来的事件"与用户消息。图仍按页面缓存，系统提示是每轮输入的一部分，不触发重新编译。

替代方案：把系统提示编进图并在每轮重建图。否决——图按页面缓存是既有的性能设计，为一段每轮都变的上下文重建图不划算。

### 8. 撤销不丢弃之后的修订（W8）

- `Revisions.restore(kind, id, tag, store)` 在目标修订不是该资源的最新修订时拒绝恢复，不再删除之后的修订。
- `CodeService.undo` 先检查这一轮的全部改动：只要有一条不可恢复，就返回 409 `NOT_UNDOABLE`，一条也不恢复。
- 步骤数据增加服务端计算的 `undoable` 标记，面板据此不显示已被后续步骤覆盖的撤销入口；409 是兜底。

替代方案：恢复旧版后把之后的修订重放在上面。否决——agent 定义文件与策略文件不在工作区存储里，没有可靠的修订顺序可重放。

### 9. 步骤里的对象引用都能点（S8）

`ObjectLink` 的路由表补齐四种对象：`agent_draft` → `/agents?id=`；`evaluation` → `/agents?id=&tab=evaluations&evaluation=`（agent 标识取自该步骤的入参 `agent_id`，引用本身带上）；`policy` → `/governance?tab=policy`；`history` → `/sql?history=`。目标页面读取对应查询参数后定位并高亮对象。

### 10. 切换身份时停止进行中的流（S9）

身份切换时：中止问数与 Genie Code 的流（`AbortController`），清除选中的会话，失效全部查询缓存。已停止的流不再写入页面。

### 11. 结果表格虚拟滚动（W10）

`ResultTable` 改用 TanStack Table（排序）+ react-virtual（行虚拟化）。只有行数超过阈值（100 行）时才启用虚拟化：jsdom 没有布局，虚拟化在单元测试里量不出高度，而现有测试会读取全部行；阈值以下保持直接渲染，行为不变。四个调用点（问数结果、SQL 结果、仪表盘组件、目录样例）不改接口。

替代方案：引入 `@tanstack/react-table` 的 headless 排序但不做虚拟化。否决——报告指出的是 1000 行上限下整表渲染的问题。

### 12. 三个多字段表单改用 React Hook Form + Zod（W11）

改造 agent 定义表单、新建 agent 对话框、策略编辑器。Zod 只校验形状（必填、类型、数组元素），`mode: "onSubmit"`；服务端的字段级 422 通过 `setError` 映射到对应字段，业务校验仍以服务端为准。其余 8 个单字段对话框不动。

替代方案：11 个表单全改。否决——单字段对话框的收益不足以抵消改动面。

### 13. 列补全覆盖所有可访问的表（S2）

新增 `GET /api/v1/catalog/completion`：一次返回当前身份可访问的全部表及其列名。`use-completion` 改用该接口，去掉客户端 50 条的上限与"只补全已加载表"的限制。

### 14. 草稿不丢最后一次输入（S3）

SQL 工作区（600 ms 防抖）与 agent 编辑器（400 ms 防抖）在 `pagehide` 与 `visibilitychange` 时立即 flush 未保存的草稿，请求带 `keepalive`。防抖逻辑不变。

### 15. 样例提示的条件（S5）

样例面板的提示条件从"返回行数 ≥ 上限"改为"表的总行数 > 上限"；恰好等于上限不再提示。

### 16. 错误处理按路径区分（W12）

`install_error_handlers` 先看请求路径：路径等于 `/api/v1/agents`、以 `/api/v1/agents/` 开头，或以 `/api/v1/one/` 开头时，按变更前的行为返回——`ApiError` 返回 `{"error": {"code", "message"}}`（不带 `details`），请求校验错误、HTTP 异常与未预期异常交给框架默认处理。平台接口不变。匹配必须落在路径段边界上，`/api/v1/agent-definitions` 不能被 `/api/v1/agents` 前缀误伤。

### 17. 首次启动写入示例（S13）

`create_app(..., seed: bool = True)` 在工作区没有种子标记时写入示例数据；`genie serve` 不再单独调用种子。测试夹具创建应用时传 `seed=False`。种子函数已有标记文件，重复启动不覆盖用户改动。

### 18. 组件级重试（S7）

新增 `POST /api/v1/dashboards/{dashboard_id}/widgets/{widget_id}/data`：按查看者身份只执行该组件的查询，带上已应用的筛选。组件上的重试按钮调用它；整页刷新与自动刷新仍走原有的仪表盘取数接口。

### 19. 目录页选择 agent（S12）

表详情的"去问数"入口增加 agent 选择器，默认项为"自动"（Genie One），列表只含当前身份可访问的 agent。

### 20. 窄窗口不显示无效的折叠按钮（S11）

侧边导航处于图标栏形态时隐藏折叠开关。

### 21. 删除没有调用方的 `execute_for_user`（S1）

`src/genie/runtime/query.py` 只保留共享的 `guard_for`；查询执行的唯一入口是 `src/genie/api/queries.py` 的 `run_query`。

### 22. 测试（W13、S14）

新增：切换身份后提问、切换回 Chat 模式后执行一轮、Genie Code 刷新页面、问数加入仪表盘取消、仪表盘刷新页面、仪表盘服务重启，以及新增用户名 409 的后端测试。更新现有断言：`tests/test_actions.py`（删除有成员的组、资源为 `None` 的未知动作）、`tests/test_workspace.py`（恢复修订的行为）、`tests/test_api_queries.py`（跨身份访问历史与查询）、`tests/test_session_stream.py`（可信资产的 `SqlCall`）、`tests/test_api_common.py`（错误体按路径区分）。

## Risks / Trade-offs

- [虚拟化在 jsdom 下量不出高度] → 只在超过阈值时启用，行高写死；单元测试用小结果集覆盖排序与渲染，虚拟滚动本身用 Playwright 覆盖一次。
- [前缀匹配误伤 `/api/v1/agent-definitions`] → 按路径段边界匹配，并加一条针对该路径的回归测试。
- [撤销语义变化让部分步骤不再可撤销] → 面板用 `undoable` 标记提前隐藏，409 兜底并说明原因；宁可少提供撤销，也不再静默丢修订。
- [`create_app` 默认写示例数据改变测试环境] → 夹具显式传 `seed=False`；种子有标记文件，重复启动幂等。
- [历史改为私有是破坏性变化] → 已有历史条目仍带 `user_id`，只是不再跨身份可见，不需要迁移；查询的 `owner` 字段已存在。
- [可信资产 SQL 解析依赖委派顺序] → 入口 agent 优先，其次本轮最后一个被委派的 agent；解析不到时退化为只显示资产名称与参数。
- [入参校验失败补审计可能与工具层重复记录] → 只在工具未被执行（校验阶段失败）时由 `_finished` 记一条，`invoke` 内的失败仍由动作层记。
- [三个表单改造引入回归] → 每个表单先补"提交非法输入显示字段错误"的失败测试，再改实现。

## Migration Plan

- 无数据库迁移：历史条目与查询文档已有 `user_id`、`owner` 字段，形状不变。
- 无工作区迁移：已有示例查询没有 owner，按"对所有人只读"处理。
- 回滚：直接回滚代码即可，数据在两种语义下都可用；回滚后历史重新对所有身份可见。

## Open Questions

- 仪表盘的"恢复上一版"走 `pop`，只弹最新一条修订，本设计未改动；若将来仪表盘也接入按步骤撤销，需要复用决策 8 的检查。
