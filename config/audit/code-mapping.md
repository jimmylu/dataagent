# 现有错误码 → `(outcome, error_class)` 映射

> 用途：把基线 `5412fa8` 里**已经会发出**的码逐个映射到 `config/audit/event-vocabulary.json` 的 `(outcome, error_class)`，作为审计落盘与词表门禁的输入。
> 性质：只读调研产物（映射表草案）。状态：草案，随 PR 入库、不合入 main；行号按基线 `5412fa8`。
> 词表版本：`vocabulary_version = 1`、`revision = 7`（revision 2 新增 `state` 组与 `authz` / `validation` 的补充码、INV-03 改为 `rejected ⇔ {validation, state}`、新增 INV-11 / INV-12；revision 3 把 INV-09 扩到所有类别并新增 INV-13；revision 4 把 INV-06 改为 `unclassified` 可配任一非 `success` 的 outcome；revision 5 纠正 `POLICY_BLOCKED` 的 authz 映射，新增 `validation.lossy_code` / `validation.plan_not_licensed` 与 INV-14；revision 6 按裁决原则 P1—P6 把 `denied` + `authz` 收敛到主体授权判定，authz 组收敛为 `not_authorized` / `not_available` / `forbidden`，新增 INV-15；revision 7 把 P6 / P7 落到 §4.7：前置状态记 `invalid_state`、并发与重放类记 `conflict`、同一表达式混装记 `lossy_code`，词表值不变）。
> 覆盖范围：① `src/genie/policy/sql_guard.py` 的 `SqlGuardError.reason`；② 平台 `ApiError.code` / `ActionError.code` 全集（`src/genie/` 逐个枚举，含 `src/genie/api/`）；③ 后端 `crates/metric-api/src/catalog.rs:98-119` 的分类表，加 `ROW_LIMIT` / `BYTE_LIMIT`（`crates/metric-api/src/catalog/managed.rs:157`、`crates/metric-doris/src/text.rs:39-40`）与 `INVALID_QUERY_ID`（`crates/metric-api/src/query.rs:103`）；④ 附录：后端查询路由与执行器的其余码（任务范围外，顺带枚举）；⑤ 编译器 `Reason` 词表（`crates/metric-compiler/src/backend/mod.rs:153-168`，§4.3）；⑥ catalog 路由的 `RESOURCE_LIMIT` / `NOT_FOUND` / `UNAUTHORIZED` / `FORBIDDEN` / `CONFLICT` 按发出点逐个枚举（§4.4—§4.7）；⑦ 后端审计缺口（§4.8）。
> 写法约定：映射表每行一个「码 + 发出位置」；`error_code` 列写词表里的值，词表里没有对应值时写 `—`（只定 `(outcome, error_class)`，不硬塞）；`outcome = success` 的行 `error_class` 与 `error_code` 都写 `—`。
> §6 分两节：**6.1「无码错误面」**（有错误面但没有码，记 `unclassified`，必须补码）；**6.2「建议后端拆码」**（同一个码混装多类判定，或按现有分类仍无法唯一归类）。

## 1. 映射规则

1. 映射必须满足词表 INV-01—INV-06：`denied ⇔ authz`、`unauthenticated ⇔ authn`、`rejected ⇔ {validation, state}`、`{failed, timeout, cancelled} ⇔ execution`、`success ⇒ error_class 为空`、`unclassified ⇒ outcome != success`。
2. `not_found` 只用于「资源确实不存在」（INV-11）：归属校验失败必须记 `denied` + `authz`，即使对外响应仍是 404。后端的 `NOT_FOUND` 按发出点分三类（授权隐藏 / 真不存在·状态·模式·校验 / 混装），见 §4.5。
3. `unclassified` 只允许出现在 §6.1「无码错误面」（INV-12），且每行必须带 `error_code_raw` 原文或 `summary_ref` 引用。INV-06 允许 `unclassified` 配任一非 `success` 的 outcome（`allowed_outcomes`），所以 §6.1 的 `outcome` 列**按来源填**：guard 拒绝按 `reason` 判（`denied` / `rejected`），缺身份 `unauthenticated`，执行错误与未捕获异常 `failed`；确实无法判定的才写 `—`。每条都必须计入 `events_unclassified_total`。
4. 位置按「码 + 文件:行号」给；同一码在不同位置语义不同就拆成多行。
5. 一个码在**同一位置**能由多种判定原因产生时，按原因拆成多行，并在「说明」列写清条件——这类码在审计里必须连同 guard 的判定原因一起落盘，否则无法还原。
6. HTTP 状态码不参与映射：`outcome` 由判定性质决定，不由状态码决定（例如 422 既可能是 `rejected` 也可能是 `denied`）。唯一例外是框架兜底码 `HTTP_{status}`（§3.3），它只有状态码可依据，按归属人给的口径按状态码归类。**3xx 与 2xx 不产生错误事件，不归类**；实际出现带错误体的 2xx（如 SSE 的 error 事件）按来源判 outcome，无码则记 `unclassified` 并登记进 §6.1；1xx 不适用。
7. 词表缺口不在本文件里改词表，只在「说明」或 §6 里指出。revision 2 已补齐原 §6 的词表缺口；仍无法归类的码留在 §6.2。
8. `lossy_code` 只允许出现在 §4.2「有码但原因被折叠或丢弃」（INV-14），每行必须带 `error_code` 原文；补齐 `reason` 列后该清单必须清零，对「不可见与不存在混装」的发出点还要求发出点本身能区分两者。`plan_not_licensed` 是许可闸门（计划 / 物理合同 / 读路径不获许可），不是主体授权，与 `denied` + `authz` 严格区分；只出现在 §4.3「Reason 词表」和与某个许可闸门 `Reason` 一一对应的发出码行（`READ_BLOCKED`）。
9. `denied` + `authz` 只用于**主体授权判定**（INV-15）：许可闸门、流程 / 评审闸门、状态闸门、部署模式约束、配置缺失都不是主体授权，不得记 `denied` + `authz`。功能 / 服务未启用或未配置记 `(rejected, state, unsupported_operation)`；请求本身不合法（命名、路径、ID 格式、超出部署支持范围）记 `(rejected, validation, invalid_request)`；同一语义条件在不同码下必须同映射（例：发布已撤回、模型已退役都记 `invalid_state`）。§4.7 按 P7 把 `CONFLICT` 的发出点分成 `conflict`（重名 / 标识重复 / 并发修改 / 存储契约或快照不一致 / 幂等重放不一致或缺失 / 插入冲突）、`invalid_state`（对象处于不允许该操作的前置状态）与混装（`lossy_code`，§4.2）。

## 2. guard 判定码（`SqlGuardError.reason`）

`SqlGuardError` 的 `reason` 是平台侧唯一结构化的判定码（`src/genie/policy/sql_guard.py:19-22`），但现状**不进审计**（`src/genie/workspace/audit.py:57-65` 只有 8 个字段）。审计落地时应直接落 `reason`，平台 `ApiError.code` 是它的下游映射。

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `parse_error` | src/genie/policy/sql_guard.py:50 | rejected | validation | parse_error | SQL 文本无法解析 |
| `multiple_statements` | src/genie/policy/sql_guard.py:52 | rejected | validation | multiple_statements | 语句数不等于 1 |
| `not_readonly` | src/genie/policy/sql_guard.py:56 | rejected | validation | not_readonly | 根节点不是只读查询（写语句、附着库、PRAGMA 等） |
| `not_available` | src/genie/policy/sql_guard.py:85 | denied | authz | not_available | 表不在本次允许集合（`allowed_tables`） |
| `not_authorized` | src/genie/policy/sql_guard.py:90 | denied | authz | not_authorized | 策略未授权该表（`permissions.allows` 为假） |
| `unknown_table` | src/genie/policy/sql_guard.py:94 | rejected | validation | unknown_table | guard 的 catalog 里没有该表 |

## 3. 平台 `ApiError.code` / `ActionError.code`

### 3.1 已有映射

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `MISSING_IDENTITY` | src/genie/api/common.py:152 | unauthenticated | authn | missing_identity | 新接口缺身份请求头 |
| `UNKNOWN_USER` | src/genie/api/common.py:156 | unauthenticated | authn | unknown_identity | 新接口身份不在策略文件 |
| `UNKNOWN_USER` | src/genie/actions/registry.py:207 | unauthenticated | authn | unknown_identity | 动作注册表二次校验身份 |
| `UNKNOWN_USER` | src/genie/api/app.py:132 | unauthenticated | authn | unknown_identity | 旧接口身份不在策略文件 |
| `FORBIDDEN` | src/genie/api/queries.py:16 | denied | authz | not_authorized | 条件：guard 判定 `not_authorized`（`sql_guard.py:90`）；`error_code` 应按 guard 的 `reason` 取，不取 `forbidden` |
| `FORBIDDEN` | src/genie/api/queries.py:16 | denied | authz | not_available | 条件：guard 判定 `not_available`（`sql_guard.py:85`）且该表在平台目录里 |
| `FORBIDDEN` | src/genie/api/routers/catalog.py:46 | denied | authz | forbidden | 目录表详情/样例无权 |
| `FORBIDDEN` | src/genie/actions/catalog.py:41 | denied | authz | forbidden | 目录动作无权 |
| `FORBIDDEN` | src/genie/actions/common.py:48 | denied | authz | forbidden | agent 不可访问 |
| `FORBIDDEN` | src/genie/actions/common.py:77 | denied | authz | forbidden | 表不可访问 |
| `FORBIDDEN` | src/genie/actions/registry.py:219 | denied | authz | forbidden | 处理器抛 `PermissionError` |
| `FORBIDDEN` | src/genie/actions/sql.py:201 | denied | authz | forbidden | 已保存查询的改/删非创建者 |
| `FORBIDDEN` | src/genie/api/app.py:141 | denied | authz | forbidden | 旧接口 agent 不可访问 |
| `FORBIDDEN` | src/genie/api/app.py:214 | denied | authz | forbidden | 旧接口处理器抛 `PermissionError` |
| `FORBIDDEN` | src/genie/chat/service.py:252 | denied | authz | forbidden | Genie One 无可访问的 agent |
| `FORBIDDEN` | src/genie/chat/service.py:265 | denied | authz | forbidden | 问数 agent 不可访问 |
| `FORBIDDEN` | src/genie/evals/service.py:35 | denied | authz | forbidden | 无权运行评测 |
| `UNKNOWN_TABLE` | src/genie/api/queries.py:15 | rejected | validation | unknown_table | 条件：guard 判定 `unknown_table`（`sql_guard.py:94`） |
| `UNKNOWN_TABLE` | src/genie/api/queries.py:15 | denied | authz | not_available | 条件：guard 判定 `not_available`（`sql_guard.py:85`）且该表不在平台目录里——含表函数被解析成空表名的情形（实测 422，见 `sec-authz-verify` 报告 §2.3）。**同一码混装两类判定，审计必须带 guard 的 `reason` 才能还原** |
| `QUERY_REJECTED` | src/genie/api/queries.py:17 | rejected | validation | parse_error | 条件：guard 判定 `parse_error`；`rejected` 是 `check_query` 的默认码（`queries.py:21`），调用点 `dashboards/service.py:31`、`actions/sql.py:105`、`routers/catalog.py:121,125` 都不传 |
| `QUERY_REJECTED` | src/genie/api/queries.py:17 | rejected | validation | multiple_statements | 条件：guard 判定 `multiple_statements` |
| `QUERY_REJECTED` | src/genie/api/queries.py:17 | rejected | validation | not_readonly | 条件：guard 判定 `not_readonly` |
| `INVALID_QUERY` | src/genie/actions/sql.py:173 | rejected | validation | parse_error | 条件：guard 判定 `parse_error`；`sql.generate` 传入的 `rejected` 值 |
| `INVALID_QUERY` | src/genie/actions/sql.py:173 | rejected | validation | multiple_statements | 条件：guard 判定 `multiple_statements` |
| `INVALID_QUERY` | src/genie/actions/sql.py:173 | rejected | validation | not_readonly | 条件：guard 判定 `not_readonly` |
| `INVALID_QUERY` | src/genie/actions/dashboards.py:108 | rejected | validation | parse_error | 条件：guard 判定 `parse_error`；组件保存时的校验 |
| `INVALID_QUERY` | src/genie/actions/dashboards.py:108 | rejected | validation | multiple_statements | 条件：guard 判定 `multiple_statements` |
| `INVALID_QUERY` | src/genie/actions/dashboards.py:108 | rejected | validation | not_readonly | 条件：guard 判定 `not_readonly` |
| `VALIDATION_ERROR` | src/genie/policy/service.py:46 | rejected | validation | invalid_request | 策略文件校验失败，不写文件 |
| `VALIDATION_ERROR` | src/genie/agents/store.py:39 | rejected | validation | invalid_request | agent 定义非法 |
| `VALIDATION_ERROR` | src/genie/actions/agents.py:248 | rejected | validation | invalid_request | agent 定义非法 |
| `VALIDATION_ERROR` | src/genie/actions/agents.py:272 | rejected | validation | invalid_request | agent 定义非法 |
| `VALIDATION_ERROR` | src/genie/api/routers/agents.py:125 | rejected | validation | invalid_request | agent 定义非法 |
| `VALIDATION_ERROR` | src/genie/chat/service.py:255 | rejected | validation | invalid_request | 问数入参非法 |
| `VALIDATION_ERROR` | src/genie/code/service.py:97 | rejected | validation | invalid_request | Genie Code 页面未知 |
| `VALIDATION_ERROR` | src/genie/code/service.py:100 | rejected | validation | invalid_request | 页面摘要过大 |
| `VALIDATION_ERROR` | src/genie/dashboards/model.py:136 | rejected | validation | invalid_request | 筛选值与类型不符 |
| `INVALID_PARAMS` | src/genie/actions/registry.py:199 | rejected | validation | invalid_request | 动作入参模型校验失败 |
| `INVALID_PARAMS` | src/genie/actions/agents.py:143 | rejected | validation | invalid_request | 含未知字段 |
| `INVALID_PARAMS` | src/genie/actions/agents.py:145 | rejected | validation | invalid_request | 没有可改字段 |
| `INVALID_PARAMS` | src/genie/actions/agents.py:220 | rejected | validation | invalid_request | 知识库入参非法 |
| `INVALID_PARAMS` | src/genie/actions/dashboards.py:198 | rejected | validation | invalid_request | 没有可改字段 |
| `INVALID_FILTER` | src/genie/dashboards/model.py:94 | rejected | validation | invalid_request | 筛选个数超限 |
| `INVALID_FILTER` | src/genie/dashboards/model.py:100 | rejected | validation | invalid_request | 筛选缺名称或类型未知 |
| `INVALID_FILTER` | src/genie/dashboards/model.py:104 | rejected | validation | invalid_request | 筛选参数重复 |
| `INVALID_FILTER` | src/genie/dashboards/model.py:107 | rejected | validation | invalid_request | 筛选缺名称 |
| `INVALID_FILTER` | src/genie/dashboards/model.py:109 | rejected | validation | invalid_request | 筛选类型未知 |
| `INVALID_FILTER` | src/genie/dashboards/model.py:114 | rejected | validation | invalid_request | 筛选项非法 |
| `INVALID_FILTER` | src/genie/dashboards/model.py:117 | rejected | validation | invalid_request | 筛选默认值与类型不符 |
| `INVALID_LAYOUT` | src/genie/dashboards/model.py:62 | rejected | validation | invalid_request | 布局坐标非整数 |
| `INVALID_LAYOUT` | src/genie/dashboards/model.py:65 | rejected | validation | invalid_request | 布局越界 |
| `INVALID_LAYOUT` | src/genie/actions/dashboards.py:231 | rejected | validation | invalid_request | 布局未覆盖全部组件 |
| `INVALID_MAPPING` | src/genie/dashboards/model.py:50 | rejected | validation | invalid_request | 组件缺字段映射 |
| `UNKNOWN_FILTER` | src/genie/actions/dashboards.py:112 | rejected | validation | invalid_request | 组件查询引用未定义的筛选参数 |
| `SQL_GENERATION_FAILED` | src/genie/actions/sql.py:170 | failed | execution | — | 模型没有给出 SQL；词表没有「模型/生成失败」码，`error_code` 待补 |
| `ACTION_FAILED` | src/genie/actions/registry.py:223 | failed | execution | internal_error | 动作处理器抛任意异常；实测包含策略掩码/谓词表达式解析失败（`sql_guard.py:98,108` 抛未分类异常），词表没有对应码 |
| `ACTION_FAILED` | src/genie/actions/registry.py:227 | failed | execution | internal_error | 处理器返回值不是 `ActionResult` |
| `QUERY_FAILED` | src/genie/api/queries.py:42 | failed | execution | backend_failed | 数据库拒绝执行（含 guard 放行后由数据库报错的情形） |
| `QUERY_TIMEOUT` | src/genie/api/queries.py:40 | timeout | execution | timeout | 语句级超时 |

### 3.2 revision 2 新映射的平台码

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `NOT_FOUND` | src/genie/actions/agents.py:125,270,321 | rejected | state | not_found | 定义里没有该项 / agent 不存在 / 没有草稿可放弃 |
| `NOT_FOUND` | src/genie/actions/catalog.py:39 | rejected | state | not_found | 目录里没有该表（无权访问另抛 `FORBIDDEN`，见 §3.1） |
| `NOT_FOUND` | src/genie/actions/common.py:46,75 | rejected | state | not_found | agent 不存在 / 表不存在（无权访问另抛 `FORBIDDEN`） |
| `NOT_FOUND` | src/genie/actions/dashboards.py:203,217,229 | rejected | state | not_found | 看板里没有该组件 |
| `NOT_FOUND` | src/genie/actions/governance.py:81,104,122,162,185,208 | rejected | state | not_found | 组 / 用户 / 表权限 / 行过滤 / 列掩码条目不存在 |
| `NOT_FOUND` | src/genie/actions/sql.py:74 | rejected | state | not_found | 查询不存在；加载不带归属过滤，归属在改/删时另判 `FORBIDDEN`（`sql.py:201`） |
| `NOT_FOUND` | src/genie/agents/store.py:42 | rejected | state | not_found | `AgentNotFound` |
| `NOT_FOUND` | src/genie/api/app.py:138,204 | rejected | state | not_found | 旧接口 agent / message 不存在 |
| `NOT_FOUND` | src/genie/api/routers/agents.py:22 | rejected | state | not_found | agent 不存在 |
| `NOT_FOUND` | src/genie/api/routers/catalog.py:44 | rejected | state | not_found | 目录里没有该表 |
| `NOT_FOUND` | src/genie/api/static.py:29,41 | rejected | state | not_found | 前端未构建 / 未知端点 |
| `NOT_FOUND` | src/genie/chat/service.py:174,263 | rejected | state | not_found | message 不存在 / agent 不存在 |
| `NOT_FOUND` | src/genie/chat/service.py:200 | rejected | state | not_found | 条件：会话确实不存在（`_load` 里 `doc is None`） |
| `NOT_FOUND` | src/genie/chat/service.py:199 | denied | authz | not_authorized | 条件：会话存在但 `doc["owner"] != actor.user_id`——归属校验失败，按 INV-11 记 `denied` + `authz`，对外响应仍是 404。**现状两种情形抛同一个码，`_load` 必须补判定才能区分** |
| `NOT_FOUND` | src/genie/code/service.py:153,249,256 | rejected | state | not_found | 动作 / 轮次 / 步骤不存在；`_load` 只返回本人文档 |
| `NOT_FOUND` | src/genie/dashboards/service.py:23,73 | rejected | state | not_found | 看板 / 组件不存在 |
| `NOT_FOUND` | src/genie/evals/service.py:32,89 | rejected | state | not_found | agent 不存在 / 评测不存在（含 `agent_id` 不匹配） |
| `NOT_FOUND` | src/genie/policy/service.py:47 | rejected | state | not_found | 策略条目不存在 |
| `UNKNOWN_ACTION` | src/genie/actions/registry.py:188 | rejected | state | unsupported_operation | 动作注册表里没有这个动作名 |
| `METHOD_NOT_ALLOWED` | src/genie/api/common.py:34 | rejected | state | unsupported_operation | 框架 405 别名：路径存在但方法不支持 |
| `ID_TAKEN` | src/genie/actions/agents.py:268；src/genie/agents/store.py:41 | rejected | state | conflict | agent 标识已被占用 |
| `NAME_TAKEN` | src/genie/actions/sql.py:184,194 | rejected | state | conflict | 已保存查询的名称已被占用 |
| `USER_EXISTS` | src/genie/actions/governance.py:113 | rejected | state | conflict | 用户已存在 |
| `GROUP_EXISTS` | src/genie/actions/governance.py:131 | rejected | state | conflict | 组已存在 |
| `TURN_RUNNING` | src/genie/chat/service.py:143；src/genie/code/service.py:103 | rejected | state | invalid_state | 本轮仍在进行中 |
| `EVALUATION_RUNNING` | src/genie/evals/service.py:42 | rejected | state | invalid_state | 评测仍在进行中 |
| `NOT_PENDING` | src/genie/code/service.py:147,184 | rejected | state | invalid_state | 步骤不在待确认状态 |
| `NOT_UNDOABLE` | src/genie/code/service.py:198,201,213 | rejected | state | invalid_state | 当前状态不可撤销 |
| `NOTHING_TO_UNDO` | src/genie/dashboards/service.py:100 | rejected | state | invalid_state | 没有可撤销的修订 |
| `NO_BENCHMARKS` | src/genie/evals/service.py:37 | rejected | state | invalid_state | 前置条件不满足：agent 没有基准题 |
| `TOO_MANY_WIDGETS` | src/genie/actions/dashboards.py:147 | rejected | state | quota_exceeded | 组件数超过产品限额 |

INV-11 在平台侧的落点只有一处：`src/genie/chat/service.py:199-200` 的 `_load` 把「不存在」与「不是你的」合成一个 404。其余平台 `NOT_FOUND` 抛出点都已逐个核对过，是资源确实不存在。后端 `NOT_FOUND` 的实例见 §4.5。

### 3.3 框架错误处理器发出的码

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `VALIDATION_ERROR` | src/genie/api/common.py:82 | rejected | validation | invalid_request | 新接口的请求体/参数校验失败（非 `ApiError` 路径） |
| `INTERNAL_ERROR` | src/genie/api/common.py:101 | failed | execution | internal_error | 新接口的未捕获异常 |
| `UNAUTHENTICATED` | src/genie/api/common.py:31 | unauthenticated | authn | credential_invalid | 框架 401 别名；`src/` 中没有抛出点，将来若使用即按此归类 |
| `NOT_FOUND` | src/genie/api/common.py:33 | rejected | state | not_found | 框架 404 别名：路由不存在等 |
| `HTTP_{status}`（401） | src/genie/api/common.py:89 | unauthenticated | authn | credential_invalid | 条件：`exc.status_code == 401`。`_HTTP_CODES` 已有 401 别名，基线里这个动态码名不会发出；按归属人口径保留映射 |
| `HTTP_{status}`（403） | src/genie/api/common.py:89 | denied | authz | forbidden | 条件：`exc.status_code == 403`。同上，基线里不会发出 |
| `HTTP_{status}`（5xx） | src/genie/api/common.py:89 | failed | execution | internal_error | 条件：`exc.status_code` 为 5xx |
| `HTTP_{status}`（其余 4xx） | src/genie/api/common.py:89 | rejected | validation | invalid_request | 条件：`exc.status_code` 为 4xx 且不在 `_HTTP_CODES` 里（404 / 405 走别名） |

`HTTP_{status}` 的原始码名保留在「现有码」列里，动态值（状态码）随事件落 `error_code_raw`，不丢。**3xx 与 2xx 不产生错误事件，不归类**（重定向与成功响应没有错误面）；1xx 不适用。实际出现带错误体的 2xx——如问数 / Genie Code 的 SSE error 事件——按来源判 `outcome`，无码则记 `unclassified` 并登记进 §6.1。

### 3.4 成功路径的读取动作（agent 定义读取）

这些动作成功时不抛码，映射为 `(success, —)`，审计事件类型 `product.resource.read`。现状**都不写审计**。

| 动作 / 路由 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `agent.get_definition` | src/genie/actions/agents.py:129（注册于 :344） | success | — | — | 返回正在编辑的 agent 定义全文（草稿优先，其次已保存）。`mutates=False`，但**不做可访问性校验**：任何已认证身份都能读到 `trusted_assets` 的 SQL 与 `knowledge_store.column_values`。拒绝类走注册表层（`UNKNOWN_USER` / `INVALID_PARAMS` / `FORBIDDEN` / `ACTION_FAILED`，见 §3.1）与 `VALIDATION_ERROR`（`agents/store.py:39`） |
| `GET /api/v1/agent-definitions/{agent_id}` | src/genie/api/routers/agents.py:74 | success | — | — | 返回 `agent.model_dump()` 全文加 `accessible` 标志；不经动作注册表。可访问性只作为标志返回、不拦截，同样泄露 SQL 与 `column_values`。拒绝类：`NOT_FOUND`（`routers/agents.py:22`） |
| `GET /api/v1/agent-definitions/{agent_id}/draft` | src/genie/api/routers/agents.py:104 | success | — | — | 读本人的定义草稿（按 `user_id + agent_id` 取）。拒绝类：`VALIDATION_ERROR`（`_check_id` → `agents/store.py:39`） |
| `GET /api/v1/agent-definitions` | src/genie/api/routers/agents.py:38 | success | — | — | 列出全部 agent 的摘要（名称、描述、表清单、各项计数、`accessible`），不含 SQL 全文 |

## 4. 后端错误码（catalog 路由，`crates/metric-api/src/catalog.rs:98-119`）

`classification()`（`crates/metric-api/src/catalog.rs:98-119`）是 catalog 路由唯一的码映射点。同一码在不同发出点语义不同，所以 `RESOURCE_LIMIT` / `POLICY_BLOCKED` / `NOT_FOUND` / `UNAUTHORIZED` / `FORBIDDEN` / `CONFLICT` 各自按发出点拆到 §4.2、§4.4—§4.7，本表只留分类点本身。

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `INVALID_REQUEST` | crates/metric-api/src/catalog.rs:100 | rejected | validation | invalid_request | `Error::Invalid`：请求体解析/配置非法 |
| `INVALID_SQL` | crates/metric-api/src/catalog.rs:101 | rejected | validation | semantic_invalid | `Error::InvalidSql`：受管查询的 SQL 文本无法编译（`crates/metric-catalog/src/store/managed/query.rs:86,134,136`） |
| `INVALID_QUERY` | crates/metric-api/src/catalog.rs:102 | rejected | validation | semantic_invalid | `Error::InvalidQuery`：查询语义非法（编译器 `ErrorCode::InvalidQuery`；`crates/metric-api/src/catalog/managed.rs:408`） |
| `INVALID_DDL` | crates/metric-api/src/catalog.rs:103 | rejected | validation | semantic_invalid | `Error::DdlSyntax(offset)`：DDL 文本解析失败并带偏移（`crates/metric-catalog/src/ddl.rs:32`） |
| `RETIREMENT_BLOCKED` | crates/metric-api/src/catalog.rs:104 | rejected | state | invalid_state | `Error::RetirementBlocked`：退役被依赖阻塞，生命周期闸门——不是主体授权（P1） |
| `UNAUTHORIZED` | crates/metric-api/src/catalog.rs:105 | unauthenticated | authn | credential_invalid | `Error::Unauthorized`：缺凭据或凭据未知；按发出点见 §4.6 |
| `FORBIDDEN` | crates/metric-api/src/catalog.rs:106 | denied | authz | forbidden | `Error::Forbidden`：分类点的默认归类；按发出点见 §4.6，不是主体授权的发出点按 P1 改记别的映射 |
| `NOT_FOUND` | crates/metric-api/src/catalog.rs:107 | rejected | state | not_found | `Error::NotFound`：分类点的默认归类；**按发出点分「授权隐藏」「真不存在 / 状态 / 模式 / 校验」「混装」三类，见 §4.5** |
| `CONFLICT` | crates/metric-api/src/catalog.rs:108 | rejected | state | conflict | `Error::Conflict`：分类点的默认归类，没有一处是授权判定；**§4.7 按发出点分 `conflict` 33 行 / `invalid_state` 9 行，另有 2 行混装进 §4.2**。仍建议后端按子语义拆码（§6.2） |
| `CANCELLED` | crates/metric-api/src/catalog.rs:109 | cancelled | execution | — | `Error::Cancelled`：可能是用户取消、连接断开，或由有权限的身份代为取消，无法一律记 `cancelled_by_user` |
| `INVALID_MODEL` | crates/metric-api/src/catalog.rs:111 | rejected | validation | semantic_invalid | `Error::Model`：模型定义非法 |
| `BINDING_MISMATCH` | crates/metric-api/src/catalog.rs:113 | rejected | validation | semantic_invalid | `Error::Binding`：绑定版本不匹配 |
| `BREAKING_CHANGE` | crates/metric-api/src/catalog.rs:114 | rejected | state | invalid_state | `Error::Breaking`：破坏性变更必须走评审流程——流程闸门，不是主体授权（P1） |
| `REVIEW_REQUIRED` | crates/metric-api/src/catalog.rs:115 | rejected | state | invalid_state | `Error::Review`：需要评审——流程闸门，不是主体授权（P1） |
| `BACKEND_FAILED` | crates/metric-api/src/catalog.rs:116 | failed | execution | backend_failed | `Error::Backend` |
| `TIMEOUT` | crates/metric-api/src/catalog.rs:117 | timeout | execution | timeout | `Error::Timeout` |
| `CATALOG_UNAVAILABLE` | crates/metric-api/src/catalog.rs:118 | failed | execution | catalog_unavailable | `Error::Unavailable` |

`RESOURCE_LIMIT`（`catalog.rs:110`）与 `POLICY_BLOCKED`（`catalog.rs:112`）在分类表里是单点，但发出点语义不同，不在本表给唯一归类：`RESOURCE_LIMIT` 见 §4.4，`POLICY_BLOCKED` 见 §4.2。

### 4.1 任务点名补充的三项

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `ROW_LIMIT` | crates/metric-doris/src/text.rs:39 | failed | execution | resource_limit_rows | 查询路径：结果行数超限；`execution_error` 归到 502（`crates/metric-api/src/query.rs:58-67`）。平台侧的「截断」不是失败：那是 `outcome = success` + `truncated` / `limit_hit`，两者不可混用。同 §4.4 |
| `BYTE_LIMIT` | crates/metric-doris/src/text.rs:40 | failed | execution | resource_limit_bytes | 查询路径：结果字节数超限；同上，502。同 §4.4 |
| `INVALID_QUERY_ID` | crates/metric-api/src/query.rs:103 | rejected | validation | invalid_query_id | 路径里的查询 ID 不是合法的 UUIDv4 |

### 4.2 有码但原因被折叠或丢弃

`error_class = lossy_code` 只允许出现在这张表里（INV-14）。每行都带 `error_code` 原文；补齐审计的 `reason` 列后必须清零，计数 `events_lossy_code_total`。对「不可见与不存在混装」的发出点，清零条件是发出点能区分两者（独立 `Reason` 变体或判定字段），只补 `reason` 列不够。

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `POLICY_BLOCKED` | crates/metric-api/src/catalog/managed.rs:154 | rejected | validation | lossy_code | `classify`：`DorisError::InvalidRequest` / `DorisError::Rejected(_)` / `DorisError::Schema` 三种情形共用 `Error::Policy` → `POLICY_BLOCKED`（`crates/metric-api/src/catalog.rs:112`），且 `Rejected(_)` 里的 `Reason` 被直接丢弃。不是主体授权判定；建议后端拆码，并把 `Reason` 落进审计 |
| `POLICY_BLOCKED` | crates/metric-catalog/src/store/managed/publish.rs:274 | rejected | validation | lossy_code | 发布时快照里没有登记查询（`snapshot.queries.is_empty()`）→ `Error::Policy`。不是主体授权判定；与另两处同名但语义不同，建议后端拆码 |
| `POLICY_BLOCKED` | crates/metric-doris/src/text.rs:26 | rejected | validation | lossy_code | 查询路径：`Error::Rejected(reason)` 的 14 个 `Reason` 变体里只有 5 个有独立码（`text.rs:21-25`），其余 9 个（`UnknownEngine`、`MissingSetting`、`SettingMismatch`、`UnknownOperator`、`UnknownLineage`、`UnverifiedShape`、`LossyOperation`、`PolicyBlocked`、`UnverifiedLocal`）落到 `_ => "POLICY_BLOCKED"`。不是主体授权判定；按 §4.3 逐变体映射，审计必须落 `Reason` 变体名才能还原；建议后端拆码 |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/governance.rs:178 | rejected | validation | lossy_code | `lookup`：按 `query_id` + `source_id` + `actor` 查 `metric.query_state`（`governance.rs:168` 的 `AND (actor=$4 OR $5)`），查不到行即 `NotFound`——「不存在」与「不是你的 / 无 `cancel_others`」不可区分（P3）。清零条件：发出点能区分两者并落 `reason` |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/objects.rs:279 | rejected | validation | lossy_code | `table_version`：按 describe 授权过滤后的可见集合取第一行，空即 `NotFound`——「不可见」与「不存在」不可区分（`objects.rs:247` 的注释）（P3） |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/objects.rs:363 | rejected | validation | lossy_code | `catalog_read` 详情：按 describe 授权过滤后的结果取第一行，空即 `NotFound`——「不可见」与「不存在」不可区分（P3） |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/evolution.rs:334 | rejected | validation | lossy_code | `dependents`：条件 `!self.directory.registry` 或 `!self.in_workspace(deployment)` 写在同一个 `if` 表达式里，部署模式（registry 未启用）与工作区不符共用一个 `NotFound`（P3） |
| `NOT_FOUND` | crates/metric-catalog/src/sync.rs:275,304,398,471 | rejected | validation | lossy_code | `Registry::find(workspace, instance)`（`sync.rs:187-193`）是内存表按 `(workspace, instance)` 取值，返回 `None` 即 `NotFound`——「实例未登记」与「实例只在别的工作区」不可区分（P3） |
| `NOT_FOUND` | crates/metric-catalog/src/store/external.rs:767,806 | rejected | validation | lossy_code | 按 `run_id` + `actor` 查 `metric.sync_runs`，查不到行即 `NotFound`——「不存在」与「不是你的运行」不可区分（P3） |
| `FORBIDDEN` | crates/metric-catalog/src/store/registration.rs:122 | rejected | validation | lossy_code | `authorize_registration`：条件 `!self.principal.managed.register` 或 `!self.directory.registry` 写在同一个 `if` 表达式里，无 `register` 授权与 registry 未启用共用一个 `Forbidden`（P3） |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/objects.rs:288 | rejected | validation | lossy_code | `catalog_read`：`objects.rs:287` 的同一个 `if` 里是 `!self.directory.registry` 或 `self.principal.workspace != deployment.workspace`（析取）——部署模式（registry 未启用）与跨工作区两类条件任一即可触发，共用一个 `NotFound`（P3） |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/discovery.rs:124 | rejected | validation | lossy_code | `published` 按名查询：`PUBLISHED`（`discovery.rs:7-23`）在一次查询里同时排除已退役（`metric.retirements`）与已撤回（`events.action='revoke'`）的发布，并按 `source_id=ANY($4)` 过滤；查不到行即落到 `if name.is_some() { return Err(Error::NotFound); }`——「已撤回 / 已退役 / 未发布 / 来源未部署」不可区分，对已撤回的模型 `not_found` 是假陈述（P3） |
| `CONFLICT` | crates/metric-catalog/src/store/lifecycle.rs:123 | rejected | validation | lossy_code | `retire`：`lifecycle.rs:122` 的同一个 `if` 里是 `latest.try_get::<_, i64>(0)? != head` 或 `self.retired(&transaction, &[name]).await?`（析取）——最新修订号与 head 不符（并发修改）与模型已退役（前置状态）共用一个 `Conflict`（P3） |
| `CONFLICT` | crates/metric-catalog/src/store/external.rs:570 | rejected | validation | lossy_code | 同步领取：`external.rs:566-569` 的同一个 `if` 里是 `!row.enabled` 或 `row.generation != entry.generation` 或 `row.digest.as_deref() != Some(&entry.digest[..])`（析取）——实例未启用（前置状态）与 generation / digest 与登记不符（并发修改）共用一个 `Conflict`（P3） |

后端的授权判定今天走 401 / 403 / 404（§4.5、§4.6），上面的 `POLICY_BLOCKED` 三处都不是授权决策；`NOT_FOUND` / `FORBIDDEN` / `CONFLICT` 的混装行按 P3 记 `lossy_code`，不记 `denied` + `authz`。

### 4.3 Reason 词表（编译器）

`crates/metric-compiler/src/backend/mod.rs:153-168` 的 14 个 `Reason` 变体逐个映射，**全部 `outcome = rejected`，无一为 authz**。这一节映射的是「判定原因」；对外码的归类见 §4.2（`POLICY_BLOCKED` 在拆码前仍记 `lossy_code`）与 §5（`READ_BLOCKED` 等 5 个独立码）。每个变体的语义按变体名与产出位置推断，**语义待 Rust 后端确认**。

| Reason 变体 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `UnknownEngine` | crates/metric-compiler/src/backend/mod.rs:154 | rejected | validation | semantic_invalid | 目标引擎不是 Doris（`crates/metric-compiler/src/backend/doris.rs:8`）。语义待 Rust 后端确认 |
| `UnknownBuild` | crates/metric-compiler/src/backend/mod.rs:155 | rejected | validation | semantic_invalid | 构建号不是受支持的那一版（`backend/doris.rs:10`；`crates/metric-doris/src/policy.rs:16`）。语义待 Rust 后端确认 |
| `MissingSetting` | crates/metric-compiler/src/backend/mod.rs:156 | rejected | validation | semantic_invalid | 缺时区设置（`backend/doris.rs:12`）。语义待 Rust 后端确认 |
| `SettingMismatch` | crates/metric-compiler/src/backend/mod.rs:157 | rejected | validation | semantic_invalid | 时区不是 UTC（`backend/doris.rs:14`）。语义待 Rust 后端确认 |
| `UnknownOperator` | crates/metric-compiler/src/backend/mod.rs:158 | rejected | validation | semantic_invalid | 算子 / 操作不在能力清单里（`backend/doris.rs:5`；`backend/emitter.rs:303,324,341` 等）。语义待 Rust 后端确认 |
| `UnknownLineage` | crates/metric-compiler/src/backend/mod.rs:159 | rejected | validation | semantic_invalid | 字段 / 表的血缘解析不出来（`backend/mod.rs:237,242`；`backend/emitter.rs:231,255` 等）。语义待 Rust 后端确认 |
| `UnverifiedShape` | crates/metric-compiler/src/backend/mod.rs:160 | rejected | validation | semantic_invalid | 形状未经探测验证（`backend/doris.rs:49`）。语义待 Rust 后端确认 |
| `MissingSourceFact` | crates/metric-compiler/src/backend/mod.rs:161 | rejected | validation | semantic_invalid | 缺来源事实（`backend/mod.rs:282`；`crates/metric-doris/src/policy.rs:291,330,441`）。语义待 Rust 后端确认 |
| `LossyOperation` | crates/metric-compiler/src/backend/mod.rs:162 | rejected | validation | semantic_invalid | 近似 / 有损操作（`backend/doris.rs:19`）。语义待 Rust 后端确认 |
| `DataLoss` | crates/metric-compiler/src/backend/mod.rs:163 | rejected | validation | semantic_invalid | 会丢数据（`backend/mod.rs:278`；`crates/metric-doris/src/policy.rs:440`）。语义待 Rust 后端确认 |
| `PolicyBlocked` | crates/metric-compiler/src/backend/mod.rs:164 | rejected | validation | plan_not_licensed | 计划不获许可：能力评估结论为阻断且策略是 `RemoteOnly`（`backend/mod.rs:344`），或注册态已过期（`crates/metric-doris/src/policy.rs:263`）。许可闸门，不是主体授权。语义待 Rust 后端确认 |
| `ReadBlocked` | crates/metric-compiler/src/backend/mod.rs:165 | rejected | validation | plan_not_licensed | 读路径不获许可：`AllowLocal` 策略下目标表不可读（`backend/mod.rs:290`），或物理表名 / 来源不匹配（`backend/emitter.rs:106`；`crates/metric-doris/src/policy.rs:15`；`crates/metric-doris/src/lib.rs:163`）。许可闸门，不是主体授权。语义待 Rust 后端确认 |
| `UnverifiedCombination` | crates/metric-compiler/src/backend/mod.rs:166 | rejected | validation | semantic_invalid | 组合未经验证（`backend/mod.rs:328`；`crates/metric-doris/src/policy.rs:280,294,319,333`）。语义待 Rust 后端确认 |
| `UnverifiedLocal` | crates/metric-compiler/src/backend/mod.rs:167 | rejected | validation | semantic_invalid | 本地执行未经验证（`backend/mod.rs:294,322,331`）。语义待 Rust 后端确认 |

**要求**：将来实现行列级授权时，授权拒绝必须是**独立的 `Reason` 变体与独立的错误码**，不得被折叠进 `POLICY_BLOCKED`；`POLICY_BLOCKED` 保持「非主体授权」语义。

### 4.4 RESOURCE_LIMIT 按发出点

catalog 路由的 `Error::TooLarge` 共 15 个产生点，只有 `crates/metric-api/src/catalog/managed.rs:157` 是执行面限额，其余 14 个都是请求 / 响应体、规模或遍历预算超限。编译路径的 `ErrorCode::ResourceLimit`（`crates/metric-compiler/src/lib.rs:42,76`）经 `crates/metric-api/src/lib.rs:152-157` 归到 422（只有 `crates/metric-api/src/lib.rs:100` 是 413），语义**待 Rust 后端确认**，本轮暂按 `request_too_large` 记。

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `RESOURCE_LIMIT` | crates/metric-api/src/catalog/managed.rs:157 | failed | execution | resource_limit_rows | 条件：`DorisError::RowLimit`（执行面限额：结果行数超限）→ `Error::TooLarge` → 413。15 个产生点里唯一的执行面限额；建议后端拆码 |
| `RESOURCE_LIMIT` | crates/metric-api/src/catalog/managed.rs:157 | failed | execution | resource_limit_bytes | 条件：`DorisError::ByteLimit`（执行面限额：结果字节数超限）→ `Error::TooLarge` → 413。建议后端拆码 |
| `RESOURCE_LIMIT` | crates/metric-api/src/query.rs:147 | rejected | validation | request_too_large | 查询路由：请求体超过 `MAX_REQUEST_BYTES`（413）。与 catalog 路由的同名码语义不同；建议后端拆码 |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/lib.rs:73 | rejected | validation | request_too_large | `parse_request`：请求体超过 `MAX_REQUEST_BYTES` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/snapshot.rs:237 | rejected | validation | request_too_large | 快照序列化后超过 `MAX_REQUEST_BYTES` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/store.rs:318 | rejected | validation | request_too_large | 写入前快照文本超过 `MAX_REQUEST_BYTES` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/store/graph.rs:37 | rejected | validation | request_too_large | `bounded`：响应体超过 `MAX_REQUEST_BYTES` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/store/graph.rs:44 | rejected | validation | request_too_large | `budget`：依赖遍历的访问数 / 深度超过 `MAX_VISITS` / `MAX_DEPTH` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/store/registration.rs:178 | rejected | validation | request_too_large | 注册元数据超过 `MAX_REQUEST_BYTES - 512` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/store/managed/query.rs:76 | rejected | validation | request_too_large | `authorize_scoped_sql`：SQL 超过 `MAX_SQL_BYTES` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/store/managed/query.rs:132 | rejected | validation | request_too_large | `authorize_sql`：SQL 超过 `MAX_SQL_BYTES` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/store/managed/discovery.rs:154 | rejected | validation | request_too_large | 模型详情响应体超过 `MAX_REQUEST_BYTES` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/store/managed/evolution.rs:413 | rejected | validation | request_too_large | 依赖数超过 `MAX_DEPENDENTS` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/store/managed/evolution.rs:492 | rejected | validation | request_too_large | 依赖响应体超过 `MAX_REQUEST_BYTES` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/store/managed/objects.rs:201 | rejected | validation | request_too_large | 表详情响应体超过 `MAX_REQUEST_BYTES` |
| `RESOURCE_LIMIT` | crates/metric-catalog/src/store/managed/objects.rs:358 | rejected | validation | request_too_large | 列表结果超过 `filter.limit` 或响应体超过 `MAX_REQUEST_BYTES` |
| `RESOURCE_LIMIT` | crates/metric-api/src/catalog.rs:373 | rejected | validation | request_too_large | 路由层读取请求体超过 `MAX_REQUEST_BYTES` |
| `RESOURCE_LIMIT` | crates/metric-api/src/lib.rs:100 | rejected | validation | request_too_large | 编译 / 评估路由：请求体超过 256 KiB（413）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/contract.rs:71 | rejected | validation | request_too_large | `check_request_size`：请求体超过 `MAX_REQUEST_BYTES`（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/query.rs:322 | rejected | validation | request_too_large | 查询 `limit` 超过 `MAX_LIMIT`（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/definition.rs:124 | rejected | validation | request_too_large | 表列数超过 `MAX_COLUMNS`（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/sql.rs:404 | rejected | validation | request_too_large | `check_size`：SQL 超过 `MAX_SQL_BYTES`（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/sql.rs:415 | rejected | validation | request_too_large | `depth_error`：AST 深度超过上限（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/sql_source.rs:210 | rejected | validation | request_too_large | `depth_limit`：嵌套深度超过上限（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/sql_source.rs:467 | rejected | validation | request_too_large | CTE 数超过 `MAX_CTES`（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/sql_source.rs:584 | rejected | validation | request_too_large | 列数超过 `MAX_COLUMNS`（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/metric_view.rs:172 | rejected | validation | request_too_large | 条目数达到 `MAX_ITEMS`（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/metric_view.rs:254 | rejected | validation | request_too_large | `check_size`：定义文本超过 `MAX_DEFINITION_BYTES`（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/definition/derived.rs:22 | rejected | validation | request_too_large | `charge`：派生展开节点数超过 `MAX_EXPANSION`（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-compiler/src/definition/derived.rs:151 | rejected | validation | request_too_large | 派生深度超过 `MAX_AST_DEPTH`（422）。待 Rust 后端确认语义 |
| `RESOURCE_LIMIT` | crates/metric-interop/src/document.rs:65 | rejected | validation | request_too_large | `limit()`：文档节点数 / 嵌套层数 / 字节数超过上限（调用点 `document.rs:94,97,146`；422）。待 Rust 后端确认语义 |
| `ROW_LIMIT` | crates/metric-doris/src/text.rs:39 | failed | execution | resource_limit_rows | 查询路径：结果行数超限，502（`crates/metric-api/src/query.rs:58-67`） |
| `BYTE_LIMIT` | crates/metric-doris/src/text.rs:40 | failed | execution | resource_limit_bytes | 查询路径：结果字节数超限，502 |

### 4.5 NOT_FOUND 按发出点

后端的 `Error::NotFound`（`crates/metric-catalog/src/lib.rs:53`）对外一律是 `NOT_FOUND` / 404（`crates/metric-api/src/catalog.rs:107`）。按发出点的实际代码分三类（INV-11 的后端实例）：

- **授权隐藏**（P2）：条件是显式的调用者谓词（工作区不符、access 列表不含、无 describe 授权）→ `(denied, authz, not_authorized)`，对外响应仍是 404。
- **真不存在 / 状态 / 模式 / 校验**（P4 / P5 / 实际判空）：资源确实不存在记 `not_found`；功能 / 服务未启用或未配置记 `unsupported_operation`；请求本身不合法记 `invalid_request`；状态不符记 `invalid_state`。
- **混装**（P3）：发出点是一次查询或一个结果判空，不可见与不存在无法区分 → `(rejected, validation, lossy_code)`，在 §4.2。

**授权隐藏 → `(denied, authz, not_authorized)`，即使对外响应是 404**

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `NOT_FOUND` | crates/metric-catalog/src/lib.rs:201 | denied | authz | not_authorized | `Principal::model()`：主体带 access 列表且模型不在 `access.models` 里——显式的调用者谓词（P2）。调用点（`?` 直接传播 `Error::NotFound`）：`crates/metric-catalog/src/store.rs:185`、`store/managed.rs:375`、`store/managed/discovery.rs:59`、`store/managed/governance.rs:180,300,365`、`store/managed/publish.rs:192`、`store/managed/query.rs:95,116,137,206`。`Principal::definition()`（`lib.rs:205-212`）先调 `model()`，调用点 `store.rs:169,276`、`store/lifecycle.rs:75`、`store/graph.rs:151`。`store/graph.rs:243` 把它改写成 `Error::Forbidden`（§4.6）；`store/managed/governance.rs:46` 只用 `is_ok()` 判真假，不产生错误 |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/query.rs:186 | denied | authz | not_authorized | `admit`：`query.model.workspace() != self.principal.workspace`，显式的跨工作区判断（P2），对外 404 |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/objects.rs:265 | denied | authz | not_authorized | `table_version`：主体的 describe 授权集合为空（`ids.is_empty()`），显式的调用者谓词（P2） |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/objects.rs:307 | denied | authz | not_authorized | `catalog_read`：详情请求且主体的 describe 授权集合为空，显式的调用者谓词（P2）；列表请求同条件抛 `Forbidden`（§4.6） |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed.rs:330 | denied | authz | not_authorized | `authorize_managed`：`self.principal.workspace != deployment.workspace`，显式的跨工作区判断（P2）；几乎所有受管操作都先过这一关 |
| `NOT_FOUND` | crates/metric-catalog/src/store/registration.rs:119 | denied | authz | not_authorized | `authorize_registration`：`!self.in_workspace(deployment)`，显式的跨工作区判断（P2） |

**要求**：这些发出点的事件 `reason` 字段必须取「隐藏原因」的独立值（如工作区不符、access 列表不含、无 describe 授权、非归属人），不得沿用 `NotFound`，否则事件无法与真不存在区分。

**真不存在 / 状态 / 模式 / 校验**

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/query.rs:93 | rejected | state | not_found | `authorize_scoped_sql`：确切结构（`query.rs:89-97`）是外层 `if self.directory.registry { … } else { … }`，`return Err(Error::NotFound)` 只在 registry 未启用的 `else` 分支里；内层同一个 `if` 的条件是 `parts.len() != 1` 或 `model.catalog() != "local"` 或 `model.schema() != "default"`（析取），三个条件同属「名称不是单段 `local.default`」一类；有效条件是「registry 未启用 **且** 名称不是单段 `local.default`」的合取，非 registry 模式下目录里只有 `local.default`，该名称确实不存在，不算混装 |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/query.rs:151 | rejected | state | unsupported_operation | `storage_name`：目录未启用 registry——功能未启用（P4） |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/query.rs:170 | rejected | state | not_found | `storage_name`：命名对象表里没有该模型 |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/query.rs:208 | rejected | state | invalid_state | `admit`：模型已退役（`self.retired(...)`），状态不符，不是「不存在」 |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/query.rs:213 | rejected | state | not_found | `admit`：没有当前发布记录 |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/query.rs:231 | rejected | state | not_found | `admit`：指定的历史发布记录不存在 |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/query.rs:250 | rejected | state | not_found | `admit`：快照里没有这个登记查询名 |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/governance.rs:318 | rejected | state | not_found | `revoke`：没有该发布记录 |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/evolution.rs:261 | rejected | state | not_found | 对象版本行不存在 |
| `NOT_FOUND` | crates/metric-catalog/src/store/managed/publish.rs:221 | rejected | state | not_found | 回滚目标的前一发布不存在 |
| `NOT_FOUND` | crates/metric-catalog/src/store.rs:193 | rejected | state | not_found | 指定修订不存在 |
| `NOT_FOUND` | crates/metric-catalog/src/domain.rs:241 | rejected | state | not_found | 对象索引里没有该名字 / 类型 |
| `NOT_FOUND` | crates/metric-catalog/src/ddl.rs:171 | rejected | state | unsupported_operation | 目录未启用 lifecycle——功能未启用（P4） |
| `NOT_FOUND` | crates/metric-catalog/src/store/references.rs:31 | rejected | state | unsupported_operation | 目录未启用 registry——功能未启用（P4） |
| `NOT_FOUND` | crates/metric-catalog/src/store/references.rs:72 | rejected | state | not_found | 来源表行不存在 |
| `NOT_FOUND` | crates/metric-catalog/src/store/external.rs:517,565,756,797,861 | rejected | state | not_found | 外部实例行不存在（按 workspace + instance 查，不带主体过滤） |
| `NOT_FOUND` | crates/metric-catalog/src/store/external.rs:750,791 | rejected | validation | invalid_request | `run_id` 不是合法 UUID——请求本身不合法（P5） |
| `NOT_FOUND` | crates/metric-catalog/src/store/external.rs:1022 | rejected | state | invalid_state | 已提交引用列表为空——状态不符 |
| `NOT_FOUND` | crates/metric-api/src/catalog.rs:277,301,324,349,384,405,422,427 | rejected | state | unsupported_operation | 受管服务未配置（`service.managed` 为空）——部署模式（P4） |
| `NOT_FOUND` | crates/metric-api/src/catalog/external.rs:104 | rejected | validation | invalid_request | 路径前缀不匹配——请求本身不合法（P5） |

判定依据：条件是显式 `if` 的调用者谓词（工作区不符、access 列表为空、无 describe 授权、归属人的显式判断）按 P2 记授权隐藏；条件是一次查询或一个结果判空（不可见与不存在无法区分）按 P3 记 `lossy_code`（§4.2）；功能 / 服务未启用或未配置按 P4 记 `unsupported_operation`；请求本身不合法按 P5 记 `invalid_request`。混装行的清零条件：发出点能区分「不可见」与「不存在」（独立 `Reason` 变体或判定字段）并落进审计的 `reason` 列，只补 `reason` 列不够。

`Error::NotFound` 被改写成别的码的地点（不产生 `NOT_FOUND`，列在这里备查）：`store.rs:293`、`store/lifecycle.rs:86` 改写成 `Error::Conflict`（§4.7）；`store/graph.rs:110` 改写成 `Error::Model`；`store/managed/evolution.rs:322` 吞成 `Ok(None)`（§4.8）。

### 4.6 401 / 403 按发出点

401 / 403 的全部发出点。按 P1（INV-15），不是主体授权判定的发出点不记 `denied` + `authz`：命名 / 路径 / 部署支持范围记 `invalid_request`，未启用 / 未配置记 `unsupported_operation`，状态闸门记 `invalid_state`，同一表达式混装两类条件记 `lossy_code`（§4.2）。

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `UNAUTHORIZED` | crates/metric-catalog/src/lib.rs:327 | unauthenticated | authn | credential_invalid | `authenticate`：凭据摘要不在 `identities` 里 |
| `UNAUTHORIZED` | crates/metric-api/src/query.rs:92 | unauthenticated | authn | credential_invalid | 查询路由：缺 Bearer、与共享凭据不符，或带多个 `Authorization` 头 |
| `FORBIDDEN` | crates/metric-catalog/src/lib.rs:209 | denied | authz | forbidden | `Principal::definition()`：`access.read` 为假 |
| `FORBIDDEN` | crates/metric-catalog/src/snapshot.rs:134 | denied | authz | forbidden | 快照里的来源不都在主体的来源集合里 |
| `FORBIDDEN` | crates/metric-catalog/src/sync.rs:296 | denied | authz | forbidden | `external`：无 `sync` 授权（审计路径需 `audit`） |
| `FORBIDDEN` | crates/metric-catalog/src/sync.rs:384 | denied | authz | forbidden | 无 `external` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/sync.rs:463 | denied | authz | forbidden | 无 `audit` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store.rs:140 | denied | authz | forbidden | `list`：`access.discover` 为假 |
| `FORBIDDEN` | crates/metric-catalog/src/store.rs:270 | denied | authz | forbidden | 主体没有写权限（`principal.write`） |
| `FORBIDDEN` | crates/metric-catalog/src/store/graph.rs:100 | denied | authz | forbidden | 依赖模型不在 access 列表里（`model()` 的 `NotFound` 改写成 `Forbidden`） |
| `FORBIDDEN` | crates/metric-catalog/src/store/graph.rs:153 | denied | authz | forbidden | `check`：无写权限 |
| `FORBIDDEN` | crates/metric-catalog/src/store/graph.rs:243 | denied | authz | forbidden | 上游模型不在 access 列表里（同上改写） |
| `FORBIDDEN` | crates/metric-catalog/src/store/registration.rs:102 | rejected | validation | invalid_request | 注册名的 catalog / schema 不是 `local.default`——命名约束，请求本身不合法（P5），不是主体授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed.rs:336 | denied | authz | forbidden | `authorize_managed`：部署的来源不在主体 `sources` 里 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed.rs:346 | denied | authz | forbidden | `authorize_source`：来源不在主体 `sources` 里 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed.rs:381 | denied | authz | forbidden | 无 `publish` 也无 `rollback` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/lifecycle.rs:73 | denied | authz | forbidden | `retire`：无写权限或无 `retire` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/evolution.rs:351 | denied | authz | forbidden | 主体没有 access 列表 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/discovery.rs:27 | denied | authz | forbidden | `capabilities`：主体没有 access 列表 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/discovery.rs:49 | denied | authz | forbidden | `discover`：主体没有 access 列表 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/discovery.rs:51 | denied | authz | forbidden | 无 `execute` 授权，或按名列举时 `access.discover` 为假 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/objects.rs:255 | denied | authz | forbidden | `table_version`：主体没有 access 列表 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/objects.rs:290 | denied | authz | forbidden | `catalog_read`：主体没有 access 列表 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/objects.rs:309 | denied | authz | forbidden | 列表请求且主体没有任何 discover 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/governance.rs:147 | rejected | state | invalid_state | `check_publication`：该发布已被 revoke——状态闸门，不是主体授权（P1）；与 `query.rs:227` 同映射（P6） |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/governance.rs:161 | denied | authz | forbidden | `lookup`：无 `execute` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/governance.rs:302 | denied | authz | forbidden | `revoke`：无 `revoke` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/governance.rs:352 | denied | authz | forbidden | `recover`：无 `recover` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/governance.rs:381 | denied | authz | forbidden | `audit`：无 `audit` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/publish.rs:200 | denied | authz | forbidden | 无 `publish` / `rollback` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/query.rs:72 | denied | authz | forbidden | `authorize_scoped_sql`：无 `execute` 或无 `sql` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/query.rs:109 | denied | authz | forbidden | `authorize_query`：无 `execute` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/query.rs:128 | denied | authz | forbidden | `authorize_sql`：无 `execute` 或无 `sql` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/query.rs:183 | denied | authz | forbidden | `admit`：无 `execute`，或非登记查询且无 `sql` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/query.rs:217 | denied | authz | forbidden | `admit`：请求历史发布但无 `historical` 授权 |
| `FORBIDDEN` | crates/metric-catalog/src/store/managed/query.rs:227 | rejected | state | invalid_state | `admit`：请求的发布已被撤回——状态闸门，不是主体授权（P1）；与 `governance.rs:147` 同映射（P6） |
| `FORBIDDEN` | crates/metric-api/src/catalog/managed.rs:192 | rejected | state | unsupported_operation | 注册时受管目录没有 discovery——配置缺失（P4），不是主体授权 |
| `FORBIDDEN` | crates/metric-api/src/catalog/managed.rs:195 | rejected | validation | invalid_request | 注册的连接 / 路径不在已发现的目录里——比对的是目录自身的 `Discovery`（`managed.rs:44-48`，来自部署配置 `ManagedSetup`，不带主体过滤），超出部署支持范围（P5），不是主体授权 |
| `FORBIDDEN` | crates/metric-api/src/catalog/managed.rs:208 | rejected | state | unsupported_operation | 校验时受管目录没有 discovery——配置缺失（P4），不是主体授权 |
| `FORBIDDEN` | crates/metric-api/src/query.rs:98 | rejected | validation | invalid_request | 查询路由：数据源不是 `local`——超出部署支持范围（P5），不是主体授权 |

`crates/metric-db-host/src/lib.rs:99,123` 的 `Error::Forbidden` 是另一个错误类型（主机解析：地址不是回环 / 私网），在 `crates/metric-catalog/src/lib.rs:241` 被改写成 `Error::Invalid`，不会发出 `FORBIDDEN`。

### 4.7 CONFLICT 按发出点

`Error::Conflict` 没有一处是授权判定。按 P7 按发出点分三类：重名 / 标识重复 / 并发修改（generation、hash、修订号与预期不符）/ 存储契约或快照不一致 / 幂等重放不一致或缺失 / 插入冲突 → `(rejected, state, conflict)`，本节 33 行；对象处于不允许该操作的前置状态（已退役、仍有依赖被引用、有活跃查询或运行、不可取消、租约里没有该待办、没有当前版本）→ `(rejected, state, invalid_state)`，本节 9 行；同一 `if` 表达式混装两类条件 → `(rejected, validation, lossy_code)`，2 行，在 §4.2。

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `CONFLICT` | crates/metric-catalog/src/store.rs:102 | rejected | state | conflict | 已登记来源表的名字 / 列与快照不一致（存储契约不符） |
| `CONFLICT` | crates/metric-catalog/src/store.rs:129 | rejected | state | conflict | 已存 `source_versions.table_contract` 与快照不符 |
| `CONFLICT` | crates/metric-catalog/src/store.rs:247 | rejected | state | conflict | 幂等重放：同一 `request_key` 的 `request_hash` 不一致 |
| `CONFLICT` | crates/metric-catalog/src/store.rs:293 | rejected | state | conflict | 非 create 写入时 head 修订读不到（`NotFound` 改写成 `Conflict`） |
| `CONFLICT` | crates/metric-catalog/src/store.rs:356 | rejected | state | conflict | 重放记录缺失（并发下重放结果为空） |
| `CONFLICT` | crates/metric-catalog/src/domain.rs:228 | rejected | state | conflict | 对象名重复 |
| `CONFLICT` | crates/metric-catalog/src/domain.rs:231 | rejected | state | conflict | 对象标识重复 |
| `CONFLICT` | crates/metric-catalog/src/sync.rs:412 | rejected | state | conflict | 扫描期间批次序号已变（与预期不符） |
| `CONFLICT` | crates/metric-catalog/src/store/registry.rs:88 | rejected | state | conflict | 依赖边写入条数与快照不符 |
| `CONFLICT` | crates/metric-catalog/src/store/registry.rs:147 | rejected | state | invalid_state | 加锁时有活跃查询（admitted / running / cancelling / pending_review）——前置状态（P7） |
| `CONFLICT` | crates/metric-catalog/src/store/registry.rs:161 | rejected | state | invalid_state | 仍有来源被引用——前置状态（P7） |
| `CONFLICT` | crates/metric-catalog/src/store/registry.rs:224 | rejected | state | conflict | 已存来源定义与快照里的定义不一致 |
| `CONFLICT` | crates/metric-catalog/src/store/registry.rs:253 | rejected | state | conflict | 修订的校验和 / workspace / 名称 / actor 与存储不符 |
| `CONFLICT` | crates/metric-catalog/src/store/registry.rs:257 | rejected | state | conflict | 快照反序列化后再序列化与原文不一致 |
| `CONFLICT` | crates/metric-catalog/src/store/lifecycle.rs:66 | rejected | state | invalid_state | `ensure_active`：模型或其依赖已退役——前置状态（P7）；与 `query.rs:208` 同映射（P6） |
| `CONFLICT` | crates/metric-catalog/src/store/lifecycle.rs:86 | rejected | state | conflict | head 修订读不到（`NotFound` 改写成 `Conflict`） |
| `CONFLICT` | crates/metric-catalog/src/store/lifecycle.rs:114 | rejected | state | conflict | 幂等重放记录的状态不是成功 |
| `CONFLICT` | crates/metric-catalog/src/store/external.rs:482 | rejected | state | conflict | 实例 generation 与预期不符（并发修改） |
| `CONFLICT` | crates/metric-catalog/src/store/external.rs:607 | rejected | state | conflict | 同一 run 的请求哈希不一致 |
| `CONFLICT` | crates/metric-catalog/src/store/external.rs:614 | rejected | state | invalid_state | 同一 run 仍在运行且租约未过期（`external.rs:609-614`）——前置状态（P7），与 `external.rs:675` 同映射；`external.rs:607` 的请求哈希不一致仍是 conflict |
| `CONFLICT` | crates/metric-catalog/src/store/external.rs:675 | rejected | state | invalid_state | 已有运行中的同步且仍存活——前置状态（P7） |
| `CONFLICT` | crates/metric-catalog/src/store/external.rs:1026 | rejected | state | conflict | 头行的 generation / digest 与登记不符 |
| `CONFLICT` | crates/metric-catalog/src/store/registration.rs:142 | rejected | state | conflict | 幂等重放：`request_hash` 不一致 |
| `CONFLICT` | crates/metric-catalog/src/store/registration.rs:206 | rejected | state | conflict | `expected_version` 与当前版本不符 |
| `CONFLICT` | crates/metric-catalog/src/store/registration.rs:210 | rejected | state | conflict | 当前版本没有来源标识 |
| `CONFLICT` | crates/metric-catalog/src/store/registration.rs:221 | rejected | state | conflict | 连接 / 路径 / `database_id` / `table_id` 与上一版本不同 |
| `CONFLICT` | crates/metric-catalog/src/store/registration.rs:228 | rejected | state | conflict | 版本号溢出 |
| `CONFLICT` | crates/metric-catalog/src/store/registration.rs:242 | rejected | state | invalid_state | 追加模式下没有当前版本——前置状态（P7） |
| `CONFLICT` | crates/metric-catalog/src/store/graph.rs:172 | rejected | state | conflict | 最新修订号与 head 不符（并发修改） |
| `CONFLICT` | crates/metric-catalog/src/store/graph.rs:199 | rejected | state | conflict | 已存 `table_contract` 与候选不一致 |
| `CONFLICT` | crates/metric-catalog/src/store/managed/query.rs:277 | rejected | state | conflict | 准入记录插入冲突（同一 query_id 已存在） |
| `CONFLICT` | crates/metric-catalog/src/store/managed/governance.rs:223 | rejected | state | conflict | `mark`：事件插入冲突（同一动作已记录） |
| `CONFLICT` | crates/metric-catalog/src/store/managed/governance.rs:253 | rejected | state | invalid_state | `cancel`：查询不处于可取消状态（未激活，或状态不是 admitted / running / cancelling）——前置状态（P7） |
| `CONFLICT` | crates/metric-catalog/src/store/managed/governance.rs:327 | rejected | state | conflict | `revoke`：事件插入冲突（已撤销） |
| `CONFLICT` | crates/metric-catalog/src/store/managed/governance.rs:358 | rejected | state | invalid_state | `recover`：租约里没有这个待恢复的查询——前置状态（P7） |
| `CONFLICT` | crates/metric-catalog/src/store/managed/publish.rs:134 | rejected | state | conflict | 幂等重放：`action.hash` 不一致 |
| `CONFLICT` | crates/metric-catalog/src/store/managed/publish.rs:208 | rejected | state | invalid_state | 模型已退役——前置状态（P7）；与 `query.rs:208` 同映射（P6） |
| `CONFLICT` | crates/metric-catalog/src/store/managed/publish.rs:212 | rejected | state | conflict | 当前发布号与 `expected` 不符且没有重放记录 |
| `CONFLICT` | crates/metric-catalog/src/store/managed/publish.rs:234 | rejected | state | conflict | 发布输入的 revision / binding_version 不高于当前值 |
| `CONFLICT` | crates/metric-catalog/src/store/managed/publish.rs:358 | rejected | state | conflict | 提交前 generation / 发布号与 `expected` 不符且没有重放记录 |
| `CONFLICT` | crates/metric-catalog/src/store/managed/publish.rs:408 | rejected | state | conflict | 发布事件插入冲突且没有重放记录 |
| `CONFLICT` | crates/metric-api/src/catalog/managed.rs:364 | rejected | state | conflict | 查询 ID 重复（`Admission::Duplicate`） |

### 4.8 审计缺口

这些位置不产生错误事件，或事件缺列，是审计缺口而不是映射行。

| 缺口 | 位置 | 现状 | 要求 |
|---|---|---|---|
| 失败审计只写 5 列 | crates/metric-catalog/src/store/managed/governance.rs:393-415 | `record_failure` 只写 `workspace` / `actor` / `action` / `outcome` / `duration_ms`，`reason` / `query_id` / `name` 全为 NULL；调用点 `crates/metric-api/src/catalog.rs:449`，写入失败只累加 `audit_failures`（`crates/metric-api/src/catalog/managed.rs:455`） | 补列必须**同时**含 `reason`（枚举变体名）与 `error_code`，缺一则 §4.2 的 `lossy_code` 无法清零 |
| 查询路径无审计写入 | crates/metric-api/src/query.rs:58-67 | 查询路由与执行器只回错误响应，整个文件没有 events 写入 | 查询路径的失败必须落审计事件，字段与 catalog 路由一致 |
| 吞掉 `NotFound` / `Forbidden` | crates/metric-catalog/src/store/managed/evolution.rs:322 | `visible_definition` 把 `Error::NotFound` 与 `Error::Forbidden` 都吞成 `Ok(None)`：授权隐藏与不存在都不产生事件 | 必须先补判定再决定：授权隐藏记 `denied` + `authz`，不存在记 `rejected` + `state`；现状不产生事件，是审计缺口 |

## 5. 附录：后端查询路由与执行器的其余码（任务范围外，顺带枚举）

查询路由 `POST/DELETE /v1/query/{source}/{id}` 是后端真正执行数据访问的地方，现状**完全不写审计**（`crates/metric-api/src/query.rs` 内无 events 写入，见 §4.8），因此一并列出。`crates/metric-doris/src/text.rs:26` 的 `POLICY_BLOCKED`（9 个 `Reason` 变体折叠成一个码）不在本表，见 §4.2。

| 现有码 | 位置 | outcome | error_class | error_code | 说明 |
|---|---|---|---|---|---|
| `UNAUTHORIZED` | crates/metric-api/src/query.rs:92 | unauthenticated | authn | credential_invalid | 单一共享凭据缺失或不匹配 |
| `INVALID_REQUEST` | crates/metric-api/src/query.rs:95 | rejected | validation | invalid_request | 路径解析失败 |
| `INVALID_REQUEST` | crates/metric-api/src/query.rs:112 | rejected | validation | invalid_request | 请求体不是 JSON |
| `INVALID_REQUEST` | crates/metric-api/src/query.rs:153 | rejected | validation | invalid_request | 请求体读取失败 |
| `FORBIDDEN` | crates/metric-api/src/query.rs:98 | rejected | validation | invalid_request | 数据源不是 `local`——超出部署支持范围（P5）；同 §4.6 |
| `INVALID_QUERY_ID` | crates/metric-api/src/query.rs:103 | rejected | validation | invalid_query_id | 同 §4.1 |
| `QUERY_NOT_FOUND` | crates/metric-api/src/query.rs:132 | rejected | state | not_found | 注册表里没有这个查询 ID |
| `RESOURCE_LIMIT` | crates/metric-api/src/query.rs:147 | rejected | validation | request_too_large | 请求体超过 `MAX_REQUEST_BYTES`（413）；同 §4.4 |
| `CANCEL_UNCONFIRMED` | crates/metric-api/src/query.rs:171 | rejected | state | invalid_state | 取消未确认（准入闸门 `Admission::Blocked`）；503 是状态码，不改变判定性质 |
| `DUPLICATE_QUERY_ID` | crates/metric-api/src/query.rs:179 | rejected | state | conflict | 查询 ID 重复 |
| `QUERY_BUSY` | crates/metric-api/src/query.rs:187 | rejected | state | invalid_state | 并发槽满（`Admission::Busy`） |
| `INTERNAL_ERROR` | crates/metric-api/src/query.rs:74 | failed | execution | internal_error | 注册表锁中毒等内部错误 |
| `SOURCE_CONFIGURATION` | crates/metric-doris/src/text.rs:17 | rejected | validation | semantic_invalid | 编译阶段：数据源配置错误 |
| `INVALID_REQUEST` | crates/metric-doris/src/text.rs:18 | rejected | validation | invalid_request | 编译阶段请求非法 |
| `DATA_LOSS` | crates/metric-doris/src/text.rs:21 | rejected | validation | semantic_invalid | 编译器语义拒绝：会丢数据 |
| `MISSING_SOURCE_FACT` | crates/metric-doris/src/text.rs:22 | rejected | validation | semantic_invalid | 编译器语义拒绝：缺来源事实 |
| `READ_BLOCKED` | crates/metric-doris/src/text.rs:23 | rejected | validation | plan_not_licensed | `Reason::ReadBlocked` 的独立码（`crates/metric-doris/src/policy.rs:15` 的 `DENIED`、`crates/metric-doris/src/lib.rs:163`）：读路径不获许可，是许可闸门不是主体授权；按 §4.3 记 `plan_not_licensed` |
| `UNKNOWN_BUILD` | crates/metric-doris/src/text.rs:24 | rejected | validation | semantic_invalid | 编译器语义拒绝：构建未知 |
| `UNVERIFIED_COMBINATION` | crates/metric-doris/src/text.rs:25 | rejected | validation | semantic_invalid | 编译器语义拒绝：组合未验证 |
| `UNSUPPORTED_TYPE` | crates/metric-doris/src/text.rs:32 | rejected | validation | — | 编译阶段遇到不支持的类型；词表无对应码 |
| `QUERY_FAILED` | crates/metric-doris/src/text.rs:33 | failed | execution | backend_failed | 执行器查询失败 |
| `TIMEOUT` | crates/metric-doris/src/text.rs:34 | timeout | execution | timeout | 执行器超时 |
| `OVERFLOW` | crates/metric-doris/src/text.rs:35 | failed | execution | — | 算术溢出；词表无对应码 |
| `DIVIDE_BY_ZERO` | crates/metric-doris/src/text.rs:36 | failed | execution | — | 除零；词表无对应码 |
| `SCHEMA_MISMATCH` | crates/metric-doris/src/text.rs:37 | failed | execution | — | 结果与模式不符；词表无对应码 |
| `INVALID_VALUE` | crates/metric-doris/src/text.rs:38 | failed | execution | — | 取值编码失败；词表无对应码 |
| `ROW_LIMIT` | crates/metric-doris/src/text.rs:39 | failed | execution | resource_limit_rows | 同 §4.4；502 |
| `BYTE_LIMIT` | crates/metric-doris/src/text.rs:40 | failed | execution | resource_limit_bytes | 同 §4.4；502 |
| `CANCELLED` | crates/metric-doris/src/text.rs:41 | cancelled | execution | — | 同 §4 的 `CANCELLED` |
| `CANCEL_UNCONFIRMED` | crates/metric-doris/src/text.rs:42 | rejected | state | invalid_state | 执行器侧：取消未确认 |
| `CONNECTION_FAILED` | crates/metric-doris/src/text.rs:30 | failed | execution | backend_failed | 执行器连接失败 |
| `SESSION_FAILED` | crates/metric-doris/src/text.rs:31 | failed | execution | backend_failed | 执行器会话失败 |

## 6. 无码错误面与建议后端拆码

### 6.1 无码错误面

这些错误面**有拒绝/失败发生但没有码**，按 INV-12 记 `error_class = unclassified`，并计入 `events_unclassified_total`。`outcome` 列按来源填（§1 规则 3）：取值必须属于 INV-06 的 `allowed_outcomes`。这一节清空的过程就是补码的过程。

| 错误面 | 位置 | outcome | error_class | error_code 原文 / summary 引用 | 要求 |
|---|---|---|---|---|---|
| 智能体工具的拒绝文本 | src/genie/tools/sql_tools.py:44,48,50 | denied / rejected / failed | unclassified | `error_code_raw`：工具回给模型的 `ERROR: …` 文本原文（guard 拒绝、超时、数据库错误都变成同一句文本） | 必须补码：guard 拒绝按 `reason` 判 `denied` / `rejected`（`sql_guard.py:50-94`），超时与数据库错误记 `failed`；按 `reason` 或执行结果落结构化码，不能靠文本分类 |
| 旧接口缺身份请求头 | src/genie/api/common.py:75-76 | unauthenticated | unclassified | `error_code_raw`：无（响应体只有 `{"detail": [...]}`，状态码 422）；以 `summary_ref` 记请求路径与状态码 | 必须补码：语义上是 `unauthenticated` / `authn` / `missing_identity`，但当前无法按码判定 |
| 旧接口的未捕获异常 | src/genie/api/common.py:98-99 | failed | unclassified | `error_code_raw`：无（框架默认 500，响应体无 `code`）；以 `summary_ref` 记请求路径 | 必须补码：语义上是 `failed` / `execution` / `internal_error` |
| 问数 / Genie Code 的流式错误事件 | src/genie/chat/service.py:392；src/genie/code/agent.py:133,305,329；src/genie/code/service.py:163 | failed | unclassified | `error_code_raw`：SSE 事件里 `error` 的自由文本原文（问数来自 `src/genie/session/stream.py:136,145` 的工具 `ERROR:` 文本；Genie Code 是 `step.error`） | 必须补码：流式事件要带结构化码。默认记 `failed`；来源是 guard 拒绝时按 `reason` 判 `denied` / `rejected`（带错误体的 2xx 按来源判，见 §1 规则 6） |

审计记录的 `summary` 自由文本（`src/genie/workspace/audit.py:57-65`）不是错误面，是一个字段：现状唯一的拒绝留痕，实测含表名与查询片段。它不能作为分类依据，补码后应改落结构化码。

### 6.2 建议后端拆码

| 现有码 | 位置 | 现状 | 建议 |
|---|---|---|---|
| `POLICY_BLOCKED` | crates/metric-api/src/catalog/managed.rs:154；crates/metric-catalog/src/store/managed/publish.rs:274；crates/metric-doris/src/text.rs:26 | 已映射为 `lossy_code`（§4.2）：目录路径 `managed.rs:154` 丢 `Reason`（三种 Doris 情形共用一码），`publish.rs:274` 是「快照里没有登记查询」，查询路径 `text.rs:26` 把 9 个 `Reason` 变体折叠成一个码；三处都不是主体授权判定 | 三处各拆独立码，并把 `Reason` 变体名落进审计；将来实现行列级授权时，授权拒绝必须是独立的 `Reason` 变体与独立的错误码，不得折叠进 `POLICY_BLOCKED` |
| `RESOURCE_LIMIT` | crates/metric-api/src/catalog/managed.rs:157；crates/metric-api/src/query.rs:147；crates/metric-api/src/catalog.rs:110 | 已按发出点映射（§4.4）：catalog 413 的 15 个 `Error::TooLarge` 产生点里只有 `managed.rs:157` 是执行面限额（结果行 / 字节超限），其余 14 个是请求 / 响应体、规模或遍历预算超限；查询路由 `query.rs:147` 是请求体超限 | 拆成 `RESULT_ROW_LIMIT` / `RESULT_BYTE_LIMIT`（`execution`）与 `REQUEST_TOO_LARGE`（`validation`） |
| `CONFLICT` | crates/metric-api/src/catalog.rs:108 | 已按 P7 映射（§4.7）：42 个发出点里 33 行 `conflict`（重名 / 标识重复 / 并发修改 / 存储契约或快照不一致 / 幂等重放不一致或缺失 / 插入冲突）、9 行 `invalid_state`（前置状态：已退役、仍有来源被引用、有活跃查询或运行、不可取消、租约里没有该待办、没有当前版本），另 2 行同一表达式混装记 `lossy_code`（§4.2）；没有一处是授权判定 | 仍建议后端按子语义拆码：并发 / 重放 / 插入冲突类 → `state` / `conflict`，前置状态类 → `state` / `invalid_state`，混装的两个发出点先拆分支 |
