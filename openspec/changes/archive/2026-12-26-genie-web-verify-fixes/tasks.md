# Tasks

所有实现任务遵循 TDD：先写失败的测试并确认失败原因正确，再写最小实现，再确认通过。

## 1. 动作层与审计（W1、W2、W9、S6）

- [x] 1.1 让动作声明它针对的资源，失败审计带上该资源（design 决策 2）：先在 `tests/test_actions.py` 写"动作失败时审计记录含资源"的失败测试，再给 `Action` 增加资源声明并在 `ActionRegistry.invoke` 的失败路径使用；动作名未知时资源仍为 `None`。验证：`uv run pytest tests/test_actions.py tests/test_audit.py -q` 通过
- [x] 1.2 让 agent 定义的新建、覆盖、删除走动作层（design 决策 1）：先写 `agent.save` 接收完整定义、`agent.delete` 的失败测试，再实现并把 `POST/PUT/DELETE /api/v1/agent-definitions` 改为调用动作。验证：`uv run pytest tests/test_actions.py tests/test_api_agents.py tests/test_audit.py -q` 通过，且人工新建/覆盖/删除各产生一条审计记录
- [x] 1.3 让策略整表保存与清空执行历史走动作层（design 决策 1）：先写 `policy.save`、`sql.clear_history` 的失败测试，再实现并改 `PUT /api/v1/policy`、`DELETE /api/v1/queries/history` 调用动作，去掉路由里手写的审计。验证：`uv run pytest tests/test_actions.py tests/test_api_policy.py tests/test_api_queries.py tests/test_audit.py -q` 通过
- [x] 1.4 删除组时连带把用户移出该组（design 决策 3）：先写"删除有成员的组后用户不再属于该组、权限按剩余组重算"的失败测试并改掉原来断言 422 的用例，再实现；整表保存引用不存在的组仍返回 422。验证：`uv run pytest tests/test_actions.py tests/test_api_policy.py -q` 通过
- [x] 1.5 Genie Code 入参不合法的调用写入失败审计（design 决策 2）：先写失败测试，再在 `CodeTurnStream._finished` 补审计，资源取自动作声明，且不与动作层已记录的失败重复。验证：`uv run pytest tests/test_code.py tests/test_audit.py -q` 通过

## 2. 身份与归属（S4）

- [x] 2.1 执行历史按身份隔离、清空只清自己（design 决策 4）：先写"列表只含当前身份、清空不影响其他身份"的失败测试并更新 `tests/test_api_queries.py` 中跨身份访问的旧断言，再实现。验证：`uv run pytest tests/test_api_queries.py tests/test_actions.py -q` 通过
- [x] 2.2 保存的查询共享可见、仅创建者可覆盖或删除、示例查询只读（design 决策 4）：先写"覆盖/删除他人查询返回 403、打开他人查询成功、名称仍全局唯一"的失败测试，再实现。验证：`uv run pytest tests/test_api_queries.py tests/test_seed.py -q` 通过
- [x] 2.3 前端按所有权呈现保存的查询：先写"非创建者的查询不显示覆盖与删除入口"的失败测试，再改 SQL 工作区的已保存列表与保存对话框。验证：`cd web && pnpm test src/features/sql` 通过

## 3. 问数与 Genie Code（W3、W4、W5、W7、W8、S8、S9、S10）

- [x] 3.1 可信资产调用带上 SQL（design 决策 5）：先写"可信资产事件含资产名称、参数与 SQL"的失败测试并更新 `tests/test_session_stream.py` 中钉死 `SqlCall` 的断言，再在 `TurnStream._from_tool_call` 解析资产 SQL；Web 与 CLI 同时显示。验证：`uv run pytest tests/test_session_stream.py tests/test_session_render.py tests/test_cli.py -q` 通过
- [x] 3.2 问数的入口列表与地址栏（design 决策 6）：先写"打开已有会话仍列出入口""选中会话写入地址栏、刷新后回到该会话"的失败测试，再改问数页面。验证：`cd web && pnpm test src/features/chat/__tests__/sessions.test.tsx` 通过
- [x] 3.3 新建仪表盘并加入后直接打开该仪表盘（design 决策 6）：先写失败测试，再改保留结果对话框的跳转。验证：`cd web && pnpm test src/features/chat src/features/sql` 通过
- [x] 3.4 步骤里的 agent 草稿、评测、策略、执行历史引用可点击（design 决策 9）：先写四种引用的失败测试，再补 `ObjectLink` 路由与目标页面的定位。验证：`cd web && pnpm test src/features/code src/pages` 通过
- [x] 3.5 Genie Code 的页面上下文放进系统提示（design 决策 7）：先写"系统提示含页面标识、选中对象与摘要、用户消息不含这些内容"的失败测试，再改 `CodeService` 的每轮输入。验证：`uv run pytest tests/test_code.py -q` 通过
- [x] 3.6 撤销不丢弃之后的修订（design 决策 8）：先写"恢复非最新修订被拒绝""一轮中任一步骤不可撤销则整轮 409 且不部分恢复""步骤带 `undoable` 标记"的失败测试并更新 `tests/test_workspace.py` 的旧断言，再改 `Revisions.restore`、`CodeService.undo` 与步骤数据。验证：`uv run pytest tests/test_workspace.py tests/test_code.py -q` 通过
- [x] 3.7 切换身份时停止进行中的流并清除选中会话（design 决策 10）：先写"生成过程中切换身份后不再出现上一身份的后续内容、选中会话被清除"的失败测试，再实现。验证：`cd web && pnpm test src/lib/api/__tests__/identity-switch.test.tsx src/app/__tests__/identity-switcher.test.tsx src/features/chat` 通过

## 4. 表格、表单与编辑器（W10、W11、S2、S3、S5）

- [x] 4.1 安装前端依赖 `@tanstack/react-table`、`@tanstack/react-virtual`、`react-hook-form`、`zod`、`@hookform/resolvers`。验证：`cd web && pnpm install && pnpm build` 成功
- [x] 4.2 结果表格改用 TanStack Table + react-virtual（design 决策 11）：先写"超过阈值时只渲染可见行、排序作用于全部行"的失败测试，再重写 `ResultTable`，阈值以下保持直接渲染，四个调用点接口不变。验证：`cd web && pnpm test && pnpm test:e2e` 通过
- [x] 4.3 agent 定义表单改用 React Hook Form + Zod（design 决策 12）：先写"提交非法输入显示字段错误、服务端 422 映射到字段"的失败测试，再改造表单。验证：`cd web && pnpm test src/features/agents` 通过
- [x] 4.4 新建 agent 对话框改用 React Hook Form + Zod（design 决策 12）：先写失败测试，再改造。验证：`cd web && pnpm test src/features/agents` 通过
- [x] 4.5 策略编辑器改用 React Hook Form + Zod（design 决策 12）：先写失败测试，再改造。验证：`cd web && pnpm test src/features/governance` 通过
- [x] 4.6 列补全覆盖当前身份可访问的所有表（design 决策 13）：先写 `GET /api/v1/catalog/completion` 的失败测试与"可访问表超过 50 张时仍能补全"的失败测试，再实现接口并改 `use-completion`。验证：`uv run pytest tests/test_api_catalog.py -q` 通过且 `cd web && pnpm test src/features/sql/__tests__/completion.test.ts` 通过
- [x] 4.7 草稿在离开页面时立即保存（design 决策 14）：先写"防抖窗口内刷新仍恢复最后一次输入"的失败测试，再为 SQL 工作区与 agent 编辑器加 `pagehide`/`visibilitychange` flush（`keepalive`）。验证：`cd web && pnpm test src/features/sql src/features/agents` 通过
- [x] 4.8 样例提示只在总行数超过上限时显示（design 决策 15）：先写"恰好等于上限不提示、超过上限提示"的失败测试，再改样例面板。验证：`cd web && pnpm test src/features/catalog` 通过

## 5. 接口约定与启动（W12、S1、S13）

- [x] 5.1 错误处理按路径区分（design 决策 16）：先写"已有接口返回框架默认错误体与不带 `details` 的 `ApiError` 体、平台接口仍返回统一错误体、`/api/v1/agent-definitions` 不被误伤"的失败测试，再改 `install_error_handlers`。验证：`uv run pytest tests/test_api_common.py tests/test_api.py tests/test_one.py -q` 通过
- [x] 5.2 `create_app` 负责首次启动写入示例数据（design 决策 17）：先写"首次启动写入、再次启动不重复、关闭时不写入"的失败测试，再给 `create_app` 加 `seed` 参数、让 `genie serve` 不再单独种子、测试夹具传 `seed=False`。验证：`uv run pytest tests/test_seed.py tests/test_e2e_serve.py -q` 通过
- [x] 5.3 删除没有调用方的 `execute_for_user`（design 决策 21）。验证：`uv run pytest -q` 全量通过，且 `rg execute_for_user` 无结果

## 6. 仪表盘、目录与壳（W6、S7、S11、S12）

- [x] 6.1 组件级重试只重新执行该组件的查询（design 决策 18）：先写 `POST /api/v1/dashboards/{dashboard_id}/widgets/{widget_id}/data` 的失败测试与"点击重试只影响该组件"的失败测试，再实现接口与前端调用。验证：`uv run pytest tests/test_api_dashboards.py -q` 通过且 `cd web && pnpm test src/features/dashboards` 通过
- [x] 6.2 已应用的筛选值写进地址栏（design 决策 6）：先写"应用筛选后地址栏含筛选值、刷新后按其取数、清除后移除"的失败测试，再实现。验证：`cd web && pnpm test src/features/dashboards` 通过
- [x] 6.3 目录页"去问数"可选择 agent（design 决策 19）：先写"选择 agent 后新建该 agent 的会话、不选择时为 Genie One、不可访问的 agent 不出现"的失败测试，再实现。验证：`cd web && pnpm test src/features/catalog` 通过
- [x] 6.4 窄窗口下不显示无效的折叠按钮（design 决策 20）：先写失败测试，再改侧边导航。验证：`cd web && pnpm test src/app/__tests__/shell.test.tsx` 通过

## 7. 补齐场景测试（W13、S14）

- [x] 7.1 补齐 6 个场景的自动化测试：切换身份后提问、切换回 Chat 模式后执行一轮（`tests/test_api_chat.py`），Genie Code 刷新页面（`tests/test_code.py`），问数加入仪表盘取消（`web/src/features/chat/__tests__`），仪表盘刷新页面、仪表盘服务重启（`tests/test_api_dashboards.py` 与 `web/e2e`）。验证：`uv run pytest tests/test_api_chat.py tests/test_code.py tests/test_api_dashboards.py -q` 通过且 `cd web && pnpm test && pnpm test:e2e` 通过
- [x] 7.2 补新增用户名重复返回 409 的后端测试。验证：`uv run pytest tests/test_api_policy.py -q` 通过

## 8. 集成检查

- [x] 8.1 全量验证：`uv run pytest -q` 全量通过；`cd web && pnpm test && pnpm lint && pnpm build && pnpm test:e2e` 全部通过
- [x] 8.2 更新 README：动作清单补 `agent.delete`、`policy.save`、`sql.clear_history`，说明历史按身份隔离、查询仅创建者可改、已有接口的错误体约定与两个新接口。验证：README 中能检索到上述条目，且与实现一致

## Workflow follow-up

- 全部任务完成后运行 verify，确认 13 条 WARNING 与 14 条 SUGGESTION 逐条关闭。
- verify 通过后归档变更并同步主规格。
