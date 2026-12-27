# 平台审计与后端审计统一方案草案

> 用途：给「安全与治理工程师」做会签输入。**只读调研产物 + 方案草案**。状态：草案，随 PR 入库、不合入 main；§7.2 的待裁决项仍未定。
> 调研基线：本工作区 `jimmylu/sec-authz-audit` @ `5412fa8`（Merge PR #7）。
> 背景材料：`/Users/jimmylu/orca/workspaces/data_agent/bobtail/docs/agent/architecture/architecture-draft.md` §1.2、§5.4（"平台审计（JSONL）与后端审计（`/v1/assets/audit`）是两套，治理页只看得到前者"）、`docs/decisions/007-process-and-mode-boundaries.md`（ADR-007，草案）、`docs/PROJECT.md`、`specs/041-service-governance/spec.md`、`openspec/specs/governance/spec.md`、`docs/operations.md`、`docs/integration.md`。
> 写法约定：**【事实】**＝本基线代码直接读到，给 `文件路径:行号`；**【推断】**＝由事实推出、未执行验证；**【未验证】**＝需跑一次才能确认；**【实测】**＝另一工作区已执行并记录在 `verification-results.md` 的结果。方案部分（§4）里已定的口径注明来源，仍需裁决的集中在 §7.2。
>
> **修订（2026-12-26）**：按项目经理采纳的安全侧 12 项裁决与三项待定项重写了 §4（字段命名统一、invariants、可靠性三分法、留存 30 / 180 天、SQL 指纹、L0 / L1 访问边界、`/metrics` 与日志口径、401 / 403 / 422 / 5xx 全进审计），按实测更正了 §5.2 C8 与 §6，并把 §7 拆成「已定」与「仍需裁决」。§1–§3、§5 描述的现状与原有 `文件:行号` 依据保持不变。

---

## 0. 结论速览

| # | 结论 | 性质 |
|---|---|---|
| 1 | 平台审计是 `workspace/audit/<YYYY-MM>.jsonl` 追加文件，8 个字段；**不含**查询文本、判定码、被拒表名、行数（行数只在 `sql.run` 的 `summary` 文本里） | 事实 |
| 2 | 后端审计是 PostgreSQL 表 `metric.events`，15 个返回字段；写入靠 DB 触发器 + 少量显式 INSERT；**只覆盖写操作与失败**，成功读不记、401 不记、`/v1/query` 路径完全不记 | 事实 |
| 3 | 两套的 `actor` **同名不同义**：平台是最终用户（自报 `X-User-Id`），后端是工作区身份（静态令牌配置的 `actor` 名） | 事实 |
| 4 | 两套的"结果"字段**口径冲突**：平台 `result ∈ {success, failure}`；后端 `outcome` 混装结果（`success/accepted/failed/cancelled/unconfirmed`）与错误码（`FORBIDDEN/RESOURCE_LIMIT/…`） | 事实 |
| 5 | 两套**都没有**跨层 correlation id；平台对后端零 HTTP 调用，所以"同一次用户请求"目前无法串联 | 事实 |
| 6 | 平台审计在动作**成功之后**写，写失败不回滚已生效的变更；后端状态变更类事件与变更**同事务**，审计失败回滚（spec 041 H4102） | 事实 |
| 7 | 治理页只读平台 JSONL（`GET /api/v1/audit`），任何已存在身份可读全量；后端 `/v1/assets/audit` 只能由 `metric audit list`（需 `managed.audit`）读 | 事实 |
| 8 | 审计不到/不可信的事件：问数里的 SQL 执行、仪表盘取数、目录样例、评测运行、数据被取走（无导出功能但结果离开进程）、身份切换与冒充、策略整份保存的差异、审计被读、401 | 事实 |

---

## 1. 平台审计现状（JSONL）

### 1.1 写入点

【事实】唯一写入类是 `src/genie/workspace/audit.py:27-71` 的 `AuditLog.record`。调用点共 6 处：

| 调用点 | 触发 | 记录内容 |
|---|---|---|
| `src/genie/actions/registry.py:229-235` | 动作成功 | `actor`、`action`（点分动作名）、`result.affected[0]`（资源）、`"success"`、`result.summary` |
| `src/genie/actions/registry.py:247-250`（`_fail`） | 动作失败/被拒（参数非法、未知动作、未知用户、处理器抛 `ApiError`/`PermissionError`/任意异常） | 同上，`"failure"`，`summary` 为错误文本 |
| `src/genie/code/agent.py:307` | Genie Code 调用了不在本页动作范围内的工具 | `"failure"` + 错误文本 |
| `src/genie/code/agent.py:332` | Genie Code 工具入参不合法、没进注册表 | `"failure"` + 错误文本 |
| `src/genie/code/service.py:218` | `code.undo`（撤销一个步骤） | `"success"` + 说明 |
| `src/genie/dashboards/service.py:102` | `dashboard.undo` | `"success"` + 说明 |

【事实】**不经过 `ActionRegistry` 的路径一律不写审计**（与架构草案 §2.5、§5.8 一致）：目录读（`routers/catalog.py`）、仪表盘取数（`dashboards/service.py:31`）、问数与智能体工具（`tools/sql_tools.py`、`chat/service.py`）、评测（`evals/service.py`）、草稿读写（`routers/queries.py:103-121`、`routers/agents.py:105-152`）、旧版 `/api/v1/agents/*` 与 `/api/v1/one/ask`（`api/app.py:145-267`）、审计查询本身。

### 1.2 字段清单

【事实】`src/genie/workspace/audit.py:57-65`，每条一行 JSON：

| 字段 | 类型 | 来源 | 是否含最终用户身份 | 备注 |
|---|---|---|---|---|
| `id` | `uuid.uuid4().hex` | 应用生成 | — | 每条独立，**无请求级关联** |
| `ts` | 字符串 `%Y-%m-%dT%H:%M:%S.%fZ` | `stamp(utcnow())`，`workspace/store.py:28-34` | — | **应用进程时钟**，UTC，微秒 |
| `actor` | `{"kind": "user"\|"genie-code", "user_id": str}` | `policy/identity.py:27-35` | **是**（但是自报的 `X-User-Id`） | `kind` 只有两种；Genie Code 携带同一 `user_id`（`code/service.py:154,390`） |
| `action` | 点分动作名 | 注册表 | — | 如 `sql.run`、`policy.save`、`dashboard.undo`、`code.undo` |
| `resource` | `{"type": str, "id": str\|None}` 或 `null` | `ResourceRef` / `ResourceTarget.resolve`（`actions/registry.py:37-49`） | — | 类型集合：`policy`（`id` 恒为 `null`）、`dashboard`、`query`、`table`、`agent`、`agent_draft`、`evaluation`、`chat`、`history`（`web/src/features/governance/audit-panel.tsx:17-26` 列举） |
| `result` | `"success"` \| `"failure"` | `RESULTS`（`audit.py:15`） | — | **不区分**"策略拒绝"与"执行失败" |
| `summary` | 自由文本 | 动作实现 | — | 中文描述；`sql.run` 成功时为 `运行查询，返回 {N} 行`（`actions/sql.py:129`）；行过滤类策略动作含策略 SQL 原文（`actions/governance.py:176`）；拒绝时为错误文本（如 `无权访问表 sales.customers`） |

【事实】逐项回答任务问题：

- **最终用户身份**：有（`actor.user_id`），但来自无认证的请求头（`api/common.py:148-157`），审计无法区分"真实用户"与"冒充者"。
- **查询文本**：**无**。`sql.run` 的审计条目不含 SQL；SQL 只进 `workspace/history/<id>.json`（`actions/sql.py:88-97`，含 `sql`、`user_id`、`status`、`row_count`、`elapsed_ms`、`error`、`executed_at`），而 history 只有本人可读（`routers/queries.py:86-93`）且**可被本人清空**（`sql.clear_history`，`actions/sql.py:222-234`）→ 不能当审计依据。
- **策略判定结果**：**无结构化字段**。拒绝只体现为 `result="failure"` + `summary` 自由文本；无判定码（如 `not_authorized` / `not_available` / `parse_error`，这些码存在于 `sql_guard.py:50,52,56,84,90,93` 但没有写进审计）、无被拒表名、无"是否经过 guard"。
- **时间**：有（`ts`，应用时钟）。
- **结果行数**：**无字段**；仅 `sql.run` 成功时出现在 `summary` 文本里；仪表盘/目录样例/问数工具的行数不进审计。
- **拒绝原因**：仅自由文本 `summary`。

### 1.3 存储、追加只读、可改写性、留存与轮转

【事实】

- 位置：`{workspace}/audit/{YYYY-MM}.jsonl`（`audit.py:66`），`workspace` 由 `GENIE_WORKSPACE_DIR` 指定，默认 `<root>/workspace`（`config/settings.py:53`；`api/app.py:93-96`）。
- 写入：`path.open("a")` 追加一行（`audit.py:69-70`），进程内 `threading.Lock` 串行（`audit.py:37,67`）。
- **无 fsync**（对比 `workspace/store.py:37-49` 的 `write_atomic` 显式 `os.fsync`）；类注释自述"崩溃可能截断最后一行，读取时跳过"（`audit.py:30-31,92-94`）。
- 追加只读是**约定式**的：代码里只有 append，没有改写路径；但文件是应用自己的工作目录里的普通文件，**应用进程本身或任何有文件系统权限者都可以改写/截断/删除**；无哈希链、无签名、无只读挂载、无独立日志服务。
- 留存与轮转：按月分文件；`src/genie/` 中**没有**任何删除或轮转 `audit/*.jsonl` 的代码（`audit.py` 内无 `unlink`）→ 无留存上限、无归档、无清理。
- 读取：`audit.py:73-108` 把月度文件按名称倒序、整文件 `read_text().splitlines()` 读入内存后倒序过滤；`limit` 截断；无分页游标；`until` 参数存在（`audit.py:80`）但**未在 API 暴露**。

### 1.4 治理页读的是哪一份、按什么查询

【事实】治理页"审计"页签读 `GET /api/v1/audit`（`web/src/features/governance/audit-panel.tsx`、`web/src/features/governance/queries.ts:33-40` → `web/src/lib/api/endpoints/audit.ts`），后端 `src/genie/api/routers/audit.py:16-32`：

- 可选筛选：`actor_kind`（`user`/`genie-code`）、`user_id`、`resource_type`、`result`（`success`/`failure`），AND 组合；`limit` 1–500，默认 100。
- **无时间范围、无分页、无关键字**。
- 鉴权：只需 `current_actor`（任意已存在的 `X-User-Id`），**不做范围限制**——任何身份可读全量条目（含他人动作与 `summary`）。
- 展示列：时间、操作者、动作、资源、结果、`summary`（`audit-panel.tsx:69-` 起）。
- 平台**不读**后端 `/v1/assets/audit`（`src/`、`tests/` 中无 `/v1/assets`、无 `METRIC_*`）。

---

## 2. 后端审计现状（`/v1/assets/audit`）

### 2.1 路由与实现位置

【事实】

- 路由：`GET /v1/assets/audit`，**仅在 `--enable-managed` 时注册**（`crates/metric-api/src/catalog.rs:51-83`，第 83 行）。
- 处理：`crates/metric-api/src/catalog.rs:316-337`——`action == "audit"` 分支要求查询参数为空（`catalog.rs:320-322`，即**不支持任何筛选**），随后 `managed.audit(&session)`。
- 认证：`catalog.rs:230-235`——`Authorization: Bearer <token>` → `directory.session(token)`（`crates/metric-catalog/src/lib.rs:325-333`，令牌 SHA-256 摘要比对）；缺失或未知 → 401 `UNAUTHORIZED`，**此时不写任何审计**。
- 响应组装：`crates/metric-api/src/catalog/managed.rs:225-236` → `{"events": [...], "runtime": {"active", "quota", "blocked", "pending_review", "audit_failures"}}`（`runtime` 仅当身份属于本工作区）。
- 查询实现：`crates/metric-catalog/src/store/managed/governance.rs:379-391`——要求 `principal.managed.audit`（否则 `Forbidden`）；`SELECT ... FROM metric.events WHERE workspace=$1 ORDER BY created_at DESC, event_id LIMIT 100`（`governance.rs:384-387`，**固定 100 条、无分页、无筛选**）。
- CLI：`metric audit list`（`docs/integration.md:247`、`docs/operations.md:463`）。

### 2.2 字段清单（返回给调用方的 15 个）

【事实】`governance.rs:384-387` 的 SELECT 列表：

| 字段 | 类型（`crates/metric-catalog/governance.sql:8-25`） | 含义 |
|---|---|---|
| `event_id` | `uuid PRIMARY KEY DEFAULT gen_random_uuid()` | 事件主键 |
| `created_at` | `timestamptz NOT NULL DEFAULT clock_timestamp()` | **数据库时钟** |
| `workspace` | `text NOT NULL` | 工作区 |
| `actor` | `text NOT NULL` | **身份配置里的 `actor` 名**（`lib.rs:109-121,184-192`），不是最终用户 |
| `action` | `text NOT NULL` | 动作（见 §2.3） |
| `outcome` | `text NOT NULL` | 结果**或**错误码（见 §2.3） |
| `duration_ms` | `bigint`，默认 `greatest(0, (clock_timestamp()-transaction_timestamp())*1000)` | 事务内耗时；`record_failure` 传的是请求总耗时（`catalog.rs:449`） |
| `name` | `text COLLATE "C"` | 模型名（metric view） |
| `revision` | `bigint` | 模型修订号 |
| `publication` | `bigint` | 发布号 |
| `source_id` | `text` | 来源（表）标识 |
| `source_version` | `bigint` | 来源版本 |
| `binding_version` | `bigint` | 绑定版本 |
| `query_id` | `text` | 受管查询 ID（客户端在路径 `/v1/assets/sql/{id}`、`/v1/assets/queries/{id}` 中提供） |
| `reason` | `text` | 固定代码：仅 `revoke`=`incident`（`governance.rs:321-330`）、`recover`=`verified_stopped`（`governance.rs:368`） |

【事实】表上还有 `object_id uuid`（`crates/metric-catalog/registry-history.sql:37-45`），但**不在 `audit` 的返回列表里**。

### 2.3 事件类型与谁写入

【事实】两类写入者：

**（a）数据库触发器 `metric.record_change`**（`governance.sql:31-72`）——与业务写入同事务，审计失败即回滚：

| 触发表 | `action` | `outcome` | 附带 |
|---|---|---|---|
| `metric.revisions`（INSERT） | `create`（`is_create`）或 `save` | `success` | `name`、`revision` |
| `metric.publications`（INSERT） | `publish` 或 `rollback`（`rollback_to` 非空） | `success` | `name`、`revision`、`publication`、`source_id`、`source_version`、`binding_version` |
| `metric.admissions`（INSERT） | `admit` | `success` | 查询上下文 + `query_id` |
| `metric.completions`（INSERT） | `complete` | `completions.outcome`（`success`/`failed`/`cancelled`/`unconfirmed`，`governance.sql:5-7`） | 查询上下文 + `query_id` + `duration_ms` |

**（b）应用显式 INSERT**：

| 位置 | `action` | `outcome` | 备注 |
|---|---|---|---|
| `governance.rs:210-224`（`mark`） | `run` / `cancel` / `recover` | `accepted` | 在状态迁移的同一事务里；`recover` 带 `reason` |
| `governance.rs:293-330`（`revoke`） | `revoke` | `accepted` | `reason='incident'` |
| `governance.rs:393-411`（`record_failure`） | 由方法 + 路径末段推导（`catalog.rs:252-266`：`create`/`register`/`ddl`/`save`/`publish`/`rollback`/`check`/`revoke`/`recover`/`sync`/`query`/`cancel`/`audit`/`read`） | **错误码**（`catalog.rs:98-119`：`INVALID_REQUEST`/`INVALID_SQL`/`INVALID_QUERY`/`INVALID_DDL`/`RETIREMENT_BLOCKED`/`UNAUTHORIZED`/`FORBIDDEN`/`NOT_FOUND`/`CONFLICT`/`CANCELLED`/`RESOURCE_LIMIT`/`INVALID_MODEL`/`POLICY_BLOCKED`/`BINDING_MISMATCH`/`BREAKING_CHANGE`/`REVIEW_REQUIRED`/`BACKEND_FAILED`/`TIMEOUT`/`CATALOG_UNAVAILABLE`） | **尽力而为**：写失败只把内存计数器 `audit_failures` +1（`catalog.rs:445-460`） |
| `store/registration.rs:257` | `register` | — | 表注册 |
| `store/lifecycle.rs:144` | `retire` | `success` | 资产退役 |

【事实】**不写审计的后端路径**：

- 401（无令牌/未知令牌）——`catalog.rs:230-235` 在取 session 之前就返回。
- **成功的读**（`/v1/catalog/*` 的 GET、`/v1/assets/models*` 的 GET、`/v1/assets/session`、`/v1/assets/published*`、`/v1/assets/models/{name}/revisions*`、`/lineage`、`/publications` 的 GET）——成功路径直接返回 JSON，没有 INSERT；只有失败才经 `record_failure` 留痕。
- **查询路由** `POST/DELETE /v1/query/{source}/{id}`（`crates/metric-api/src/query.rs:20-34`）——单一共享 Bearer，**完全不写审计**（`query.rs` 内无 events/audit 写入）。
- 外部目录同步事件是**第三套**表面：`/v1/catalog/external/{instance}/events` → `metric.sync_events`（`catalog.rs:64`；`crates/metric-catalog/src/store/external.rs:940-970`，字段 `event_seq, created_at, run_id, actor, action, outcome, category, amount`；`docs/operations.md:258` 称"脱敏审计"）。

### 2.4 存储、鉴权、留存

【事实】

- 存储：PostgreSQL `metric.events`（格式 3 起，`governance.sql:8-25`；格式 5 追加 `object_id` 与约束，`registry-history.sql:37-45`）；索引 `recent_events(workspace, created_at DESC, event_id)`、`revoked_publications`、`query_transitions`（`governance.sql:26-29`）。
- 追加只读：代码只 INSERT；**没有**阻止 UPDATE/DELETE 的触发器或权限收敛（`governance.sql`、`registry-history.sql` 中只有 `BEFORE INSERT` 的 `identify_history`）；数据库超级用户可改写。
- 鉴权：读需 `managed.audit`（`governance.rs:380-382`；`lib.rs:163-181` 的 `Grants`）；身份令牌 32–128 位字母数字、配置期校验（`lib.rs:291-295`）；**身份策略更新须重启**（`specs/041-service-governance/spec.md`）。
- 留存：`crates/` 中**没有**针对 `metric.events` 的清理/归档/轮转代码（grep `DELETE FROM metric.events`、`retention`、`prune` 均无命中）。
- 规格口径：`specs/041-service-governance/spec.md` H4102「审计失败回滚变更，拒绝记录不含正文」；`docs/operations.md:463`「最近 100 条」。

---

## 3. 逐字段对照表

| 维度 | 平台（JSONL） | 后端（`metric.events`） | 判定 |
|---|---|---|---|
| 事件 ID | `id` = `uuid4().hex`（应用生成，`audit.py:58`） | `event_id` = `gen_random_uuid()`（DB 生成，`governance.sql:9`） | 各自唯一；**无跨层关联** |
| 时间 | `ts` 字符串，**应用进程时钟**（`audit.py:59`；`store.py:28-34`） | `created_at timestamptz`，**DB `clock_timestamp()`**（`governance.sql:10`） | 口径不同（时钟源不同，可能漂移）；无同步保证说明 |
| 谁 | `actor = {kind: user\|genie-code, user_id}`（**最终用户**，自报） | `actor` = 身份配置的 `actor` 名（**工作区身份**，静态令牌） | **同名不同义**（最关键冲突） |
| 代谁执行 | `actor.kind = "genie-code"` + 同一 `user_id`（`code/service.py:154,390`） | 无此概念；最接近的是 `cancel_others` 代取消（`governance.rs:150-160`） | 一方缺失（后端无"代执行"） |
| 动作 | 点分动作名（`sql.run`、`policy.save`、`dashboard.undo`、`code.undo`…） | 动词（`create`/`save`/`publish`/`rollback`/`admit`/`complete`/`run`/`cancel`/`recover`/`revoke`/`register`/`retire`/`sync`），失败时为路径推导的 `read`/`query`/`audit`/`ddl`/`check` | **口径冲突**：平台记全部动作（含只读动作）；后端成功读不记、失败才记 |
| 对什么资产 | `resource = {type, id}`（页面资源：policy/dashboard/query/table/agent/agent_draft/evaluation/chat/history） | `name` + `revision` + `publication` + `source_id` + `source_version` + `binding_version` + `query_id`（+ 未返回的 `object_id`） | 一方缺失：平台无版本/来源/查询 ID；后端无页面资源概念 |
| 结果 | `result ∈ {success, failure}` | `outcome` ∈ {`success`,`accepted`,`failed`,`cancelled`,`unconfirmed`} **∪** 错误码（`FORBIDDEN`/`RESOURCE_LIMIT`/…） | **口径冲突**：后端 `outcome` 混装"结果"与"错误类别"；`accepted` 表示状态迁移被接受，不是"数据返回成功" |
| 允许/拒绝判定 | 无独立字段；拒绝表现为 `result="failure"` + 自由文本 | 拒绝表现为 `outcome=<错误码>`（仅失败路径） | 双方都缺"判定"这一独立维度；平台把"策略拒绝"与"执行失败"混为一类 |
| 原因 | `summary` 自由文本（含中文描述、可能含策略 SQL 原文） | `reason` 仅两个固定值（`incident`、`verified_stopped`）；错误类别在 `outcome` | 一方缺失：平台无结构化码；后端无自由文本原因 |
| 查询文本 | 无（`summary` 可能含 sqlglot 错误片段，【未验证】） | 无（spec 041 明确"拒绝记录不含正文"） | 双方一致（都不记正文）；平台是否泄漏片段待验证 |
| 影响范围（行数/列） | 无字段；仅 `sql.run` 的 `summary` 文本含行数 | 无字段（`metric.events` 无行数/列数列） | **双方都缺失** |
| 追踪 ID | `id`（每条独立，无请求级 correlation） | `event_id` + `query_id`（客户端提供） | **双方都无跨层 correlation id**；平台对后端零调用 |
| 存储介质 | JSONL 月度文件（`workspace/audit/`） | PostgreSQL 表 | 不同介质、不同备份与恢复路径 |
| 追加只读 | 代码只 append；文件可被应用进程/FS 权限者改写；无 fsync、无哈希链 | 代码只 INSERT；无防 UPDATE/DELETE 触发器；DB 超级用户可改写 | 双方都是"约定式"；后端有事务一致性，平台没有 |
| 审计失败时 | 成功审计在动作**之后**写（`registry.py:229-235`），写失败**不回滚**已生效变更；失败审计写失败会**掩盖原始错误**（`registry.py:247-250`） | 状态变更类事件与变更**同事务**（`governance.rs:210-224`、`governance.sql:31-72`）→ 回滚；`record_failure` 失败只计 `audit_failures`（`catalog.rs:445-460`） | **口径冲突**（可靠性语义相反） |
| 留存/轮转 | 按月分文件，无删除/轮转代码 | 无清理/归档代码 | 双方都无留存策略 |
| 读取鉴权 | 任意已存在身份可读**全量**（`routers/audit.py:16-32`） | 需 `managed.audit`，且仅本工作区（`governance.rs:380-382`） | **口径冲突** |
| 读取能力 | 4 个筛选 + `limit ≤ 500`；无时间范围、无分页 | 无筛选、无分页、固定 `LIMIT 100` | 双方都缺时间范围与分页 |

---

## 4. 统一方案草案（口径已定，待会签）

> 口径来源：项目经理 2026-12-26 采纳的安全侧 12 项裁决与三项待定项。已定项写在 §4、§7.1；原 §7.2 的四条待定项也已裁决，见 §7.2。
> 配套文件：`config/audit/event-vocabulary.json`（受控词表 + invariants）、`config/audit/code-mapping.md`（现有码 → `(outcome, error_class)` 映射）、`tests/test_audit_vocabulary.py`（校验）。

### 4.1 统一事件模型（字段命名已统一）

**命名统一（已定）**：

| 旧名（草案初稿 / 现状） | 新名 | 说明 |
|---|---|---|
| `subject` | `end_user` + `end_user_source` | 弃用 `subject`；`end_user_source` 记身份来源（`sso` / `header-demo` / `cli` / `absent`） |
| `decision` + `result` | `outcome` + `error_class` + `error_code` | 弃用 `decision` / `result` / `reason_code`；判定与执行结果合成一个 `outcome`，原因分成类与码两层 |
| `query_ref` | `sql_ref` | 弃用 `query_ref` |
| `scope` | `row_count` / `byte_count` / `truncated` / `limit_hit` / `mask_applied` / `masked_column_count` | `scope` 只作这六个字段的聚合名，不再是字段名 |
| `statement_kind` | `query_shape` | 值 `single` / `union` / `cte` |
| 后端的 `actor`（工作区身份） | `actor.service` + `actor.principal` | 与最终用户 `end_user` 分层，见 `actor` 行 |

**字段模型**（一套事件模型，两处落盘时字段名与语义必须一致）：

| 字段 | 必填 | 语义 | 现状缺口 |
|---|---|---|---|
| `event_id` | 是 | 全局唯一（建议 UUIDv7 或带时间前缀，便于排序） | 平台 `id`、后端 `event_id` 各自生成 |
| `event_type` | 是 | **受控词表**（`config/audit/event-vocabulary.json` 的 `event_type`，分类 `data` / `product` / `auth` / `system`） | 两套都没有；平台是自由点分动作名 |
| `action_name` | 否 | 产生方的原始动作名（如 `sql.run`、`publish`），只作补充，**不参与判定** | 平台 `action`、后端 `action` 口径不同 |
| `correlation_id` + `correlation_source` | 是 | **一次用户请求一个**，跨层串联用；`correlation_source` 记它由谁生成（入口层 / 继承自上游 / 缺省生成） | 两套都没有 |
| `ts` + `clock` | 是 | 事件时间（UTC）+ **时钟源标识**（应用进程 / 数据库 / 授时）；接收方另记落盘时间 | 平台用应用时钟（`audit.py:59`），后端用 DB `clock_timestamp()`（`governance.sql:10`），无同步保证 |
| `end_user` + `end_user_source` | 是 | **最终用户身份**：`end_user.id` 稳定标识；`end_user_source` ∈ `sso` / `header-demo` / `cli` / `absent` | 平台有 `user_id` 但无来源、且是自报的；后端无 |
| `actor` = `{service, principal, kind}` | 是 | **实际执行者**：`service`（`platform` / `backend` / `chat-agent` / `cli`）、`principal`（执行主体）、`kind`（`user` / `genie-code` / `service`）。`kind = service` 时 `end_user.id != actor.principal`（INV-08） | 平台只有 `kind`（`policy/identity.py:6-8`）；后端把工作区身份直接叫 `actor` |
| `object_refs` | 是 | **受控引用**列表（对象稳定 ID 的受控编码）。**拒绝事件只带它，不带对象全名** | 两套都没有；平台拒绝 `summary` 实测含表名 |
| `asset` | 条件 | 对象全名 + 版本（表 / metric view / 查询 / 仪表盘 / 策略 / agent / 评测 / 会话）。`outcome ∈ {denied, unauthenticated}` 时必须为空 | 平台只有页面资源 `{type,id}`；后端有版本但无页面资源 |
| `outcome` | 是 | `success` / `denied` / `unauthenticated` / `rejected` / `failed` / `cancelled` / `timeout`（词表 `outcome`） | 平台 `result ∈ {success, failure}`；后端 `outcome` 混装结果与错误码 |
| `error_class` + `error_code` | 条件 | `error_class` ∈ `authz` / `authn` / `validation` / `state` / `execution` / `unclassified`；`error_code` 取该类下的受控码。`outcome = success` 时两者都为空（INV-05） | 平台只有自由文本；后端把错误码塞进 `outcome`。现有码的映射见 `config/audit/code-mapping.md`；原「未映射」的词表缺口已按词表 revision 2 收口，`code-mapping.md` 里剩下的只有「无码错误面」（§6.1）与「建议后端拆码」（§6.2） |
| `row_count` / `byte_count` / `truncated` / `limit_hit` / `mask_applied` / `masked_column_count` | 数据访问类必填 | 影响范围（聚合名 `scope`）：返回行数 / 字节数 / 是否截断 / 是否触到上限 / 是否应用掩码 / 被掩码列数 | 两套都没有；平台只有 `sql.run` 的 `summary` 文本含行数 |
| `policy_version` | 是 | 判定所依据的策略版本（平台策略文件修订号；后端策略/绑定版本） | 两套都没有统一口径 |
| `sql_ref` | 否 | 查询的**引用**：指纹 + `fingerprint_version` + 长度 + L1 存储位置，**不记正文**（见 §4.8） | 两套都不记正文，也都没有引用 |
| `query_shape` | 否 | `single` / `union` / `cte` | 无 |
| `session_ref` + `session_source` | 否 | 会话引用 + 来源（问数会话 / 终端会话 / 无）；不记会话内容 | 平台问数会话有 id 但不进审计 |
| `authoritative` + `metric_source` | 数据访问类必填 | `authoritative`：该事件是否是数据访问的权威记录；`metric_source`：度量来源（`backend_*` / `platform_*`）。`metric_source` 以 `platform_` 开头时 `authoritative = false`（INV-09） | 两套都没有 |
| `duration_ms` + `duration_scope` | 是 | 耗时 + **耗时口径**（`request` / `transaction` / `execute`），避免后端"事务内耗时"与"请求总耗时"混用（`governance.sql:15`、`catalog.rs:449`） | 平台无；后端两种口径混用 |

### 4.2 统一的原则

1. **数据访问类事件只在 Rust 侧产生一次。** 凡是"读到了数据"的事件（查询、样例、导出、受管查询完成）由后端产生；平台**不重复产生**同一事件，只补产品面事件（页面动作、策略编辑、Genie Code 步骤、撤销）。这与 ADR-007 决策 3「授权与判定都发生在后端」和 `docs/PROJECT.md:16,23` 的目标态一致。过渡期内平台自测的度量带 `metric_source = platform_*`、按 INV-09 记 `authoritative = false`。
2. **判定与执行合成一个 `outcome`，原因分两层。** `outcome` + `error_class` + `error_code` 一起表达"发生了什么、哪一类、哪一个码"；拒绝事件必须与成功事件**同等可靠**地落盘。**401 / 403 / 422 / 5xx 全部进审计**——包括旧接口缺身份请求头时框架返回的 422（无 `code`，见 `authz-freeze-retire-draft.md` §2.3），它按语义落 `unauthenticated` / `authn` / `missing_identity`。
3. **同一次用户请求用同一个 `correlation_id` 串起来。** 平台入口生成，经 HTTP 合同透传给后端（身份头 + correlation 头），后端事件与平台事件都带它；治理页按它聚合。
4. **身份分层：`end_user`（最终用户）≠ `actor`（执行者）≠ `actor.service`（服务身份）。** 后端现有的 `actor`（工作区身份）改到 `actor.service` / `actor.principal`，避免与平台的 `actor` 同名不同义。
5. **拒绝记录不含正文、不含对象全名**（沿用 spec 041 H4102）：拒绝事件只带 `object_refs` 与 `error_code`；查询正文只以 `sql_ref` 出现。实测平台拒绝 `summary` 含表名与查询片段（§5.2 C8），落地时必须换掉 `summary`，不能假设"没有"。
6. **审计写入的可靠性语义按三类分**（已定，见 §4.7）。
7. **审计读取必须鉴权 + 范围限制**（平台现状是任何身份读全量）。
8. **留存与导出口径**（已定，见 §4.6）。
9. **日志不是审计**（已定，见 §4.9）。

### 4.3 迁移路径（先双写对照、再单写）

| 阶段 | 平台 | 后端 | 判据 |
|---|---|---|---|
| S0 现状 | 只写 JSONL | 只写 `metric.events` | — |
| S1 模型与词表落地 | 平台按统一模型**双写**：旧 JSONL + 新事件（同一进程内） | 后端按统一模型**双写**：旧列 + 新列（或新表） | 新旧事件可按 `correlation_id` 一一对应；`tests/test_audit_vocabulary.py` 通过；每个发出的码都能落到 `(outcome, error_class)`，或落在 `code-mapping.md` §6 的「无码错误面」/「建议后端拆码」里并有明确原因（原「未映射」的词表缺口已按 revision 2 收口） |
| S2 对照期 | 平台把数据访问类请求同时发后端（影子），比对 `outcome` / `error_class` / `error_code` / `row_count` 等 | 同上 | 差异清单为空或逐条裁决；负向用例（`authz-freeze-retire-draft.md` §7）在两侧判定一致 |
| S3 单写（数据访问类） | 数据访问类事件停止在平台产生，只保留产品面事件 | 数据访问类事件唯一来源 | 平台侧无 `data.*` 事件；治理页能看到后端事件 |
| S4 单写（全部） | 旧 JSONL 停写，转为只读归档 | `metric.events` 旧列停写 | 归档口径与留存策略生效 |

【建议】S1–S2 与 `authz-freeze-retire-draft.md` §6.2 的"双跑对照期"合并执行，避免两次影子流量。

### 4.4 治理页如何合并展示

【建议】

- 治理页"审计"页签改为读**统一事件接口**（平台侧聚合：本地产品面事件 + 经后端合同读到的数据访问事件），保留现有筛选（操作者、资源类型、结果）并新增：`correlation_id`、时间范围、`outcome`、`error_class` / `error_code`、`asset` 类型、`event_type` 分类。
- 展示上区分来源（`actor.service` 与 `metric_source`），并明确标注"数据访问类事件来自后端"；`authoritative = false` 的事件要有可见标记。
- 保留"按 `correlation_id` 展开一次请求全链路"的视图。
- 合并展示由平台聚合还是由后端提供统一查询接口，取决于 §7.2 第 1 条（审计权威侧与平台是否可持 `managed.audit` 只读凭据）；现有 `GET /api/v1/audit` 的鉴权范围必须收紧（现状任何身份读全量，`routers/audit.py:16-32`）。

### 4.5 留存与导出口径（留存天数已定；导出细节为建议）

- **L0 事件留存 180 天**（平台 JSONL / 后端 `metric.events` 的统一事件）。
- **L1 原文留存 30 天**，到期删除；**指纹保留**（`sql_ref` 里的指纹与 `fingerprint_version` 不随原文删除）。L1 的边界见 §4.8。
- 轮转：平台按月文件到期转只读归档后删除；后端按 `created_at` 分区或定期归档。两套现状都**没有**任何清理代码（`workspace/audit.py` 无删除；`crates/` 无 events 清理），必须新增。
- 【建议】导出：统一导出格式（JSONL，字段同 §4.1）；**导出动作本身必须审计**（`product.audit.exported`），导出内容按 `outcome = denied` 与正文引用规则脱敏。
- 【建议】时间口径：导出统一用 UTC，并记录时钟源（`clock`）；事件里同时保留"事件时间"与"落盘时间"。
- 完整性保护（哈希链 / 只追加存储 / fsync）**是否纳入本轮**：仍需裁决（§7.2 第 2 条）。

### 4.6 不变式（invariants）

不变式由 `config/audit/event-vocabulary.json` 的 `invariants` 承载（机器可判定，13 条），校验由 `tests/test_audit_vocabulary.py` 执行。要点：

| ID | 不变式 |
|---|---|
| INV-01 | `outcome = denied` ⇔ `error_class = authz`；同一请求同时满足多个失败条件时，授权拒绝优先于其余失败 |
| INV-02 | `outcome = unauthenticated` ⇔ `error_class = authn` |
| INV-03 | `outcome = rejected` ⇔ `error_class = validation` |
| INV-04 | `outcome ∈ {failed, timeout, cancelled}` ⇔ `error_class = execution` |
| INV-05 | `outcome = success` ⇒ `error_class` 与 `error_code` 为空 |
| INV-06 | `error_class = unclassified` ⇒ `outcome != success`，且必须计入 `events_unclassified_total` |
| INV-07 | `end_user.id` 非空 ⇔ `end_user_source != absent` |
| INV-08 | `actor.kind = service` 时 `end_user.id != actor.principal` |
| INV-09 | 数据访问类事件：`metric_source` 以 `platform_` 开头时 `authoritative = false` |
| INV-10 | 任何字段值不得包含 `forbidden_substrings`（大小写不敏感） |

INV-10 的禁用子串同时约束词表本身的值域：`statement_kind` 的取值会撞上禁用子串，因此改名 `query_shape`（值 `single` / `union` / `cte`）。

上表是 revision 1 的 10 条。revision 2 起 INV-03 改为 `rejected ⇔ {validation, state}`，并新增 INV-11（`not_found` 只用于资源确实不存在，归属校验失败记 `denied` + `authz`）与 INV-12（`unclassified` 只允许出现在 `code-mapping.md` 的「无码错误面」清单）；revision 3 把 INV-09 扩到所有类别（任何事件只要 `metric_source` 以 `platform_` 开头，`authoritative` 必须为 `false`），并新增 INV-13（`authoritative = true ⇒ metric_source = backend_published_model` 且 `version_source = backend`）。以 `config/audit/event-vocabulary.json` 为准。

### 4.7 审计可靠性语义（三类，已定）

| 类别 | 覆盖的 `event_type` | 语义 | 现状 |
|---|---|---|---|
| **状态变更类** | `product.resource.created` / `updated` / `deleted`、`product.policy.changed`、`product.undo`、`product.history.cleared` | **审计失败即回滚**：审计写入与变更同事务，写不进去就不生效 | 后端已是同事务（`governance.rs:210-224`、`governance.sql:31-72`）；平台是"成功之后写、写失败不回滚"（`actions/registry.py:225-236`），必须改 |
| **数据访问类** | `data.query.*`、`data.metadata.read` 之外的数据读取、`data.export` | **先落盘再返回**；sink 不可用时 **fail-closed**（拒绝执行，不是静默放行） | 两套都没有；平台 JSONL 无 fsync（`workspace/audit.py:30-31,69-70`） |
| **只读元数据浏览** | `data.metadata.read`（目录列表 / 搜索 / 补全 / 表详情；读已发布模型口径的端点除外，见下方显式例外） | 写失败只**告警计数**，并反映在 `/metrics` 与 readiness 上 | 无 |

补充口径：

- 后端 `record_failure` 现在是尽力而为、失败只加内存计数 `audit_failures`（`catalog.rs:445-460`，重启即丢）——按上表归入对应类别后不再是"尽力而为"。
- 平台失败审计写失败会**掩盖原始错误**（`actions/registry.py:247-250` 在 except 块内调用），落地时必须让原始错误先落。
- **拒绝事件与成功事件同等可靠**：401 / 403 / 422 / 5xx 全部进审计，且走与成功事件相同的可靠性类别。
- **显式例外（项目经理 2026-12-26 裁决）**：`data.metadata.read` 里「读已发布模型口径」的端点 `GET /v1/assets/published/{name}/definition`（审计 action `read_published_model`）按**数据访问类**处理——先落盘再返回，审计 sink 不可用时 **fail-closed**。理由：响应体就是受治理的资产口径本身，端点是新的，现在定严没有迁移成本。其余只读元数据浏览保持原档（写失败告警计数）。事件类别仍是 `data.metadata.read`，`authoritative = true`、`metric_source = backend_published_model`、`version_source = backend`；字段要求见 `config/audit/code-mapping.md`（端点落地后补成功读取行与拒绝发出点行）。**扩围（项目经理 2026-12-27 裁决）**：读**指定 revision** 的口径结构同样按本例外处理——同一 action `read_published_model`，事件带 revision，同一档（数据访问类、先落盘再返回、sink 不可用 fail-closed）；理由是内容与读当前发布口径同类，用 revision 区分即可。

### 4.8 SQL 原文、指纹与 L0 / L1（已定）

- **L0** = 统一事件（留存 180 天）；**L1** = 原文（SQL 正文等，留存 30 天，到期删除，指纹保留）。
- **指纹算法**：HMAC-SHA256，密钥为**每部署密钥**（不是公开 salt），截断为 **32 hex**；`fingerprint_version` 含**密钥代次**（轮换密钥时递增，旧事件仍可按代次校验）。
- **指纹对象是 guard 重写前的用户原始 SQL**——不是重写后的 SQL（重写结果含策略谓词与掩码表达式，落指纹会泄露策略）。
- **L1 访问边界**：
  1. **读原文写事件**：任何读取 L1 原文的动作本身产生一条事件。
  2. **原文不进模型上下文**：L1 原文不得进入模型提示词或工具结果。
  3. **清空历史删原文、留 L0**：用户清空历史时删除 L1 原文与引用，L0 事件保留（现状 `sql.clear_history` 会删掉唯一含 SQL 正文、行数、耗时的记录，`actions/sql.py:222-234`）。
- 拒绝事件不带正文：解析失败、执行失败的原文同样只以 `sql_ref` 引用；平台现状把查询片段写进 `summary`（实测，见 §5.2 C8），落地时删除。

### 4.9 `/metrics` 与日志口径（已定）

- **`/metrics` 不上用户面监听端口**：只在管理监听端口暴露，且需要运维凭据。
- **日志不放指纹、不放令牌、不放 SQL 原文、不放对象全名**；**日志不是审计**——审计以 L0 事件为准，日志只用于排障。
- 审计降级（只读元数据浏览写失败）要同时体现在 `/metrics` 计数与 readiness 上（§4.7）。

## 5. 审计缺口清单（现在审计不到或不可信的事件）

### 5.1 审计不到

| # | 事件 | 平台 | 后端 | 依据 |
|---|---|---|---|---|
| A1 | 问数 / 智能体工具执行的 SQL（`run_sql`、`run_trusted_asset`） | **无**（chat 路径无 `audit.record`） | 不适用 | `tools/sql_tools.py:40-57`；`chat/service.py` 全文无审计 |
| A2 | 仪表盘取数（每次组件查询） | **无** | 不适用 | `dashboards/service.py:31`（不进注册表） |
| A3 | 目录样例行 + `COUNT(*)` | **无** | 不适用 | `routers/catalog.py:118-129` |
| A4 | 评测运行（跑基准题、执行 SQL、存结果行） | **无** | 不适用 | `evals/service.py:28-68,125-175`（直接 `store.put`） |
| A5 | 数据被取走（结果离开进程） | **无**；平台无导出功能（`web/src` 无 `Blob`/`createObjectURL`/`download=`），但结果经响应、仪表盘、聊天记录、评测记录、Genie Code 步骤结果（`code/service.py:166-175` 的 `step.result`）落盘或返回，均无"数据被取走"事件 | 后端无行数/列数 | — |
| A6 | 身份切换 / 登录 / 会话开始 | **无**（纯前端：`web/src/app/identity-sync.tsx`、`web/src/lib/identity.ts`；服务端无会话概念） | 无 | — |
| A7 | 冒充（`X-User-Id` 任意填） | 审计里与真实用户**不可区分** | 不适用 | `api/common.py:148-157` |
| A8 | 认证失败（401） | **无**（`current_actor` 直接抛 401，不经注册表） | **无**（`catalog.rs:230-235` 在取 session 前返回） | — |
| A9 | 成功的读（目录浏览、模型定义读取、发布列表、血缘） | **无**（不经注册表） | **无**（成功路径不 INSERT） | `catalog.rs:268-337` |
| A10 | 后端查询路由 `/v1/query/{source}/{id}` 的执行 | 不适用 | **无** | `crates/metric-api/src/query.rs:20-34` |
| A11 | 审计被读 | **无** | **无**（除失败时 `record_failure` 记 `action=audit`） | `routers/audit.py`；`governance.rs:379-391` |
| A12 | 策略整份保存的**差异** | 只有一条 `policy.save` / `summary="保存策略"`；差异在 `revisions` 快照里但**无 API 暴露** | 不适用 | `actions/governance.py:214-225`；`routers/dashboards.py:161-169` 只对仪表盘暴露修订 |
| A13 | 策略被撤销后的内容 | `code.undo` 只记说明，不含恢复后的策略 | 不适用 | `code/service.py:213-224` |
| A14 | 跨层关联 | 无 `correlation_id`；平台对后端零调用 | 无 | — |
| A15 | 影响范围（行数/列） | 仅 `sql.run` 的 `summary` 文本 | 无 | `actions/sql.py:129`；`governance.sql:8-25` |

### 5.2 审计到了但不可信 / 口径不可用

| # | 问题 | 依据 |
|---|---|---|
| C1 | 平台审计写失败**不回滚**已生效变更 → 可能存在"已变更但无审计" | `actions/registry.py:225-236`（成功审计在处理器之后，无 try） |
| C2 | 平台失败审计写失败会**掩盖原始错误** | `actions/registry.py:247-250` 在 except 块内调用 |
| C3 | 平台 JSONL 无 fsync、无防改写、崩溃可截断末行 | `workspace/audit.py:30-31,69-70`（对比 `store.py:44` 的 fsync） |
| C4 | 后端 `record_failure` 尽力而为，失败只计内存计数（重启即丢） | `catalog.rs:445-460`；`managed.rs:41,147` |
| C5 | 后端 `outcome` 混装结果与错误码，`accepted` 语义易误读 | `governance.rs:210-224,393-411`；`governance.sql:31-72` |
| C6 | 平台 `result` 不区分"策略拒绝"与"执行失败" | `audit.py:15`；`registry.py:212-223` |
| C7 | 平台拒绝记录无判定码（`SqlGuardError.reason`/`table` 未进审计）；【实测】被拒表名会经 `summary` 自由文本泄漏 | `sql_guard.py:19-22`；`api/queries.py:12-17`；实测见 `verification-results.md` §2.2 §8.7 |
| C8 | **【实测】确认**：平台 `summary` 含表名（`表不存在：sales.nope`、`无权访问表 sales.orders`）、`parse_error` 与 500 `QUERY_FAILED` 的 `summary` 含查询片段（带 ANSI 转义），行过滤类 `summary` 含策略 SQL 原文——与后端"拒绝记录不含正文"口径冲突。落地时按 §4.2 原则 5 换掉 `summary`（只留 `error_code` + `object_refs`），片段按转义 / 截断处理，不能假设没有 | `sql_guard.py:50`；`actions/governance.py:176`；`specs/041-service-governance/spec.md` H4102；实测见 `verification-results.md` §2.2 §8.7 |
| C9 | 平台审计任何身份可读全量（含他人行为与策略 SQL） | `routers/audit.py:16-32` |
| C10 | SQL 执行历史（唯一含 SQL 正文、行数、耗时的记录）可被本人清空 | `actions/sql.py:222-234` |
| C11 | 两套时钟源不同（应用 vs DB），跨层时间线不可靠 | `audit.py:59`；`governance.sql:10` |
| C12 | 两套都无留存策略，长期不可控 | `workspace/audit.py` 无删除；`crates/` 无 events 清理 |

---

## 6. 未验证事项

1. ~~平台拒绝记录的 `summary` 是否包含查询片段（C8）~~——**【实测】已确认包含**（表名 + 查询片段），见 §5.2 C8。
2. 平台审计写失败的实际行为（磁盘满、权限不足）——C1 / C2 按代码推断，未执行。
3. 后端 `metric.events` 在格式 5 下的 `object_id` 是否被其他接口返回（本次只确认 `/v1/assets/audit` 不返回）。
4. 后端是否存在运维侧的事件清理脚本（本次只在 `crates/` 内 grep，未查 `deploy/`、`scripts/` 之外的运维文档）。
5. `metric.sync_events`（第三套表面）是否需要纳入统一模型——不在本轮裁决范围，随 §7.2 第 1 条的权威侧裁决一并定。

## 7. 裁决状态

### 7.1 已定（项目经理 2026-12-26 采纳）

1. **命名统一**：`end_user`（弃用 `subject`）+ `end_user_source`；`outcome` + `error_class` + `error_code`（弃用 `decision` + `result` + `reason_code`）；`sql_ref`（弃用 `query_ref`）；`scope` 只作聚合名，拆成 `row_count` / `byte_count` / `truncated` / `limit_hit` / `mask_applied` / `masked_column_count`；`statement_kind` 改名 `query_shape`（`single` / `union` / `cte`）。见 §4.1。
2. **`outcome` 枚举**：`success` / `denied` / `unauthenticated` / `rejected` / `failed` / `cancelled` / `timeout`；与 `error_class` 的对应关系由 INV-01—INV-06 固定。见 §4.1、§4.6。
3. **最终用户在 SSO 落地前的表示**：统一模型强制带 `end_user_source`（`sso` / `header-demo` / `cli` / `absent`），避免把演示身份当真实身份；INV-07 约束 `end_user.id` 与 `end_user_source` 的取值一致性。见 §4.1、§4.6。
4. **SQL 指纹**：HMAC-SHA256 + 每部署密钥（非公开 salt），截断 32 hex；`fingerprint_version` 含密钥代次；指纹对象是 guard 重写前的用户原始 SQL。见 §4.8。
5. **留存**：L1 原文 30 天（到期删除、指纹保留），L0 事件 180 天。见 §4.5。
6. **审计可靠性三分法**：状态变更类审计失败即回滚；数据访问类先落盘再返回、sink 不可用 fail-closed；只读元数据浏览写失败告警计数并进 `/metrics` 与 readiness。见 §4.7。
7. **拒绝事件与全覆盖**：拒绝事件不带对象全名，只带受控引用 `object_refs`；401 / 403 / 422 / 5xx 全部进审计。见 §4.2 原则 2、原则 5。
8. **`/metrics` 与日志**：`/metrics` 不上用户面监听端口（管理监听 + 运维凭据）；日志不放指纹、不放令牌 / SQL 原文 / 对象全名；日志不是审计。见 §4.9。
9. **冻结门禁口径**：授权门禁基线 `config/freeze/authz-surface.json`（集合相等、增减都失败、差异带 `approval_ref`）；`SqlGuard` 调用点集合与 `max_rows` 断言归授权门禁，口径门禁只引用不重复实现；口径门禁离开观察期后不得回到 `report`；允许两个门禁不同 mode。见 `authz-freeze-retire-draft.md` §5.5。

【建议，非裁决】§4.5 的导出格式与脱敏规则、§4.2 原则 7 的审计读取收紧、§4.4 的治理页展示细节仍是建议，实现前需安全与治理工程师会签。

### 7.2 四条待定项的裁决（项目经理 2026-12-26）

1. **审计权威侧与凭据**：数据访问类事件以后端为唯一权威，平台不重复产生；平台可持有 `managed.audit` **只读**凭据，只用于读，不是写入通道。
2. **完整性保护**：纳入，作为 P2（事件落盘后加链式摘要或等效校验），不做加密签名；先在事件 schema 里预留 `integrity` 字段位。
3. **平台资产版本**：本轮不补齐，维持原裁决，`version_source: missing` 显式标注，等 metric_view 进目录时一起做。
4. **存量数据**：不迁移、不回填；新事件按新 schema 落盘，历史 JSONL 标注为 `v0-legacy`，不做批量改写。

> 依据：项目经理 2026-12-26 的裁决原文（msg_9273689ed2c6）。
