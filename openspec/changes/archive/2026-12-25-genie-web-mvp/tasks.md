# Tasks

每个分组结束时都应得到一个可运行的产品；分组的测试与文档随该分组一起落地。

## 1. 底座：后端存储与平台骨架

- [x] 1.1 实现元数据存储（`src/genie/workspace/`）：资源文件的读取、原子写入、同资源进程内锁、目录初始化；验证：`uv run pytest tests/test_workspace.py` 通过（原子写、并发写、缺失文件）
- [x] 1.2 实现修订历史：可变资源保留最近若干修订并支持恢复上一版；验证：`tests/test_workspace.py` 中修订用例通过
- [x] 1.3 实现审计日志（追加写，按操作者、资源类型、结果筛选）；验证：`uv run pytest tests/test_audit.py` 通过
- [x] 1.4 实现平台 API 的公共部分：请求头身份解析、401/403 响应、统一错误体；验证：`uv run pytest tests/test_api_common.py` 通过
- [x] 1.5 实现动作注册表（`src/genie/actions/`）：动作定义、入参校验、身份与权限检查、审计、返回受影响的资源，以及按页面列出动作的接口；验证：`uv run pytest tests/test_actions.py` 通过
- [x] 1.6 让 `genie serve` 在 `web/dist` 存在时提供前端与单页应用回退，并支持 `GENIE_WORKSPACE_DIR` 配置；验证：`tests/test_api_common.py` 中静态资源用例通过
- [x] 1.7 在 README 补充平台服务与工作区目录的说明（启动方式、配置项、目录结构）；验证：按文档命令可启动服务并访问 `/api/v1/agents`

## 2. 底座：前端壳

- [x] 2.1 搭建 `web/`：Vite + React + TypeScript、Tailwind 与基础 UI 组件、Biome、Vitest；验证：`pnpm install && pnpm build && pnpm test` 通过
- [x] 2.2 实现应用壳：六个产品面的路由与占位页、导航、面包屑、窄窗口折叠；验证：`pnpm test` 中导航与路由用例通过
- [x] 2.3 实现设计 token 与深色主题（颜色、间距、字体、等宽数字）并落到基础组件；验证：`pnpm test` 中主题用例通过
- [x] 2.4 实现 API 客户端：请求头注入身份、错误体解析、切换身份后查询失效；验证：`pnpm test` 中客户端用例通过
- [x] 2.5 实现统一的加载占位、错误与重试、空状态组件；验证：`pnpm test` 中对应组件用例通过
- [x] 2.6 实现命令面板（页面与对象搜索、跳转、快捷键）；验证：`pnpm test` 中命令面板用例通过（接口用 mock）
- [x] 2.7 实现类型化 SSE 客户端（事件序号、心跳、断开）；验证：`pnpm test` 中 SSE 客户端用例通过
- [x] 2.8 配置开发代理（`/api` 指向后端）与生产构建产物路径；验证：`pnpm dev` 下请求可达后端，`pnpm build` 产物可被 `genie serve` 提供

## 3. 问数

- [x] 3.1 实现后端对话流接口：会话的创建、列表、详情、删除与消息流（复用现有会话事件适配层），历史持久化；验证：`uv run pytest tests/test_api_chat.py` 通过（假模型：路由委派、agent 工具调用、停止、多轮历史）
- [x] 3.2 实现前端会话列表与新建、切换、重命名、删除；验证：`pnpm test` 中会话用例通过
- [x] 3.3 实现前端消息区：文本增量、命中的 agent、委派失败、SQL 调用与结果、错误、停止；验证：`pnpm test` 中消息区用例通过
- [x] 3.4 实现结果表格（排序、行数上限提示）与图表切换；验证：`pnpm test` 中结果用例通过
- [x] 3.5 实现模式切换、推荐问题、Markdown 渲染与代码复制、输入框行为；验证：`pnpm test` 中对应用例通过
- [x] 3.6 用真实模型验收问数主路径（Genie One 命中 agent、SQL 与结果、图表、Agent 模式切换）；验证：手工走查并记录输出符合 `genie-chat` spec

## 4. 动作层与 Genie Code

- [x] 4.1 实现 Genie Code 后端（`src/genie/code/`）：页面上下文、当前页面动作加通用只读动作作为工具、按页面缓存编译、消息流与步骤事件、资源变更事件、停止；验证：`uv run pytest tests/test_code.py` 通过（假模型：执行动作、拒绝未登记动作、失败后继续）
- [x] 4.2 实现撤销与确认：写动作记录修订并可撤销，删除类动作先待确认、由用户确认或取消后才执行；验证：`tests/test_code.py` 中撤销与确认用例通过
- [x] 4.3 实现前端 Genie Code 面板：开关与快捷键、关联页面、消息流、步骤卡片、动作清单、停止；验证：`pnpm test` 中面板用例通过
- [x] 4.4 实现页面上下文提供者与资源失效：按页面收集上下文，收到资源变更事件后使对应查询失效，步骤可定位到页面对象；验证：`pnpm test` 中上下文与失效用例通过
- [x] 4.5 登记并接入问数页动作（把结果加入或新建仪表盘、生成追问）；验证：`tests/test_actions.py` 与 `pnpm test` 中对应用例通过
- [x] 4.6 端到端：问数后把结果加入仪表盘；验证：`pnpm test:e2e` 中该路径用例通过（后端注入假模型）
- [x] 4.7 在 README 增加 Genie Code 章节（打开方式、页面关联、动作清单、撤销与确认）；验证：按文档可打开面板并执行一个动作

## 5. 数据目录与 SQL 工作区

- [x] 5.1 实现后端目录接口：库表列表、表详情、样例行、检索，均按当前身份过滤与约束；验证：`uv run pytest tests/test_api_catalog.py` 通过
- [x] 5.2 实现前端数据目录页面：浏览、表详情、样例、检索、跳转到 SQL 与问数；验证：`pnpm test` 中目录用例通过
- [x] 5.3 实现后端查询接口：查询执行（表白名单为用户可访问的表）、保存的查询增删改查、执行历史、草稿；验证：`uv run pytest tests/test_api_queries.py` 通过
- [x] 5.4 实现前端 SQL 工作区：编辑器与补全、运行、结果、历史、保存的查询、草稿、结果的身份标注；验证：`pnpm test` 中 SQL 工作区用例通过
- [x] 5.5 登记并接入目录与 SQL 页面的动作（生成推荐问题、打开问数、生成或改写 SQL、运行、保存）；验证：`tests/test_actions.py` 与 `pnpm test` 中对应用例通过
- [x] 5.6 用真实模型验收目录跳转与 SQL 生成；验证：手工走查并记录输出符合 `data-catalog` 与 `sql-workspace` spec

## 6. 仪表盘

- [x] 6.1 实现后端仪表盘接口：增删改查、修订、组件查询校验、取数（并发、失败隔离）、筛选参数注入；验证：`uv run pytest tests/test_api_dashboards.py` 通过
- [x] 6.2 实现示例仪表盘与示例查询的种子数据；验证：首次启动后列表接口返回示例内容（测试断言）
- [x] 6.3 实现前端仪表盘查看：列表、组件渲染（表格、柱状、折线、面积、饼、指标卡）、组件级加载与错误；验证：`pnpm test` 中查看用例通过
- [x] 6.4 实现前端仪表盘编辑：添加、修改、删除组件，布局拖拽与缩放，筛选，刷新与自动刷新，撤销；验证：`pnpm test` 中编辑用例通过
- [x] 6.5 登记并接入仪表盘页动作（新建、重命名、添加、修改、删除组件，调整布局）；验证：`tests/test_actions.py` 与 `pnpm test` 中对应用例通过
- [x] 6.6 端到端：在仪表盘页用 Genie Code 生成组件；验证：`pnpm test:e2e` 中该路径用例通过
- [x] 6.7 用真实模型验收仪表盘生成与筛选；验证：手工走查并记录输出符合 `dashboards` spec

## 7. Agent 构建器与评测

- [x] 7.1 实现后端 agent 定义接口：增删改查、写入前的加载校验与字段级错误、草稿；验证：`uv run pytest tests/test_api_agents.py` 通过
- [x] 7.2 实现后端评测接口：运行基准评测、结果落盘、历史列表；验证：`tests/test_api_agents.py` 中评测用例通过
- [x] 7.3 实现前端 Agent 构建器：列表、创建、配置表单、校验错误、草稿；验证：`pnpm test` 中构建器用例通过
- [x] 7.4 实现前端评测页签与试用入口；验证：`pnpm test` 中评测用例通过
- [x] 7.5 登记并接入 Agent 构建页动作（填写或修改字段、添加示例与可信资产、校验、保存、运行评测）；验证：`tests/test_actions.py` 与 `pnpm test` 中对应用例通过
- [x] 7.6 端到端：在 Agent 构建页用 Genie Code 对话式生成定义；验证：`pnpm test:e2e` 中该路径用例通过
- [x] 7.7 用真实模型验收对话式生成与评测；验证：手工走查并记录输出符合 `agent-builder` spec

## 8. 治理与审计

- [x] 8.1 实现后端策略接口：读取、校验、原子写入、权限效果预览；验证：`uv run pytest tests/test_api_policy.py` 通过
- [x] 8.2 实现后端审计接口：列表与筛选；验证：`tests/test_audit.py` 中接口用例通过
- [x] 8.3 实现前端治理页面：用户与组编辑、数据规则编辑、校验错误、效果预览、演示级标注；验证：`pnpm test` 中治理用例通过
- [x] 8.4 实现前端审计日志页面与筛选；验证：`pnpm test` 中审计用例通过
- [x] 8.5 登记并接入治理页动作（调整用户所属组、增删表权限与行过滤和列掩码）；验证：`tests/test_actions.py` 与 `pnpm test` 中对应用例通过
- [x] 8.6 用真实模型验收治理页的对话式操作与审计记录；验证：手工走查并记录输出符合 `governance` spec

## 9. 集成验收与文档

- [x] 9.1 全量回归：`uv run pytest` 全绿，`pnpm test` 与 `pnpm build` 通过
- [x] 9.2 端到端三条关键路径全绿（问数加入仪表盘、仪表盘页生成组件、Agent 构建页生成定义）
- [x] 9.3 更新 README：产品面介绍、运行方式、Genie Code、已知限制；验证：`uv run genie serve` 后按文档可走通主路径
- [x] 9.4 真实模型全流程验收并记录关键体验指标（首屏时间、首个事件延迟、完整一轮耗时）
- [x] 9.5 修复 verify 发现的缺口：SQL 工作区的结果可加入已有或新建仪表盘（与问数页同一实现，SQL 页面登记对应动作，Genie Code 在该页可执行同一操作）；验证：`uv run pytest tests/test_actions.py` 与 `pnpm test` 中对应用例通过

## Workflow follow-up

- 用户审阅通过后进入 apply；实现完成并验证后再归档变更。
- 推送分支并创建到 `main` 的 PR；合并后删除本地与远端的开发分支。
