# Rust 平台后端只读核实报告（三题）

仓库：`data_agent`（metric_view 已合并进 main）
分支：`jimmylu/research-metric-view-readonly`
约束：只读。未改任何文件、未提交、未推送、未建分支、未动 GitHub/任何外部状态。
核实时间：2026-12-26

---

# 前置核实：架构草案不在仓库内（事实）

- 任务给出的 `docs/agent/architecture/architecture-draft.md` **不存在**：`ls docs/agent/architecture/` 报 `No such file or directory`；`git log --all --oneline -- '*architecture-draft*'` 无任何提交（全历史从未存在）。
- 全仓库检索 `architecture-draft|架构草案|分歧风险|模块职责` 在 `docs/`、`openspec/`、`specs/`、`AGENTS.md`、`CLAUDE.md` 中**零命中**。
- `docs/agent/` 实际只有 `README.md`、`configurable-subagent.md`、`migration/`、`plans/`、`research/`。
- **结论**：任务背景中的「模块职责边界表与 11 条分歧风险」无法核对。本报告以 `docs/decisions/007-process-and-mode-boundaries.md`（ADR-007，草案待会签）与 `docs/PROJECT.md`（产品边界草案）为唯一参照。**需要谁裁决**：协调人/项目经理确认草案是否在仓库外，或是否应先入库再评估。

---

# 问题 1：单一共享 Bearer → 逐用户身份透传的改造面

## 结论（建议）

改造面**不是一处 middleware**，而是**两个互斥进程模式各自的独立身份体系**，且两者成熟度差异极大：

1. `--enable-query`（独立查询）目前是**零身份概念**：一个 SHA-256 摘要比对 + 全局 UUID 注册表，**无主体、无授权、无审计、无所有权校验**。它需要的不是「换成逐用户 token」，而是**从零建立主体模型**。
2. `--enable-catalog [--enable-managed]`（受管目录）**已有完整主体模型**（`Principal`/`Session`/`Grants`/`actor` 审计/`cancel_others` 所有权），但主体来源是**启动时一次性加载的部署配置静态列表**，不是最终用户目录。
3. 因此建议**不要在 query 路由上新建第二套身份体系**，而是把受管目录已有的 `Directory::session(token) → Session` 提升为统一主体入口，query 路由改为复用它；否则会与 ADR-007 决策 3「不解除 query/catalog 互斥」产生第三套凭据。
4. **最紧急的单点**：query 路由的 `DELETE` 取消**完全没有所有权校验**（`crates/metric-api/src/query.rs:105-107` + `123-141`）。今天安全只因为「只有一个身份」；一旦引入多用户而不同步改造，这就是跨用户取消漏洞。030 规格声称的「仅可取消该身份在本进程提交的活动任务」（`specs/030-doris-query-api/spec.md`）在代码里**没有对应实现**。

## 依据（代码事实）

### 1.1 读取/校验 Bearer 的全部位置

| 位置 | 现状 |
|---|---|
| `crates/metric-server/src/main.rs:63` | `std::env::var("METRIC_QUERY_TOKEN").map_err(\|_\| "缺少查询令牌")?` — 查询令牌从环境变量读取，缺失即启动失败 |
| `crates/metric-server/src/main.rs:64-67` | `metric_api::query_routes(binding::reader(...)?, &token)` — 令牌作为**明文 `&str`** 传入 API 层 |
| `crates/metric-api/src/query.rs:20-24` | 格式校验：长度 `32..=128` 且全 ASCII 字母数字，否则 `Error::Configuration`（拒绝启动） |
| `crates/metric-api/src/query.rs:25-29` | `Service { reader, token: Sha256::digest(token).into(), registry: Mutex::default() }` — 只存摘要，**单个 `Service` 实例进程内共享** |
| `crates/metric-api/src/query.rs:84-93` | 唯一校验点：`headers.get_all(AUTHORIZATION)` → 拒绝多个 Authorization 头 → `strip_prefix("Bearer ")` → `Sha256::digest(value)[..] == service.token`；失败 401 `UNAUTHORIZED`/`auth`。**非恒定时间比较**（切片 `==`，未用 `subtle`）；**不校验提供方 token 长度** |
| `crates/metric-api/src/query.rs:97-99` | `source != "local"` → 403 `FORBIDDEN`/`source`（唯一的「授权」判定，且是硬编码字符串） |
| `crates/metric-api/src/catalog.rs:230-235` | 目录路由鉴权：`unique(headers, AUTHORIZATION)` → `strip_prefix("Bearer ")` → `service.directory.session(token)`；失败 401 |
| `crates/metric-api/src/catalog.rs:145-149` | `unique()` 同样拒绝多个 Authorization 头 |
| `crates/metric-catalog/src/lib.rs:325-336` | `authenticate()`：`Sha256::digest(token)` → `BTreeMap<[u8;32], Arc<Principal>>` 查表；`session()` 返回 `Session { directory, principal }` |
| `crates/metric-catalog/src/lib.rs:291-311` | 身份装载：token 同样要求 `32..=128` 全字母数字；摘要为键；`(workspace, actor)` 必须唯一；**启动时一次性构建** |
| `crates/metric-catalog/src/lib.rs:108-120` | 身份来源 = `METRIC_CATALOG_CONFIG` 的 `identities[]`：`{workspace, actor, token, write, access, managed, sources}` |
| `crates/metric-server/src/secret.rs:26-58` | `config()`/`read()`：环境变量与 `<NAME>_FILE` **互斥**，文件大小受限（config 1 MiB / secret 4096 B），拒绝空值、NUL、CR/LF |
| `crates/metric-cli/src/main.rs:115` / `:121` | 客户端侧：`setting("METRIC_QUERY_TOKEN")` / `setting("METRIC_CATALOG_TOKEN")` |
| `crates/metric-client/src/lib.rs:110-113` | SDK `query(&id, body, token)` → `.bearer_auth(token)` |
| `crates/metric-client/src/model.rs:226,315` | SDK `catalog(command, token)` → `.bearer_auth(token)` |
| `crates/metric-cli/src/console/config.rs:12,48-53,74-75` | 控制台令牌：`METRIC_CATALOG_TOKEN` 或 `~/.config/metric/client.json` 的 `token_file`；格式校验与 038 一致 |

**未发现任何 config 里的 token/secret 之外的读取点**：仓库内 `token` 关键字的其余命中都是无关语义（分页 `page_token`、`metric-catalog/src/store/managed/objects.rs:32` 的目录游标 token、`metric-providers` 的**出站** `Authorization`）。

### 1.2 授权决策在哪里做

**独立查询路由（`--enable-query`）：没有任何授权决策。**
- `crates/metric-api/src/query.rs:212-226` `execute()`：`CompileRequest::from_json` → `self.reader.execute_controlled(&request, control)`。请求体里带 `metric_view` 定义 + `catalog` + `query`，**服务端不校验调用方是否有权访问该模型/来源**。
- 唯一的「许可」在 `crates/metric-doris/src/policy.rs:299-336` `prepare_with()`：这是**计划形状许可**（计划必须等于已批准计划，或满足动态能力白名单），**不是主体权限**。它对所有 token 持有者一视同仁。
- 物理表绑定来自 `METRIC_DORIS_CONFIG`（`crates/metric-server/src/binding.rs:25-31`），请求方无法改表（`policy.rs:307-309` `table.name != self.logical` → `DENIED`；`:310-312` 列合同必须逐列相等）。
- **无审计写入**：query 路由全链路（`query.rs`、`query/registry.rs`）不写 `metric.events`、不写 `metric.admissions`、不记 actor。

**受管目录路由（`--enable-catalog [--enable-managed]`）：授权决策在 `metric-catalog` 的 `Session` 上，按 `Principal` 判定。**

| 决策 | 位置 | 现状 |
|---|---|---|
| 工作区/来源授权 | `crates/metric-catalog/src/store/managed.rs:328-348` | `authorize_managed`（workspace 必须相等 + `principal.sources` 必须含 binding.reference）、`authorize_source` |
| 模型可见性 | `crates/metric-catalog/src/lib.rs:195-212` | `Principal::model`（`access.models` 白名单，未命中返回 `NotFound` 而非 403，刻意不泄露存在性）、`definition`（还需 `access.read`） |
| 临时 SQL 授权 | `crates/metric-catalog/src/store/managed/query.rs:124-143`（v1 短名）、`:64-103`（v2 命名空间） | 需 `managed.execute` **且** `managed.sql`；SQL 长度 ≤ `MAX_SQL_BYTES`（16 KiB，`crates/metric-compiler/src/sql.rs:32`） |
| 登记查询授权 | `crates/metric-catalog/src/store/managed/query.rs:105-122` | 只需 `managed.execute` |
| 动态计划授权 | `crates/metric-catalog/src/store/managed/query.rs:287` | `Ticket.dynamic_sql = name.is_none() && grants.dynamic_sql` — 客户端不可传策略 |
| 准入时复核 | `crates/metric-catalog/src/store/managed/query.rs:174-292` | `admit()`：advisory lock、`RepeatableRead` 事务、退役检查、发布检查、`verify_links`、`deployment.verify`（绑定指纹）、`authorize_source`、写 `metric.admissions` |
| 许可位定义 | `crates/metric-catalog/src/lib.rs:165-182` | `register, publish, rollback, execute, sql, dynamic_sql, historical, cancel_others, revoke, audit, recover, retire, sync, external` |
| 对象级许可 | `crates/metric-catalog/src/lib.rs:126-147` | `Access { models, discover, read, objects[] }`；`ObjectGrant { id, reference, discover, describe, history }` |
| **取消所有权** | `crates/metric-catalog/src/store/managed/governance.rs:152-191` | `lookup()` 的 SQL 含 `AND (actor=$4 OR $5)`，`$5 = delegate && principal.managed.cancel_others` — **目录模式已有按 actor 的所有权校验** |
| 审计写入 | `crates/metric-catalog/src/store/managed/governance.rs:210-226`（`mark`）、`:393-415`（`record_failure`）、`crates/metric-catalog/src/store/managed/query.rs:260-278`（`metric.admissions`） | `metric.events(workspace, actor, action, outcome, duration_ms, name, revision, publication, source_id, source_version, binding_version, query_id, reason)` |
| 审计读取 | `crates/metric-catalog/src/store/managed/governance.rs:379-391` | 需 `managed.audit`；返回**本工作区全部 actor** 的最近 100 条事件（不按 actor 过滤） |
| 审计失败计数 | `crates/metric-api/src/catalog.rs:443-458`、`crates/metric-api/src/catalog/managed.rs:396-398` | `audit_failures` 原子计数 |

### 1.3 「单一共享身份」假设的具体表现

- **actor 字段固定**：query 路由**根本没有 actor**；目录路由的 `actor` 来自部署配置（`crates/metric-catalog/src/lib.rs:112`），受 `valid_name()` 约束（`lib.rs:64-69`：≤63 字节，首字符 `[a-z_]`，其余 `[a-z0-9_]`）——这是**服务账号命名**，不是用户标识（无邮箱、无 UUID、无外部 IdP subject）。
- **无 subject/tenant 概念**：全仓库 `crates/` 内 `subject`/`tenant`/`principal` 检索只命中 `metric-catalog` 的 `Principal`（配置身份）与 `metric-api/src/catalog/managed.rs:339` 的局部变量别名。**没有租户维度**：`workspace` 是唯一的隔离单位，且 041 规格明确「保留单进程、一个受管工作区和来源」（`specs/041-service-governance/spec.md`）。
- **无行级过滤、无列掩码**：`crates/` 内检索 `行级|列掩码|掩码|mask|row_filter` 只命中「行级算术/行级 CASE」等**语义计算**语义（`docs/guides/modeling.md`），**没有任何权限相关的行过滤或列掩码实现**。041 规格的「脱敏」指的是**审计事件不含请求正文**（`governance.rs:393-415` 只写 `action`/`code`/`duration_ms`），不是数据掩码。
- **身份策略更新须重启**：`Directory::build`（`lib.rs:246-323`）在启动时构建 `identities`；041 规格明写「身份策略更新须重启」。
- **平台侧已有等价能力但在后端之外**：`src/genie/policy/store.py:12-19,51-68`（`Permissions { tables, row_filters, column_masks }`，按组取并集、掩码取「任一组掩码即掩码」）、`src/genie/policy/sql_guard.py:25-116`（用 sqlglot 把每个基表替换为带掩码投影 + 行过滤的子查询）、`src/genie/api/common.py:149-157`（`X-User-Id` 头 → `Actor`，缺失 401 `MISSING_IDENTITY`，未知 401 `UNKNOWN_USER`）。ADR-007 决策 3 要求这套判定**必须搬到后端**，平台只转发。

### 1.4 逐项改造面清单

| # | 模块 / 文件 | 现状 | 需要做什么 | 风险 / 未知项 |
|---|---|---|---|---|
| 1 | **身份载体**：`crates/metric-api/src/query.rs:84-93`、`crates/metric-api/src/catalog.rs:230-235` | 只有 `Authorization: Bearer <opaque>`；无 `WWW-Authenticate` 响应头；401 错误体 `{"query_id":null,"error":{"code":"UNAUTHORIZED","stage":"auth"}}`（query）/ `{"error":{"code":"UNAUTHORIZED"}}`（catalog） | 决定载体：① 平台转发的**签名用户令牌**（JWT/JWS，后端验签 + 取 subject）；② 平台转发**不透明用户令牌 + 后端回调 IdP**；③ mTLS 客户端证书映射主体。ADR-007 只写「把当前登录用户的身份随请求转发」，**未指定载体** | **未核实**：后端无任何 JWT/JWS 依赖（`Cargo.lock` 无 `jsonwebtoken`/`ring` 之外的相关项），引入即新增依赖 + `cargo audit` 面。**mTLS 路径当前不可用**：`crates/metric-server/src/tls.rs:35-67` 只做握手，**不把对端证书注入请求扩展**，handler 拿不到证书主体；046 规格明写「未提供…证书到业务主体映射」「证书不授予数据库或业务主体权限」 |
| 2 | **主体解析**：`crates/metric-catalog/src/lib.rs:246-336` | `Principal` 从 `METRIC_CATALOG_CONFIG` 静态装载，摘要为键，`(workspace,actor)` 唯一 | 新增「外部身份 → `Principal`」解析层：静态配置身份与动态用户身份**共存**（迁移期必须同时支持，否则受管目录全部停摆）。至少需要 `subject` 字段、`groups` 概念、主体查找失败与权限不足的区分 | 现有 `valid_name()` 约束（`lib.rs:64-69`）**无法承载真实用户标识**（邮箱、大小写、点号、长度）；放宽会影响 `metric.objects`/`metric.schemas` 等所有 `valid_name` 调用点。**未核实**：动态身份是否需要落 PostgreSQL（041 格式 3/4/5 迁移）——`crates/metric-catalog/governance.sql` 等 SQL 未在本次核实范围内逐条读取 |
| 3 | **权限查找（行级/列掩码）**：**当前不存在** | `Access`/`Grants`（`lib.rs:126-182`）只有模型/对象/动作级许可 | 新增按主体的行过滤谓词与列掩码表达式，并**在计划层注入**（见问题 2 的可行性分析）。语义模型必须能表达「掩码后的列类型/可空性」 | **这是最大的技术风险**，不是配置工作。详见问题 2 第 2.4 节：注入谓词会**破坏固定计划许可的 `logical_plan` 相等性比较**（`crates/metric-doris/src/policy.rs:314-320`），注入掩码会破坏 `output_schema` 相等性与 `validate_result`（`crates/metric-compiler/src/backend/emitter.rs:39-69`） |
| 4 | **审计字段**：`crates/metric-catalog/src/store/managed/governance.rs:210-226,379-415`、`crates/metric-catalog/src/store/managed/query.rs:260-278` | `metric.events` / `metric.admissions` 只有 `actor`（配置名）；`record_failure` 只写 `(workspace, actor, action, outcome, duration_ms)` | 增加 `subject`（外部身份）、`actor_kind`（user / service / genie-code，对应平台 `src/genie/policy/identity.py:6-8` 的 `USER`/`GENIE_CODE`）、`tenant`、以及**审计查询按主体过滤**（现在 `audit()` 返回本工作区全部 actor 事件，`governance.rs:384-388`） | 041 规格写「审计…最近 100 个本工作区脱敏事件」，逐用户审计会改变该合同；`metric.events` 表结构变更需新格式版本 + 升级脚本（`crates/metric-catalog/upgrade-042.sql` 是先例）。**query 路由需要从零加审计**（现在完全没有） |
| 5 | **错误体**：`crates/metric-api/src/query.rs:50-56`、`crates/metric-api/src/catalog.rs:94-96,122-143` | query：`{"query_id","error":{"code","stage"}}`；catalog：`{"error":{"code"}}`（部分带 `offset`/`blockers`）。**无主体信息、无 `WWW-Authenticate`、无 `Retry-After`** | 决定 401/403 是否回显主体或主体类型；跨用户资源必须继续返回 404 而非 403（`lib.rs:195-204` 的 `NotFound` 语义要保留）。平台侧统一错误体是 `{"error":{"code","message","details"}}`（`openspec/specs/platform-api/spec.md`），**两层错误体不同构**，需要显式映射或收敛 | 平台 401/403 语义（`src/genie/api/common.py:151-156`）与后端不同；跨层错误映射无规格。**未核实**：`crates/metric-client` 的 `Failure::Rejected { status, detail }` 是否需要携带新字段 |
| 6 | **限流键**：**当前无任何限流** | 检索 `crates/` 未发现令牌桶/滑动窗口/按主体计数。只有并发上限：`crates/metric-api/src/query/registry.rs:6` `CAPACITY = 2`（全局）；`crates/metric-api/src/catalog.rs:88-90` `slots=8 / controls=2 / status=2`；`crates/metric-catalog/src/lib.rs:320` `planners=4`；`crates/metric-api/src/catalog/managed.rs:144` `checks=2`；`managed.rs:88-91` `quota` 1..=2 | 引入按主体的配额/限流键（`Registry` 现在以 `Uuid` 为键，`registry.rs:15-19`）。至少需要 `HashMap<(Subject, Uuid), Job>` 或 `HashMap<Subject, usize>` | **并发上限 2 是全局的**（`registry.rs:6`），多用户下会互相饿死；`Admission::Blocked`（`registry.rs:39-42,75-78`）是**进程级永久阻断**，任一用户的取消未确认会阻断所有人 |
| 7 | **连接/会话缓存键**：`crates/metric-doris/src/lib.rs:104-108,142-152,215-220` | `LocalReader.idle: Option<Mutex<Option<Conn>>>` — **每个 reader 单槽位**空闲连接缓存，进程内所有请求共享。`policy.rs:107-109` 只在 `model != Model::Items` 时启用；`policy.rs:138` 登记绑定也启用 | 若引入任何**按用户的会话状态**（用户级 `SET`、临时表、用户变量），单槽缓存就是跨用户串号通道。必须改为按主体分槽或彻底禁用缓存 | **当前无实际串号**：每次使用都重新 `configure()`（`lib.rs:160-180`：`USE readonly_lab` + `SET time_zone` + `SET query_timeout` + 三个 rewrite 开关 + `policy::check_session` 复核），且**后端无临时表/用户变量**（`crates/` 检索 `temporary|temp table|CREATE TABLE` 只命中目录 schema 与测试建表）。**但这是「靠每次重置」而非「靠隔离」**，新增会话状态即失效 |
| 8 | **取消/所有权**：`crates/metric-api/src/query.rs:105-107,123-141` | `DELETE` → `service.cancel(id)`，只按 UUID 查注册表，**无任何主体校验** | 必须加所有权校验；可参照目录模式 `governance.rs:152-191` 的 `actor=$4 OR (delegate AND cancel_others)` | 030 规格已声称「仅可取消该身份在本进程提交的活动任务」——**代码与规格不一致**，需在身份切片中一并修正规格或代码 |
| 9 | **后端取消通道**：`crates/metric-doris/src/control.rs:51-80,89-137` | 用**同一个共享 DB 账号** `metric_reader`（`lib.rs:128`）开第二条连接，`SHOW PROCESSLIST` 核对 `Id`/`User`/`Host`/`LoginTime` 后 `KILL CONNECTION {id}` | 若后端改为按用户下发 DB 身份，此通道的「同账号终止」前提失效；需要新的终止凭证模型 | 041 规格明写「不根据会话号发取消」「禁止…使用上次进程的会话号取消」；控制通道依赖 `SHOW PROCESSLIST` 可见性（`control.rs:102,113` `visible`），权限收窄会静默变成 `CancelUnconfirmed` → 触发 `registry.rs:75-78` 的全局阻断 |
| 10 | **配置/密钥面**：`crates/metric-server/src/secret.rs`、`crates/metric-server/src/binding.rs:25-31,127-240` | `METRIC_QUERY_TOKEN`、`METRIC_CATALOG_CONFIG`、`METRIC_CATALOG_PASSWORD`、`METRIC_DORIS_CONFIG`、`METRIC_DORIS_PASSWORD`、`METRIC_MANAGED_CONFIG`；`METRIC_SERVER_CERT_FILE`/`_KEY_FILE`/`METRIC_CLIENT_CA_FILE`（`tls.rs:17-33`） | 新增身份来源配置（JWKS/CA/映射表），并保持 `secret.rs` 的「环境变量与 `_FILE` 互斥 + 大小受限 + 拒绝 NUL/CR/LF」约定 | `crates/metric-server/src/main.rs:27` 的 `conflicts_with = "enable_query"` 与 ADR-007 决策 3 绑定：新增身份配置**不得**成为解除互斥的理由 |
| 11 | **无鉴权路由**：`crates/metric-api/src/lib.rs:45-53` | `/healthz`、`/readyz`、`/v1/compile`、`/v1/interop/assess` **完全没有 Bearer 校验**（只有 `--mtls` 时的传输层客户端证书）。`scripts/check_split.py:210` 断言编译请求**不带** `Authorization` 头 | 决定编译/评估是否需要主体（编译不读数据，但会泄露模型定义与 schema） | ADR-007 未提及。**未核实**：产品是否要求编译接口鉴权 |

### 1.5 「token 是否与执行上下文/缓存/临时表/会话状态绑定」专项核实

**结论：没有任何绑定，多用户并发在当前实现下不会串数据，但这是因为「没有可串的东西」，不是隔离设计。**

- **token 与执行上下文**：无绑定。`Service`（`query.rs:36-40`）只有一个 `reader` + 一个 `token` 摘要 + 一个 `registry`；`execute()`（`query.rs:212-226`）不接收任何主体参数。
- **token 与缓存**：
  - 结果缓存：**不存在**（无任何查询结果缓存）。
  - 计划缓存：**不存在**（每次请求重新 `compile`）。
  - 连接缓存：**存在但与 token 无关** — `LocalReader.idle` 单槽（`lib.rs:107,142-152,215-220`），`BoundReader` 存在 `Service.reader`（query）或 `Managed.readers: BTreeMap<(String,i64,i64), BoundReader>`（`catalog/managed.rs:36`）中，**进程内所有主体共享**。
  - 游标缓存：**存在且已按主体隔离** — `Principal.cursors: store::managed::Cursors`（`crates/metric-catalog/src/lib.rs:185`），`crates/metric-catalog/src/store/managed/objects.rs:32-68` 每身份 128 个游标、5 分钟过期（`docs/integration.md:65`）。
- **token 与临时表**：**后端无临时表**。`crates/` 检索 `temporary|temp table` 无命中；`CREATE TABLE` 只出现在 `crates/metric-catalog/*.sql`（目录元数据 DDL）与 `crates/test-support/doris.rs:146`、`crates/metric-doris/src/tests.rs:682,755`（测试建表）。
- **token 与会话状态**：唯一会话状态是 `configure()`（`lib.rs:160-180`）里的固定 `USE`/`SET`，**每次执行前重新应用**，且 `policy::check_session`（`policy.rs:411-423`）逐项复核（时区、`query_timeout`、三个 rewrite 开关、`sql_select_limit == i64::MAX`、`default_order_by_limit == -1`）。**无用户级会话变量**。
- **并发串号风险点（若不改）**：
  1. `Registry`（`query/registry.rs`）以 UUID 为键、容量 2、无主体 → 跨用户抢占名额、`Admission::Blocked` 全局阻断。
  2. `Service::cancel` 无所有权 → 跨用户取消。
  3. `LocalReader.idle` 单槽 → 若未来引入用户级会话状态即串号。
  4. `metric.events` / `metric.admissions` 的 `actor` 是配置名 → 多用户审计会全部记成同一个 actor，**审计失真**（不是串号，是无法区分）。

## 推断 / 未知

- **推断**：query 路由的「零身份」是历史设计（030 规格明写「无多租户、公开网络、持久任务、连接池、任意 SQL 或新计划」），改造应按新切片立项，不能当作 bug 修复。**依据**：`specs/030-doris-query-api/spec.md` 末段。
- **推断**：把 query 路由改为复用 `Directory::session()` 会**触碰 ADR-007 决策 3 的 query/catalog 互斥**（`main.rs:27`），因为它会让 query 模式依赖 catalog 的凭据与 PostgreSQL。这需要 ADR 层裁决，不是实现细节。
- **未核实**：动态身份是否需要落 PostgreSQL、是否需要新的 `metric.format` 版本（现有支持 `[2]`、`[4,5]`，见 `crates/metric-catalog/src/store.rs:56-75` 与 `store/managed.rs:239`）；`crates/metric-catalog/*.sql` 的完整 DDL 未逐条读取。
- **未核实**：`Cargo.lock` 是否已有可用的 JWT/JWS 验签依赖（本次只确认 `crates/*/Cargo.toml` 无相关直接依赖）。
- **未核实**：平台侧 `X-User-Id` 是明文头（`src/genie/api/common.py:150`），**无签名**；若直接透传到后端，后端无法验证用户身份真实性——这决定了「签名令牌 vs 不透明令牌」的选择。

## 需要谁裁决

1. **产品负责人 + 数据架构师**：身份载体（签名令牌 / 不透明令牌+回调 / mTLS 主体映射）；query 路由是否复用 catalog 的 `Principal`（触碰 ADR-007 决策 3 互斥）；编译接口是否需要鉴权。
2. **数据架构师**：行级过滤与列掩码的**语义归属**——是 metric view 定义的一部分（则改 `metric-compiler` 定义层 + 快照指纹），还是执行层的独立策略层（则改 `BoundReader` 与许可比较）。这决定问题 2 的接口形态。
3. **项目经理**：query 路由的取消所有权缺陷（`query.rs:123-141`）与 030 规格不一致，是否单独立即修（不等身份切片）。

---

# 问题 2：metric-duckdb 的接口形态，以及与 047b 的关系

## 结论（建议）

**建议形态 (a)「只接受编译后的受管查询」，并把 047b 的动态许可作为可选扩展（默认关闭）保留。** 理由：

1. 后端今天**根本不接受任意只读 SQL**，只接受 metric view 消费语法（`MEASURE`/`GROUP BY`/`CLOSING_SUM`），多表 JOIN 在**四个独立层面**被拒。形态 (b) 不是「放宽一个检查」，而是**新建一条语义与许可体系**。
2. 047b 已经**实现**了「受管临时 SQL」，但它的边界就是**单表、已发布模型、能力白名单**。metric-duckdb 若采 (a)+(047b 扩展)，可以**直接复用** `Ticket`/`admit`/`Registry`/`prepare_with` 的全部治理与审计路径。
3. 「权限在逻辑计划层注入」在 (b) 下**技术上可行但会破坏现有许可模型**：注入行过滤会改变 `logical_plan`，使固定计划许可（`policy.rs:314-320`）与登记计划许可（`policy.rs:271-281`）**全部失配**；注入列掩码会改变 `output_schema`，使许可与结果校验（`emitter.rs:39-69`）失配。这是**必须先解决的先决问题**，与选 (a) 还是 (b) 无关。
4. **额外发现（重要）**：生产路径**没有任何「执行 DataFusion 计划」的能力**——只发射 SQL 到 Doris。但 `metric-compiler` 已提供 `compile_with_source`/`compile_with_sources`（`crates/metric-compiler/src/lib.rs:297-320`），测试用它 + DataFusion `MemTable` 实际执行计划取行（`crates/metric-compiler/tests/parity/mod.rs:7,25`、`crates/metric-compiler/tests/semantic_compile.rs:499`）。**这意味着 metric-duckdb 有两条根本不同的技术路线**（见 2.5），代价差异极大，必须先裁决。

## 依据（代码事实）

### 2.1 047b 覆盖什么

`specs/047b-dynamic-sql-policy/`：`spec.toml` 状态 **`implemented`**；`spec.md`、`plan.md`、`tasks.md`（T1—T3 全部 `[x]`）、`evidence.md` 齐备。

- **范围**（`spec.md`）：沿用 `POST /v1/assets/sql/{id}` 与 CLI；部署者在身份的 `managed` 中设 `dynamic_sql: true`，**缺省关闭**；仅当 `execute` + `sql` + `dynamic_sql` 同时授权且模型/来源/当前发布可访问时允许动态计划；**客户端不能传策略**；`/session` 的 `sql` 仍只表示能否提交临时 SQL。
- **能力边界**（`spec.md`）：「动态许可扩展已发布模型上的**单表**分组和全局聚合。沿用消费语法，维度用 `GROUP BY`，度量用 `MEASURE`，期末用 `CLOSING_SUM`。允许公开维度过滤、分组、已支持的聚合后过滤、别名排序及 `LIMIT`。检查每个计划操作、来源保真和 Doris 候选。**仍拒绝动态多源、未经许可的窗口和未知运算**。保留原先已验证的完整计划。**不得透传 SQL**、近似替代、降级本地或改变模型过滤。」
- **输入输出**：请求体 `{"sql":"SELECT …"}`（v1）或 `{"sql":…,"namespace":{"catalog","schema"}}`（v2，`crates/metric-catalog/src/store/managed/query.rs:21-34`）；响应 `query_id, model, publication, revision, binding_version, schema, rows`（+ 可选 `query_name`），见 `crates/metric-api/src/catalog/managed.rs:434-441`。
- **验收标准**（`spec.toml`）：
  - H4721 / H4722 → `scripts/check_compose.py::dynamic_queries`
  - H4723 → `scripts/check_compose.py::managed_sql_governance`
  - H4724 / H4725 → `crates/metric-doris/src/tests.rs::dynamic_plan_policy`
- **是否已实现**：**是**。代码对应：`crates/metric-catalog/src/lib.rs:173`（`dynamic_sql` 许可位）、`crates/metric-catalog/src/store/managed/query.rs:287`（`Ticket.dynamic_sql`）、`crates/metric-api/src/catalog/managed.rs:428-429`（`execute_dynamic_controlled` 分派）、`crates/metric-doris/src/policy.rs:191-200,246-254,332-334`（`prepare_dynamic` + `supports_dynamic` 门）、`crates/metric-doris/src/tests.rs:97-127`（`dynamic_plan_policy` 测试）。
- **未实现/未覆盖**：多表、跨模型、原始 SQL 透传、窗口函数、客户端指定策略（`spec.md` H4723「客户端指定策略返回 400」）。

### 2.2 后端当前执行面能力（逐条代码依据）

| 问题 | 答案 | 依据 |
|---|---|---|
| 只跑许可计划？ | **是**。`Permission::Fixed` 下计划必须与已批准计划**逐项相等** | `crates/metric-doris/src/policy.rs:314-320`：`self.approved.iter().any(\|(_, approved)\| plan.logical_plan() == approved.logical_plan() && plan.output_schema() == approved.output_schema())`；不匹配 → `Error::Rejected(Reason::UnverifiedCombination)`。已批准计划来自 `crates/metric-doris/src/models.rs:34-46` + `models/permits.rs`（11 个 `Model` 枚举值 `models.rs:10-25`；041 证据记 11 个模型、52 个计划） |
| 单表动态许可？ | **是**，但只在 `Permission::Dynamic` 下，且必须过能力白名单 | `crates/metric-doris/src/policy.rs:332-334`：`if !fixed && !supports_dynamic(&candidate.report) { return Err(Rejected(UnverifiedCombination)) }`；`policy.rs:24-59` `supports_dynamic`：`policy == RemoteOnly`、`reasons` 只允许 `UnverifiedShape`/`UnverifiedCombination`、逐 `detail` 白名单（`Scan(0)`、`Group`/`Global`、7 种聚合、`ClosingDay`/`BusinessDate`/`DateTrunc`、`Project`/`Filter`/`Predicate`/`Not`/`IsNull`/`IsNotNull`、`Case`/`Coalesce`/`Add`/`Subtract`/`Multiply`/`Round`、`Ratio`、`Sort`、`Limit`）、**`scans == 1 && aggregate`** |
| 接受任意只读 SQL？ | **否**。只接受 metric view 消费语法 | ① `crates/metric-catalog/src/store/managed/query.rs:130-137`：`authorize_sql` 用 `metric_compiler::query_model(&sql)` 解析模型名，**不做任何 SQL 透传**；② `crates/metric-catalog/src/store/managed/query.rs:248-259`：SQL 被塞进 `snapshot.request(&sql)` 构造 `CompileRequest { metric_view, catalog, query }`，随后走完整编译；③ `crates/metric-compiler/src/query.rs:265-282` `check_shape` 是 AST 白名单；④ `crates/metric-compiler/src/sql.rs:339-371` `unsupported_clause` 拒绝 CTE、FETCH、锁、管道、`SELECT DISTINCT`、WINDOW、TOP、EXCLUDE、INTO、LATERAL、PREWHERE、CONNECT BY、CLUSTER/DISTRIBUTE/SORT BY、命名窗口 |
| 多表 JOIN 被拒？ | **是**，四处独立拒绝 | ① **消费语法**：`crates/metric-compiler/src/query.rs:273`（`FROM 必须恰好是一个关系`）、`:276-277`（`if !from.joins.is_empty() { return Err(unsupported("JOIN")) }`）、`:279-281`（FROM 必须是普通表名）；② **请求 catalog 基数**：`crates/metric-doris/src/policy.rs:304-306`（`let [table] = request.catalog.tables.as_slice() else { return Err(DENIED) }`），`:265-267` 登记路径同样；③ **发射器**：`crates/metric-compiler/src/backend/emitter.rs:102-109`（`emit_doris_for_table` 要求 `matches!(self.sources.as_slice(), [source] if source.logical_name == logical)`，否则 `Reason::ReadBlocked`）；④ **能力报告**：`policy.rs:58` `scans == 1 && aggregate`、`crates/metric-doris/src/registered.rs:169` `scans == 1` |
| 模型层 `source` 的 JOIN 能否执行？ | **语法上支持（一次 INNER/LEFT 等值 JOIN），但生产执行路径走不通** | `crates/metric-compiler/src/sql_source.rs:126-141`（展开后最多一次 JOIN）、`:335-362`（只支持 INNER/LEFT、单等值 ON）；但 SQL 来源会产生 `SourceBindings::Sql(sources)`（`crates/metric-compiler/src/lib.rs:160-171`），多源 → `emit_doris_for_table` 的 `[source]` 单源要求失败（`emitter.rs:102`）；且 `policy.rs:304-306` 要求请求 catalog **恰好一个表** |
| 结果类型能力 | **只支持 int64 / decimal / date** | `crates/metric-doris/src/numeric.rs:126-141` `Output::new`：`fields.iter().any(\|f\| !matches!(f.data_type(), Int64 \| Decimal128(..) \| Date32))` → `Error::UnsupportedType`。`decode`（`numeric.rs:100-117`）同样只处理 `Date32`/`Int64`/`Decimal128`，其余 → `Error::Value`。序列化侧 `crates/metric-doris/src/text.rs:75-117` 额外支持 `timestamp`（UTC 微秒），但**执行侧到不了** |
| 资源限额 | 行数、字节、超时三层，另有响应体 256 KiB 上限 | `crates/metric-doris/src/lib.rs:32-37` `Limits { rows, bytes, timeout_secs }`；`numeric.rs:150-162` 逐行/逐单元格扣减 → `RowLimit`/`ByteLimit`；`policy.rs:169-171` `BoundReader::timeout()`；`crates/metric-api/src/query.rs:116-120` HTTP 层 `timeout_at`；`crates/metric-api/src/catalog/managed.rs:442-445` 序列化后 `> MAX_REQUEST_BYTES` → `ByteLimit`；`crates/metric-compiler/src/query.rs:24` `MAX_LIMIT = 10_000`；`crates/metric-compiler/src/sql.rs:32` `MAX_SQL_BYTES = 16 * 1024` |
| 会话与物理身份核验 | 每次执行前在同一连接核验 | `crates/metric-doris/src/lib.rs:160-180` `configure()` + `policy::check_session`（`policy.rs:411-423`）；`crates/metric-doris/src/policy.rs:338-383` `verify()`：`SHOW FRONTENDS`/`SHOW BACKENDS` 逐节点核验构建 `doris-4.1.3-rc02-7126cf65d96`（`policy.rs:14`）与存活、登记表的 `DATABASE_ID`/`TABLE_ID` 身份（`registered.rs:133-139`）、`TABLE_MODEL` 必须 `DUP`（`policy.rs:432-443`，`UNI`/`AGG` → `DataLoss`）、`DESC` 逐列合同 |

### 2.3 两种接口形态的落地代价

#### (a) 只接受编译后的受管查询

**需要新增的组件**

| 组件 | 说明 | 现状可复用性 |
|---|---|---|
| `metric-duckdb` crate | 与 `metric-doris` 同构（ADR-007 决策 4） | **无**（`crates/` 下不存在；`Cargo.lock` 无 duckdb） |
| 只读连接建立 | `duckdb` 以 `read_only` 打开、单进程、禁写 | 平台侧已有 Python 版先例：`src/genie/backends/duckdb_backend.py:30-31`（`duckdb.connect(path, read_only=True)`）、`:47-55`（线程 + `con.interrupt()` 超时） |
| 计划许可 | 复用 `BoundReader::prepare_with` 的 `Permission::Fixed` 语义（逻辑计划 + 输出 schema 相等） | **可复用**（`policy.rs:299-336`），但 `BackendTarget`/`Engine` 需加 `Engine::DuckDb`（`crates/metric-compiler/src/backend/mod.rs:17`） |
| SQL 发射 **或** 计划执行 | 见 2.5 两条路线 | 路线 A 需新 emitter；路线 B 复用 `compile_with_sources` |
| 保真/会话核验 | Doris 的 `SHOW FRONTENDS`/`TABLE_MODEL`/`DESC` 核验**不适用**；需要 DuckDB 版的「构建版本 + 表身份 + 列合同」核验 | **需新建**。`check_node`/`check_table`/`check_session`（`policy.rs:409-443`）是 Doris 专用 |
| 结果序列化 | 现有 `numeric::Output` 只支持 int64/decimal/date | **需扩类型**（timestamp、字符串），否则产品面（仪表盘、目录样例行）拿不到字符串列 |
| 治理/审计/取消/配额 | 复用 `metric-api/src/catalog/managed.rs` 的 `submit`/`execute`/`Registry`/`admit`/`complete` | **可复用**（`managed.rs:323-451`、`store/managed/query.rs:174-292`、`store/managed/governance.rs`） |
| 对 047b | **扩展**：在 `metric-duckdb` 上提供等价的 `prepare_dynamic` + 能力白名单 | 047b 的 `spec.toml` 已把 H4724/H4725 映射到 `crates/metric-doris/src/tests.rs`，扩到 DuckDB 需**新切片**（不能改 047b 的已验收合同） |

#### (b) 接受受管临时 SQL（多表只读）

**需要新增的组件**（在 (a) 全部之上）

| 组件 | 说明 | 风险 |
|---|---|---|
| 多表解析/校验 | 消费语法要放开 `FROM` 多关系与 JOIN（`crates/metric-compiler/src/query.rs:273-281`），或新建一套「受管 SQL」语法 | 现有 `check_shape`/`unsupported_clause` 是**白名单**设计，放开即扩大攻击面；`metric-compiler/src/sql_source.rs` 的「最多一次 JOIN、单等值 ON」是**来源层**限制，不等于消费层可放开 |
| 多源计划改写 | `SourceBindings` 需支持多源绑定到多物理表（`lib.rs:160-171`）；`emit_doris_for_table` 的单源前提（`emitter.rs:102-109`）要改成多源映射 | 物理表名映射、跨表列合同核验、跨表保真声明全部要新建 |
| 计划改写 | 现有架构是「编译 → 与许可计划比较 → 发射」，多表临时 SQL 没有可比对的许可计划 → 必须改为「能力白名单放行」（即 047b 的 `supports_dynamic` 模式扩展到多源） | `supports_dynamic` 现在硬要求 `scans == 1 && aggregate`（`policy.rs:58`）；`registered::supports` 硬要求 `scans == 1`（`registered.rs:169`） |
| 权限注入 | 行过滤/列掩码必须注入到多源计划 | 见 2.4 |
| 资源限额 | 多表 JOIN 的基数爆炸、内存上限、DuckDB 无 `query_timeout` 等价物 | Doris 侧靠 `SET query_timeout`（`lib.rs:169`）+ `check_session` 复核；DuckDB 需 `interrupt()`（平台已有先例 `duckdb_backend.py:51`） |
| 结果序列化 | 同 (a)，且多表列类型更杂 | — |
| 对 047b | **另立规格**。047b 明确「仍拒绝动态多源」（`spec.md`），多表动态是**破坏 047b 合同**，不是扩展 | 需新切片 + 新 ADR（ADR-007 范围声明已把「DuckDB 语义规则集口径」排除在外） |

### 2.4 「权限在逻辑计划层注入」在 (b) 下的可行性与风险

**可行性：技术可行，但与现有许可模型正面冲突。**

**代码事实（冲突点）：**

1. **固定计划许可会被破坏**：`crates/metric-doris/src/policy.rs:314-320` 用 `plan.logical_plan() == approved.logical_plan() && plan.output_schema() == approved.output_schema()` 判定许可。注入任何行过滤谓词都会改变 `LogicalPlan`（新增 `Filter` 节点），使**所有**已批准的 52 个计划失配 → `UnverifiedCombination`。
2. **登记计划许可同样被破坏**：`policy.rs:271-281` 对登记来源做同样的 `logical_plan` + `output_schema` 比较。
3. **列掩码会破坏输出合同**：掩码改变 `output_schema`（类型/可空性可能变），同时 `DorisCandidate::validate_result`（`crates/metric-compiler/src/backend/emitter.rs:39-69`）会按 `non_null_outputs` 与 `output_schema` 逐列核对 wire 列，掩码引入的 NULL 会触发 `UnexpectedNull`。
4. **登记来源的能力白名单不允许 Filter**：`crates/metric-doris/src/registered.rs:144-170` `supports()` 只允许 `Scan(0)`、`Project`、`Group`（单源）、`Global`/`CountAll`、`Sum`/`Count`/`CountDistinct`（单源）、`Limit` —— **没有 `Filter`/`Predicate`**。注入行过滤会让所有登记来源执行被拒。
5. **动态路径容忍 Filter**：`policy.rs:44-47` 允许 `(Phase::Row | Phase::PostAggregate, Project | Filter | Predicate(_) | Not | IsNull | IsNotNull)` —— 所以**动态许可下注入行过滤不会触发能力拒绝**（但会触发 `scans == 1 && aggregate` 之外的一切限制）。
6. **快照指纹**：`crates/metric-catalog/src/snapshot.rs:225-240` `check_size()` 校验 `format`/`compiler` 常量（`snapshot.rs:11-12`：`FORMAT = 1`、`COMPILER = "metric-compiler/<version>/038"`）与序列化大小；`crates/metric-catalog/src/store.rs:85-91` `checksum(revision, text)` 对存储文本做 SHA-256。**把逐用户策略写进 `metric_view.definition` 会改变快照内容与校验和**，等于每个用户一份快照 —— 不可行。
7. **注入点必须在编译之后**：`CompiledQuery` 只暴露 `logical_plan()`（只读 `&LogicalPlan`，`lib.rs:191-194`）、`output_schema()`（`&[Column]`，`:196-199`）、`response()`（`:201-217`）与 `emit_doris*`（`emitter.rs:85-111`）。**没有公开的计划改写 API**，`metric-compiler` 需要新增「带策略的编译入口」或「计划包装器」。

**推断（可行路径，未核实）**：在 `metric-compiler` 新增 `compile_with_policy(request, policy)`，在 `planner::build` 的源绑定阶段把基表替换为「带行过滤 + 掩码投影」的子查询（与平台 `SqlGuard` 的做法同构，但作用在 DataFusion 计划上而非 SQL 文本上），然后**许可比较改为「先按无策略计划比对已批准计划，再注入策略」**——即把许可判定与策略注入**解耦成两步**。这需要修改 `policy.rs` 的 `prepare_with`/`prepare_registered` 判定顺序，属于**破坏性变更**（028/047b 的 H2802「相同输出的其他计算、常量或排序被拒」会失效）。

**风险清单：**
- 许可与策略解耦后，「已批准计划」不再等于「将要执行的计划」，028 的保真证据链（`specs/028-doris-execution-policy/spec.md` H2802/H2803）需要重新定义。
- 掩码表达式本身是用户/组提供的 SQL 片段（平台侧 `src/genie/policy/store.py:58-61` 存的是 SQL 字符串），后端必须**解析并类型化**这些片段，否则无法注入计划层 —— 平台侧用 sqlglot 解析（`sql_guard.py:98,108`），后端无等价物。
- 平台侧 `SqlGuard` 有已知深度限制（`sql_guard.py:107` `if predicate_sql and depth < 2`），说明谓词里的表引用递归改写本身就有边界；后端若照搬会继承该缺陷。
- 掩码改变列语义后，「已确认的语义差异必须在产品里可见、不得静默降级」（`docs/PROJECT.md` 产品约束）需要新的可见性机制。

### 2.5 metric-duckdb 的两条技术路线（必须先裁决）

| 路线 | 做法 | 代价 | 语义风险 |
|---|---|---|---|
| **A. 新 emitter + DuckDB SQL**（与 `metric-doris` 同构） | 新增 `CompiledQuery::emit_duckdb`，生成 DuckDB SQL，交给 duckdb 执行 | 新增 emitter（`crates/metric-compiler/src/backend/emitter.rs` 687 行 + `emitter/expression.rs` 250 行 + `backend/requirements.rs` 467 行 + `requirements/expression.rs` 341 行的 DuckDB 变体）；需要 013/014 式的差分验收 | **高**。001—037 的语义基线是 DataFusion；Doris 已因语义差异保留 `Unverified`（`docs/PROJECT.md`：「生产编译仍只生成计划，后端结论保持 `Unverified`」）。DuckDB 会引入**第三套**语义差异清单 |
| **B. DataFusion 执行计划 + DuckDB 作为存储** | 用 `compile_with_sources`（`lib.rs:309-320`）注入 DuckDB-backed `TableProvider`，在进程内用 DataFusion 执行已编译的 `LogicalPlan` | 无新 emitter；语义**与 001—037 已验收的 DataFusion 基线完全一致**；`crates/metric-compiler/tests/parity/mod.rs` 已有 434 行 DataFusion 执行 + Doris 差分对照的先例 | **低**（语义侧），但 `lib.rs:135-137` 的注释明写「**测试可注入内存表执行计划；生产路径不得借此读取数据**」——采路线 B 等于**推翻这条生产约束**，需要 ADR 层裁决 |

**代码事实补充**：`metric-compiler` 已有 `compile_with_source`/`compile_with_sources`（`lib.rs:297-320`），且测试实际执行计划取行（`crates/metric-compiler/tests/semantic_compile.rs:110,499`、`crates/test-support/oracle.rs:11,141`、`crates/metric-interop/tests/differential.rs:12,111`）。**生产路径目前没有任何 DataFusion 执行**（`metric-doris` 只发射 SQL）。

## 推断 / 未知

- **推断**：形态 (a) + 047b 扩展是唯一能在不重写 028/030/040/041/047a/047b 合同的前提下落地的选项。**依据**：这六个切片的许可、审计、配额、取消合同都建立在「单表 + 计划许可 + 能力白名单」上。
- **推断**：路线 B（DataFusion 执行）比路线 A（DuckDB SQL emitter）代价低得多，但会与「生产路径不得借此读取数据」的既有约束冲突，且把 DuckDB 降级为存储层 —— 这与 ADR-007 决策 4「DuckDB 以内嵌、单进程、只读连接的方式运行在后端」（未说谁做计算）**不冲突**，但与「分析引擎只考虑 DuckDB」的 owner 表述**可能**冲突。
- **未核实**：DuckDB 的 Rust 绑定（`duckdb` crate）版本、维护状态、是否 bundled（`bundled` feature 会引入 C++ 编译，对门禁时长与镜像体积影响巨大）、许可证是否在 `about.toml` 的 `accepted` 列表内。`Cargo.lock` 中**无任何 duckdb 条目**。
- **未核实**：DuckDB 是否提供与 `SHOW PROCESSLIST` + `KILL CONNECTION` 等价的取消原语（平台侧用 `con.interrupt()`，`duckdb_backend.py:51`）。
- **未核实**：`metric-compiler` 的 `Engine` 枚举（`backend/mod.rs:17`）加 `DuckDb` 后，`assess_backend`/`requirements` 的既有 `Unverified` 结论是否需要重新定义。

## 需要谁裁决

1. **数据架构师 + 产品负责人**：metric-duckdb 走**路线 A（新 emitter）**还是**路线 B（DataFusion 执行 + DuckDB 存储）**。这决定语义差异清单的规模与是否推翻 `lib.rs:135-137` 的生产约束。
2. **数据架构师**：行过滤/列掩码的注入点（定义层 / 计划层 / 发射层），以及许可判定与策略注入是否解耦（会破坏 028 H2802）。
3. **项目经理**：metric-duckdb 是**扩展 047b**（新切片，复用合同）还是**另立规格**；若要支持多表，必须另立规格并接受 047b「仍拒绝动态多源」合同被 supersede。
4. **产品负责人**：结果类型是否需要扩到 timestamp/字符串（当前执行面只支持 int64/decimal/date，`numeric.rs:126-141`）—— 这直接决定产品面（仪表盘、目录样例行）能否走后端。

---

# 问题 3：Doris feature 化对门禁矩阵的影响

## 结论（建议）

**当前工作区零 feature 化**（11 个 crate 的 `Cargo.toml` **没有任何 `[features]` 段**）。Doris feature 化**在技术上简单**（`metric-doris` 的 mysql 依赖是唯一重项），但会**直接撞上三处门禁硬编码**，且**九阶段中有两个阶段已经与 feature 无关或与 `--all-features` 不一致**：

1. `scripts/test_harness.py:273-292` **硬编码了「第五个阶段是 `cargo test --workspace --all-features --locked`」且 `popen.call_count == 5`** —— 在第 5 阶段之前插入任何阶段、或改第 5 阶段参数，都会让**门禁自己失败**。
2. `scripts/check.py:25` 的 `cargo doc --workspace --no-deps --locked` **没有 `--all-features`** —— 今天碰巧无害（无 feature），feature 化后**文档阶段会静默漏掉 Doris/可选路径**。
3. `scripts/check_split.py:65-67` 硬编码 bin 集合 `{'metric','metric-server'}`，`cargo tree -e normal`（默认 feature）用于 cli/client 依赖树 —— Doris feature 化**不会破坏**它，但新增 bin 会。

**建议**：不要用「双配置矩阵」解决 feature 组合爆炸；改为**保持 `--all-features` 为唯一门禁配置**（把 Doris 设为默认 feature 或让 `--all-features` 覆盖），并**新增一个显式的「最小配置」阶段**放在第 5 阶段**之后**（这样不破坏 `test_harness.py` 的 `call_count == 5` 断言，因为该断言在第 5 阶段失败时提前返回）。

## 依据（代码事实）

### 3.1 Cargo feature 现状

| 项 | 现状 |
|---|---|
| `[features]` 段 | **全仓库零个**。`rg -n '^\[features\]' crates/*/Cargo.toml Cargo.toml` → 无命中 |
| workspace members | `Cargo.toml` 11 个：`metric-api, metric-catalog, metric-cli, metric-client, metric-compiler, metric-db-host, metric-doris, metric-interop, metric-providers, metric-server, metric-tls`。`crates/test-support` **不是** member（通过 `#[path = "../../test-support/*.rs"]` 被 dev 测试包含，如 `crates/metric-doris/src/tests.rs:10`、`crates/metric-catalog/tests/provider_sync.rs:27`） |
| `metric-doris` 依赖 | `crates/metric-doris/Cargo.toml`：`metric-db-host`、`datafusion = { version = "=55.2.0", default-features = false }`、`metric-compiler`、`mysql = { version = "=28.0.4", default-features = false, features = ["minimal-rust"] }`、`serde`。dev-dep `tokio` |
| `datafusion` | 三处声明，**feature 不一致**：`metric-compiler` 用 `["sql","recursive_protection","string_expressions"]`；`metric-doris` 与 `metric-interop` 用 `default-features = false`（无额外 feature）。**feature unification 下 workspace 构建会取并集** |
| `arrow` | **无任何 crate 直接依赖**；仅通过 datafusion 传递。`rg '^arrow\|arrow =' crates/*/Cargo.toml` → 无命中 |
| `axum` | workspace dep `axum = "0.8.9"`（`Cargo.toml`），无 feature 指定；使用者 `metric-api`、`metric-server` |
| `tokio-postgres` | `crates/metric-catalog/Cargo.toml`：`tokio-postgres = "0.7.18"`（无 feature），仅 metric-catalog |
| `mysql` | 仅 `metric-doris`（+ `metric-compiler` 的 **dev**-dependency） |
| `duckdb` | **`Cargo.lock` 中完全不存在**（`rg 'name = "duckdb\|libduckdb' Cargo.lock` → 无命中）。**无 bundled DuckDB** |
| 依赖治理 | `.github/workflows/security.yml:9-18`：每周 `cargo install cargo-audit --version 0.22.1 --locked` + `cargo audit --file Cargo.lock --deny unsound`。`scripts/test_harness.py:54-62` `test_advisory_policy` **断言** workflow 含该精确命令、**不含 `--ignore`**、且 `audit.toml`/`.cargo/audit.toml` **不存在** |
| 许可清单 | `about.toml`：`targets` 6 个平台、`ignore-build-dependencies = false`、`ignore-dev-dependencies = true`、`ignore-transitive-dependencies = false`、`accepted` 14 个许可、`[private] ignore = true`（注释写「工作区自有的 11 个 crate」） |

### 3.2 `scripts/check_split.py` 的依赖树约束

`scripts/check_split.py:61-80` `test_split_dependencies`：

```
- cargo metadata --locked --no-deps --format-version=1
- 断言所有 package 的 bin target 集合 == {'metric', 'metric-server'}
- metric-cli 的 direct deps 必须含 metric-client，且不含 {reqwest, hyper, http}
- 对 metric-cli 与 metric-client：cargo tree --locked -p <pkg> -e normal --prefix none
  断言不含 {metric-server, metric-api, metric-doris, metric-catalog, metric-compiler,
            metric-db-host, mysql, postgres, tokio-postgres, datafusion, arrow, axum}
  metric-client 额外不含 {metric-cli, clap}
- self.client('127.0.0.1:1', 'serve', '--help', code=2)
```

默认构建路径（`:269-270`）：`cargo build --workspace --all-features --locked --bins`。

**feature 化的影响（逐条）：**

| 约束 | Doris feature 化的影响 |
|---|---|
| bin 集合 `{'metric','metric-server'}` | **不受影响**（不加新 bin）。但若为 DuckDB 加独立 bin（如 `metric-duckdb-migrate`），**立即失败** |
| `cargo tree -e normal`（**默认 feature**，无 `--all-features`） | **不受影响**：约束只查 `metric-cli`/`metric-client` 两棵树，而这两棵树本就不含 `metric-doris`/`mysql`/`datafusion`。**但注意**：如果 Doris 变成 `metric-server` 的**默认** feature，`metric-cli`/`metric-client` 树仍不受影响（它们不依赖 `metric-server`）。**风险点**：若有人为「统一」把 `metric-doris` 提成 workspace 依赖并被 `metric-client` 意外引入，此断言会捕获 —— 这是**保护**而非障碍 |
| `cargo metadata --locked --no-deps` | **不受影响**（`--no-deps`）；但 `--locked` 意味着 **Cargo.lock 必须同步提交**，新增 `metric-duckdb` 或 duckdb 依赖必须更新 lock |
| `cargo build --workspace --all-features` | `--all-features` 会**同时打开** Doris 与 DuckDB feature。若两者有互斥的 datafusion feature 或符号冲突，**构建阶段就失败**（而非运行期） |

### 3.3 门禁矩阵现状

**九阶段（`scripts/check.py:19-29`）：**

| # | 命令 | feature 相关 |
|---|---|---|
| 1 | `python3 scripts/test_harness.py` | — |
| 2 | `python3 scripts/check_specs.py` | — |
| 3 | `cargo fmt --all --check` | **feature 无关**（fmt 不解析 feature） |
| 4 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | `--all-features` |
| 5 | `cargo test --workspace --all-features --locked` | `--all-features` |
| 6 | `cargo doc --workspace --no-deps --locked` | **无 `--all-features`**（默认 feature） |
| 7 | `python3 scripts/check_split.py` | 构建用 `--all-features`；`cargo tree` 用**默认 feature** |
| 8 | `python3 scripts/check_tls.py` | 依赖 `target/debug` 产物（由阶段 7 构建） |
| 9 | `python3 scripts/check_console.py` | `BIN = target/debug/metric`（`check_console.py:21`），`from check_split import ENV, ROOT, TOKEN`（`:19`） |

**日志与磁盘**：`scripts/check.py:30-56` 写 `.artifacts/check.log`，每阶段前后记录 `disk_free_bytes=`；`GITHUB_ACTIONS == 'true'` 时设 `CARGO_INCREMENTAL=0`、`CARGO_PROFILE_DEV_DEBUG=0`、`CARGO_PROFILE_TEST_DEBUG=0`（`:33-34`）。**遇错即停**（`:54-55`）。

**`test_harness.py` 对门禁的硬编码断言（`scripts/test_harness.py:273-292`）：**
```
process.wait.side_effect = [0, 0, 0, 0, 101]
self.assertEqual(check.main(), 101)
self.assertEqual(popen.call_count, 5)
command = popen.call_args
self.assertEqual(command.args[0], ['cargo', 'test', '--workspace', '--all-features', '--locked'])
```
→ **第 5 次 `Popen` 必须是 `cargo test --workspace --all-features --locked`**。任何在阶段 1—5 之间插入新阶段、或修改阶段 5 参数的改动，都会让阶段 1 失败。

**CI（`.github/workflows/ci.yml`）：**

| 项 | 现状 |
|---|---|
| 触发 | `on: push` + `on: pull_request`（无 workflow 级 `paths`） |
| `changes` 作业 | `ci.yml:19-59`：算 `base`/`head`，`git diff --name-only`，用 grep 算三个布尔 |
| rust 路径正则 | `ci.yml:57`：`^(crates\|specs\|scripts\|validation\|deploy)/\|^Cargo\.(toml\|lock)$\|^rust-toolchain\.toml$\|^about\.toml$` |
| python 路径正则 | `ci.yml:58`：`^(src\|tests\|agents\|config)/\|^pyproject\.toml$\|^uv\.lock$` |
| web 路径正则 | `ci.yml:59`：`^web/` |
| `rust-gate` | `ci.yml:61-95`：`ubuntu-24.04`、`timeout-minutes: 40`、`actions/setup-python` 固定 `3.12`、`rustup show`、cache（key = `hashFiles('Cargo.lock','rust-toolchain.toml','crates/**/*.rs')`，restore-keys 三级）、**单步 `python3 scripts/check.py`**、上传 `.artifacts/check.log` |
| `python` / `web` / `web-e2e` | `ci.yml:97-174`，与 Rust 门禁**无共享** |
| 依赖安全 | `.github/workflows/security.yml`：`workflow_dispatch` + 每周一 cron，`timeout-minutes: 15` |

**编译时长与预算（代码事实）：**
- `rust-gate` 总预算 **40 分钟**（`ci.yml:65`），单步跑完九阶段。
- 047b 证据记录（`specs/047b-dynamic-sql-policy/evidence.md`）：`cargo test --locked --workspace --all-features --lib dynamic_plan_policy` + `cargo zigbuild --locked --release -p metric-server --target x86_64-unknown-linux-gnu.2.35 -j 6`；`scripts/check_compose.py` 两项 **192.055 秒**；隔离容器专项 **75.437 秒**；`python3 scripts/check.py` 九阶段全 0，Rust **270 项通过、0 失败、默认忽略 22 项**，`check_specs.py` 检查 **57 个切片**。
- `scripts/acceptance/lab.py:720` 要求 `target/release/metric-server` 预先存在（`cargo build --release --locked`）。
- **无 bundled DuckDB 之类的重项**（`Cargo.lock` 无 duckdb；`deploy/Dockerfile` 只 `COPY` 预编译二进制 + `LICENSE`/`THIRD_PARTY_LICENSES.md`，基础镜像 `debian:trixie-slim`）。

## 3.4 Doris 变可选 feature 后，九阶段/矩阵需要怎么变

### 具体改动建议清单

| # | 改动 | 位置 | 理由 / 风险 |
|---|---|---|---|
| 1 | **保持 `--all-features` 为唯一 clippy/test 配置**；不要引入 feature 组合矩阵 | `scripts/check.py:23-24` | feature 组合爆炸（`metric-server` 若有 `doris`/`duckdb`/`managed` 三个 feature，理论 8 组合）。`--all-features` 已是全量覆盖，且 `test_harness.py:289` 硬编码它 |
| 2 | **给 `cargo doc` 补 `--all-features`** | `scripts/check.py:25` | 现在缺 `--all-features` 是**潜在漏洞**（今天无害只因零 feature）。补上后 feature 化才不会静默漏文档。**注意**：这会改第 6 阶段参数，`test_harness.py` 的断言只覆盖第 5 阶段，**不受影响** |
| 3 | **新增「最小配置」阶段，放在第 5 阶段之后**（如第 6 位） | `scripts/check.py:19-29` | 验证 `cargo check --workspace --no-default-features --locked`（或 `-p metric-server --no-default-features`）能编译。**必须放在第 5 阶段之后**，否则 `test_harness.py:287` 的 `popen.call_count == 5` 断言失败 |
| 4 | **同步更新 `test_harness.py`** | `scripts/test_harness.py:273-292` | 若改了阶段数/顺序/参数，必须同步 `side_effect` 列表长度、`call_count` 与 `command.args[0]` 断言。**这是最容易漏的一步** |
| 5 | **明确默认 feature 选择**：`metric-server` 的 `default = ["doris"]`（或 `["doris","duckdb"]`） | `crates/metric-server/Cargo.toml`（新建 `[features]`） | ① 生产镜像（`deploy/Dockerfile`）用 `cargo zigbuild --release -p metric-server`，**不带 `--all-features`** → 默认 feature 决定镜像能力；② `check_split.py:72-73` 的 `cargo tree -e normal` 用默认 feature；③ 若默认不含 Doris，`specs/030/031/043` 的既有验收与 `deploy/compose.yaml` 会静默失去查询能力 |
| 6 | **`metric-api` / `metric-server` 的 `metric-doris` 依赖加 `optional = true`** | `crates/metric-api/Cargo.toml`、`crates/metric-server/Cargo.toml` | `metric-api` 现在硬依赖 `metric-doris`（`Cargo.toml`），且 `crates/metric-api/src/query.rs:12`、`catalog/managed.rs:15` 直接 `use metric_doris::{...}`。**feature 化需要 `#[cfg(feature = "doris")]` 大量条件编译**：`query.rs`（227 行）、`catalog/managed.rs`（452 行）、`catalog.rs`（462 行）、`crates/metric-server/src/binding.rs`（240 行）**全部**引用 `metric_doris`。**这是最大的实现成本**，不是 Cargo 层面的机械改动 |
| 7 | **`metric-doris` 内部也要 feature 化**：`datafusion`、`mysql` 依赖 | `crates/metric-doris/Cargo.toml` | 若 `metric-doris` 整体可选，其依赖自然不参与构建；但 `metric-compiler` **必须保留 datafusion**（它是语义基座，`metric-compiler/src/lib.rs:23`），所以「Doris feature 化」实际只把 `mysql` 变成可选 |
| 8 | **`check_split.py` 的 bin 集合断言**：若新增 bin，必须更新 | `scripts/check_split.py:65-67` | `{'metric','metric-server'}` 是硬编码。新增 `metric-duckdb` 若带 bin → 失败 |
| 9 | **`check_split.py` 的 `cargo tree` 断言**：若 `metric-client`/`metric-cli` 引入任何新依赖，需复查 | `scripts/check_split.py:71-79` | 现有禁止集合已含 `mysql`/`datafusion`/`arrow`/`axum`/`postgres`/`tokio-postgres`；**新增 `duckdb` 应加入该禁止集合**（防止客户端包意外引入重依赖） |
| 10 | **`about.toml` 更新** | `about.toml` | ① `targets` 6 平台不变；② 新增 duckdb 依赖需确认许可在 `accepted` 14 项内（**DuckDB 是 MIT**，在列表内）；③ `[private] ignore = true` 的注释「工作区自有的 11 个 crate」需改为 12；④ 需重新生成 `THIRD_PARTY_LICENSES.md`（`scripts/label_exception_licenses.py` 处理 WITH-例外标注） |
| 11 | **`scripts/test_harness.py` 的许可/打包断言** | `scripts/test_harness.py:51-98`（`test_client_package`/`test_service_package`/`test_package_licenses`）、`:99-124`（`test_build_info_lists_only_present_programs`） | 断言 `SHA256SUMS` 与 `THIRD_PARTY_LICENSES.md` 的摘要一致、归档成员集合固定。**重新生成许可清单后这些断言会失败**，必须同步 |
| 12 | **CI 缓存键**：`hashFiles('Cargo.lock','rust-toolchain.toml','crates/**/*.rs')` | `.github/workflows/ci.yml:84` | 已覆盖 `Cargo.lock` 与所有 `crates/**/*.rs`。**新增 crate 目录自动被 `crates/**/*.rs` 覆盖**；但 `Cargo.toml` 本身**不在 key 里**（只有 `Cargo.lock`）→ 只改 feature 声明而 lock 不变时缓存可能命中旧产物。**建议把 `crates/**/Cargo.toml` 与根 `Cargo.toml` 加入 key** |
| 13 | **CI 路径过滤**：新增 `crates/metric-duckdb/` 已被 `^crates/` 覆盖 | `.github/workflows/ci.yml:57` | 无需改。但**若 DuckDB 引入 C++ 编译（bundled）**，`rust-gate` 的 40 分钟预算（`ci.yml:65`）与 cache 体积都需重估 —— **未核实** |
| 14 | **依赖安全**：`cargo audit --file Cargo.lock --deny unsound` | `.github/workflows/security.yml:18` | 新增 duckdb 及其传递依赖会扩大 audit 面。`test_harness.py:54-62` **禁止**加 `--ignore` 或 `audit.toml` → 若 duckdb 传递依赖触发 unsound，**只能升级或放弃依赖** |
| 15 | **规格门禁**：`check_specs.py` | `scripts/check_specs.py:10-46` | 新切片必须含 `spec.md`/`plan.md`/`tasks.md`/`evidence.md` + `spec.toml`，验收 ID 与 `spec.md` 中 `H\d{3,}` **一一对应**，`test_file` 必须存在且含 `test_name`，路径不得越出 ROOT。**注意**：`specs/` 编号只属后端（AGENTS.md），`openspec/` 不得复用 |

### 风险

| 风险 | 说明 |
|---|---|
| **feature 化的工作量被低估** | `metric-doris` 不是叶子：`metric-api` 的 `query.rs`/`catalog.rs`/`catalog/managed.rs` 与 `metric-server` 的 `binding.rs` 全部直接 `use metric_doris`。条件编译会**撕裂**这些模块，且 `catalog.rs:98-120` 的错误分类、`managed.rs:152-160` 的 `classify(DorisError)` 都是 Doris 专用映射 |
| **默认 feature 选错会静默降级生产** | `deploy/Dockerfile` + `cargo zigbuild --release -p metric-server`（无 `--all-features`）依赖默认 feature。若默认不含 Doris，`specs/030/031/043` 的验收能力在镜像里消失，而 `cargo test --all-features` 仍全绿 —— **门禁无法发现** |
| **`cargo doc` 缺 `--all-features`（已存在的漏洞）** | feature 化后文档阶段会漏掉可选路径，且 `RUSTDOCFLAGS=-D warnings`（`check.py:32`）不会报错 |
| **`test_harness.py` 是门禁的自我约束** | 它硬编码阶段数与第 5 阶段参数。任何门禁矩阵改动**必须**同步它，否则阶段 1 失败、后续阶段全部不执行（`check.py:54-55` 遇错即停） |
| **feature 组合爆炸** | 若未来有 `doris` / `duckdb` / `managed` / `tls` 四个 feature，全量组合 16 种。`--all-features` 只覆盖「全开」，**不覆盖「只开 duckdb」** 这类真实部署形态。建议至少加一个 `--no-default-features --features duckdb` 的 check（放在第 5 阶段之后） |
| **镜像/缓存影响（未核实）** | 若 duckdb 用 `bundled` feature（编译 libduckdb C++），`rust-gate` 40 分钟预算、cache 体积（`ci.yml:79-83` 缓存 `target` + cargo registry）、`deploy/Dockerfile` 的 `debian:trixie-slim` 运行时依赖（可能需要 `libstdc++`）全部受影响。**本次未核实 duckdb crate 的 feature 与体积** |

## 推断 / 未知

- **推断**：Doris feature 化的**真实成本在 `metric-api`/`metric-server` 的条件编译**，不在 Cargo。**依据**：四个模块共约 1381 行直接引用 `metric_doris`。
- **推断**：`--all-features` 作为唯一门禁配置在 feature 化后仍足够覆盖「Doris + DuckDB 同时存在」，但**不覆盖单引擎部署形态**。**依据**：`check.py:23-24` 只有 `--all-features` 一种配置。
- **未核实**：duckdb Rust crate 的维护状态、`bundled` feature 的编译时长与产物体积、许可证（MIT，预期在 `about.toml` 的 `accepted` 内）、以及是否引入 `unsound` 传递依赖。
- **未核实**：`deploy/compose.yaml` 与 `deploy/metric.service` 的具体内容（本次只读了 `deploy/Dockerfile`）。
- **未核实**：`scripts/check_compose.py`（047b 的验收脚本）的完整内容与耗时构成（证据记 192 秒）。

## 需要谁裁决

1. **Rust 平台后端工程师 + 项目经理**：默认 feature 集合（`doris` / `doris+duckdb`）；`cargo doc` 是否补 `--all-features`；是否新增「最小配置」阶段及放在第几位（受 `test_harness.py:287` 约束）。
2. **项目经理**：40 分钟 `rust-gate` 预算是否需要上调（若 duckdb bundled）；是否接受 feature 化带来的 `metric-api`/`metric-server` 条件编译重构工作量。
3. **数据架构师**：是否接受「Doris 可选」—— 这与 `docs/PROJECT.md`「当前执行引擎仅限 Doris」及 ADR-007 决策 4 的目标态（DuckDB 为主）**方向一致**，但 `specs/030/031/043` 的既有验收需要明确「是否随 feature 化失效」。

---

# 与架构草案 / ADR-007 不一致或有真空的点

## A. 架构草案本身不在仓库（阻塞项）

`docs/agent/architecture/architecture-draft.md` 不存在，全历史从未存在，无任何引用。任务背景中的「模块职责边界表与 11 条分歧风险」**无法核对**。ADR-007 的「备选与代价」表（`docs/decisions/007-process-and-mode-boundaries.md` 备选段）提到「草案原先把『平台层在 Python 进程内嵌 DuckDB』写成边界的写法作废」，说明草案内容曾被口头/外部引用，但**仓库内无副本**。

## B. ADR-007 与代码的明确不一致

| # | ADR-007 / 规格声明 | 代码事实 | 性质 |
|---|---|---|---|
| 1 | `specs/030-doris-query-api/spec.md`：「单个 Bearer 身份…**仅可取消该身份在本进程提交的活动任务**」 | `crates/metric-api/src/query.rs:105-107` + `123-141`：`Service::cancel` 只按 UUID 查 `Registry`，**无任何主体校验** | **规格与代码不一致**（今天无害只因单一身份；多用户下是跨用户取消漏洞） |
| 2 | ADR-007 决策 3：「后端查询路由当前只认单一共享 Bearer」 | 一致，但**未提及** `/v1/compile`、`/v1/interop/assess`、`/healthz`、`/readyz` **完全无鉴权**（`crates/metric-api/src/lib.rs:45-53`；`scripts/check_split.py:210` 断言编译请求不带 `Authorization`） | **真空**：ADR 未覆盖编译/评估接口的鉴权 |
| 3 | ADR-007 决策 3：「平台不得持有查询共享令牌…这两类凭据都留在后端部署单元，不下发到平台进程」 | 平台侧 `src/`、`web/src` **零引用** `METRIC_QUERY_TOKEN`/`METRIC_CATALOG_ADDR`/`/v1/query`/`/v1/compile` —— 平台**根本没调用后端** | 一致（现状符合「不下发」），但**ADR 未说明「平台如何在未来获得转发身份而不获得共享令牌」的机制** |
| 4 | ADR-007 决策 3：「最终用户身份必须透传到后端…由后端按用户做行级过滤、列掩码与审计」 | 后端**无行级过滤、无列掩码、无 subject/tenant**（`crates/` 全域检索无命中）。平台侧**有**完整实现（`src/genie/policy/store.py`、`sql_guard.py`），且用 **sqlglot SQL 文本改写**（`sql_guard.py:46-116`） | **真空**：ADR 未说明「平台现有策略模型如何迁移到后端」；后端侧**无等价语义**。这是最大的实现真空 |
| 5 | ADR-007 决策 4：「DuckDB 以内嵌、单进程、只读连接的方式运行在后端（新增 `metric-duckdb` crate，与 `metric-doris` 同构）」 | `crates/` 下**无** `metric-duckdb`；`Cargo.lock` **无** duckdb。「与 metric-doris 同构」未说明是**新 emitter**还是**DataFusion 执行计划** | **真空**：技术路线未裁决（见问题 2 第 2.5 节），且 `crates/metric-compiler/src/lib.rs:135-137` 明写「生产路径不得借此读取数据」与「DataFusion 执行」路线冲突 |
| 6 | ADR-007 决策 4 退役条件 1：「后端 `metric-duckdb` 只读执行面通过验收，并可经 HTTP 合同调用」 | 后端执行面结果类型**只支持 int64/decimal/date**（`crates/metric-doris/src/numeric.rs:126-141`），无 timestamp、无字符串。平台产品面（仪表盘、目录样例行、问数）需要字符串列 | **真空**：ADR 未提及结果类型能力缺口。**若不扩类型，「平台所有产品面都走后端合同」不可达** |
| 7 | ADR-007 决策 1：「平台模式若采用，只承载非流式平台 API」 | 后端**无平台模式**（`crates/metric-server/src/main.rs:10-35` 只有 `bind/mtls/allow_private_databases/enable_query/enable_catalog/enable_managed`） | 一致（尚未实现），但 `main.rs:27` 的 `conflicts_with` 与「同一二进制新增平台模式」的关系未在代码或 ADR 中给出实现路径 |
| 8 | ADR-007 决策 5：「后端 metric view YAML 是口径的唯一权威…平台 knowledge store 只能补充说明性上下文」 | 平台侧 `src/genie/agents/definition.py` 的 `KnowledgeStore`（`synonyms`/`joins`/`sql_expressions`/`column_values`）**本次未核实**其是否真的不改变语义 | **未核实**（不在本次三个问题范围内） |
| 9 | `specs/041-service-governance/spec.md`：「不涉及…共享账号多租户执行」 | 与 ADR-007 决策 3「逐用户身份透传」**方向相反** | **规格冲突**：041 明确排除多租户，ADR-007 要求多租户。身份切片必须显式 supersede 041 的该条 |
| 10 | `specs/030-doris-query-api/spec.md`：「无多租户、公开网络、持久任务、连接池、任意 SQL 或新计划」 | 与 ADR-007 决策 3（多租户）+ 决策 4（DuckDB 新执行面）**方向相反** | 同上，身份切片与 metric-duckdb 切片都必须显式 supersede 030 的该条 |
| 11 | ADR-007 影响段：「现有切片（001—063）的合同、验收与证据不需要重写；本 ADR 不改变任何已验收行为」 | 与第 9、10 条并列时成立（ADR 不改代码），但**下游切片必然要改 030/041 的合同** | 需在身份切片与 duckdb 切片的 spec 中显式记录「supersede 030 末段 / 041 末段」 |

## C. 门禁与规格体系的真空

| # | 真空 |
|---|---|
| 12 | `scripts/check.py:25` 的 `cargo doc` **无 `--all-features`** —— 今天零 feature 所以无害，但这是**已存在的门禁漏洞**，feature 化后会让可选路径静默失去文档覆盖 |
| 13 | `scripts/test_harness.py:273-292` 硬编码「九阶段中第 5 个是 `cargo test --workspace --all-features --locked`」+ `popen.call_count == 5` —— **门禁矩阵被自己的测试锁死**，改矩阵必须同步改测试 |
| 14 | `scripts/check_split.py:65-67` 硬编码 bin 集合 `{'metric','metric-server'}`；`:71-79` 的禁止依赖集合**不含 `duckdb`** —— 新增重依赖需主动加入该集合 |
| 15 | `about.toml` 的 `[private]` 注释写「工作区自有的 11 个 crate」，新增 `metric-duckdb` 需同步；`scripts/test_harness.py:51-98,99-124` 断言 `THIRD_PARTY_LICENSES.md` 的 SHA-256 与归档成员集合 —— **重新生成许可清单后这些断言会失败** |
| 16 | `.github/workflows/ci.yml:84` 的 cache key **不含 `Cargo.toml`**（只有 `Cargo.lock` + `crates/**/*.rs` + `rust-toolchain.toml`）—— 只改 feature 声明时缓存可能命中旧产物 |
| 17 | CI 无 workflow 级 `paths` 过滤（`ci.yml:11-13` 的注释已说明原因）；`rust-gate` 的 `timeout-minutes: 40` 是**唯一**的时间预算，无分阶段预算 |

## D. 本次未核实的范围（明确标注）

- `docs/agent/architecture/architecture-draft.md`（不存在）。
- `crates/metric-catalog/*.sql` 的完整 DDL（`schema.sql`/`managed.sql`/`governance.sql`/`registry.sql`/`namespaces.sql`/`discovery.sql`/`upgrade-042.sql`）—— 只确认了表名与 `metric.events`/`metric.admissions` 的列用法。
- `crates/metric-compiler/src/planner.rs`、`backend/requirements.rs`、`backend/mod.rs` 的完整内容（只读了导出的类型与 `emitter.rs` 前 150 行）。
- `scripts/check_compose.py`、`scripts/acceptance/lab.py`、`scripts/managed_load.py`、`scripts/benchmark_compile.py` 的完整内容。
- `deploy/compose.yaml`、`deploy/metric.service`。
- duckdb Rust crate 的版本、维护状态、`bundled` feature 影响、许可证、传递依赖。
- `src/genie/agents/definition.py` 的 `KnowledgeStore` 是否改变语义（ADR-007 决策 5 的合规性）。
- `openspec/specs/` 下 `genie-chat`/`dashboards`/`data-catalog`/`governance` 的完整需求（只确认它们**要求**行过滤与列掩码）。

---

# 总体判断

三个问题中，问题 1 的改造面**最大且最紧急**（query 路由零身份 + 取消无所有权 + 无限流 + 无审计）；问题 2 的**技术路线（DataFusion 执行 vs DuckDB SQL emitter）未裁决**是 metric-duckdb 的真正阻塞点，而「权限在逻辑计划层注入」会破坏 028/047b 的许可模型，是问题 1 与问题 2 的**共同先决条件**；问题 3 的门禁改动**机械但被 `test_harness.py` 锁死**，且 `cargo doc` 缺 `--all-features` 是已存在的漏洞。
