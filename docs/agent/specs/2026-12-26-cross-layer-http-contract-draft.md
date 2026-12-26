# 跨层 HTTP 合同 v0.1（平台 Python ↔ Rust 后端）

> 草案 · 2026-12-26 · 数据架构师主笔 · 待产品负责人、安全与治理工程师、评测与质量工程师、Rust 平台后端工程师、智能体研发专家会签 · 会签前不作为实现或排期依据

---

## 0. 范围

**本草案含**：平台（Python）与 Rust 后端之间的 HTTP 接口清单（查询 / 目录 / 口径 / 治理四组）、身份字段（`end_user` 与 `actor` 分离）、错误体 envelope 与版本协商、超限与预算语义、受管查询元信息的时间过滤。

**本草案不含**：行列级授权的策略模型与注入点（身份透传切片）、口径冻结门禁（平台工程草案）、跨层事件 schema 字段（平台工程草案）、DuckDB 语义规则集（另立 ADR，数据架构师主笔）、对既有 `/v1` 路由合同的任何修改。

## 1. 现状事实（基线 `origin/main` @ `5412fa8`，只读核实）

核实基线为 `5412fa8`；当前 `origin/main` 已前进到 `fb243e9`（`5412fa8` 为其祖先，落后 13 个提交），合入前需按最新 main 复核本节引用。

1. **平台对后端零 HTTP 调用**：`src/genie` 下无 `METRIC_`、`metric-server`、`/v1/compile` 引用；`httpx` 只是 dev 依赖。全仓无 OpenAPI。
2. **后端三套错误体、无版本 header**：编译 `{"error":{code,stage,path,message}}`；查询 `{"query_id","error":{code,stage}}`；目录 `{"error":{code}}`。版本靠路径前缀（`/v1`、`/v2`）与库内 `metric.format`，另有 `semantic_profile` / `capability_set`。
3. **鉴权不对等**：查询路由用单一共享 Bearer（`crates/metric-api/src/query.rs:20-27,83-93`）；catalog 模式有 per-actor `Identity{workspace, actor, token, write, access, managed, sources}`（`crates/metric-catalog/src/lib.rs:108-182`）；`Grants` 有 14 个布尔授权字段，其中含 `dynamic_sql`（定义在 `crates/metric-catalog/src/lib.rs:173`，在 `crates/metric-catalog/src/store/managed/query.rs:287` 生效）；`Session::capabilities()`（`crates/metric-catalog/src/store/managed/discovery.rs:26-40`）只回显 workspace/discover/read/execute/sql，**不暴露 `dynamic_sql`**；受管面需 `--enable-catalog --enable-managed`。
4. **超限语义两套**：受管路径 413 `RESOURCE_LIMIT`（H4004，`crates/metric-api/src/catalog/managed.rs:157`、`catalog.rs:110`）；独立查询路径 502 `ROW_LIMIT`/`BYTE_LIMIT`。平台侧相反：SQL 上限 100 000 字符、1000 行/10s，并「多取一行判断截断」（`src/genie/actions/sql.py:104-105`）；后端 16 KiB SQL、256 KiB 响应、10s 整请求。
5. **执行面限制**：catalog 恰好一张表（`crates/metric-doris/src/policy.rs:299-312`）、动态许可要求 `scans == 1`（`policy.rs:24-59`）、消费查询拒 JOIN（`crates/metric-compiler/src/query.rs:273-278`）、多源绑定 vs 单源发射（`crates/metric-compiler/src/backend/emitter.rs:102-109`）。`UNSUPPORTED_SYNTAX` 在 `policy.rs` 约 313 被折叠成 `INVALID_REQUEST`；「多表 catalog」与「策略读阻断」在约 304-309 都映射为 `READ_BLOCKED`。`UNSUPPORTED_SYNTAX` 定义于 `crates/metric-compiler/src/lib.rs:70`、`READ_BLOCKED` 于 `crates/metric-doris/src/text.rs:23`；`policy.rs` 约 312-313 把编译错误折叠为 `INVALID_REQUEST`、约 305/309 返回 `DENIED`。
6. **口径输入今天不可得**：`GET /v1/assets/published/{name}` 只返回名称数组；`revisions/{revision}` 含原始 YAML 但不是发布范围、需 `definition` 授权、消费方要自己解析；lineage 的 `expressions` 是 `#[serde(skip)]`；`models?after=` 只排除退役模型、不按已发布过滤（`head_revision` 可能从未发布），**不得作为「已发布模型列举」的证据**；055 硬合同写明 describe 仅含公开字段元数据。
7. **平台侧授权为过渡期冻结路径**（ADR-007 决策 4）：`src/genie/policy/sql_guard.py:106-110` 在 `depth >= 2` 时静默不施加行过滤；`config/users.yaml:18` 的行过滤谓词本身含子查询；平台审计不记录查询（`src/genie/api/queries.py:34-44`、`src/genie/tools/sql_tools.py:40-57` 均无 `audit.record`），两套审计无关联字段。
8. **命名空间不兼容**：后端名称限小写 ASCII、1—63 字节（`crates/metric-compiler/src/definition.rs:63-68`）；平台用中文名。后端 metric view YAML 顶层只有 `version`/`source`/`filter`/`dimensions`/`measures`（`crates/metric-compiler/src/metric_view.rs:209-233`），无显示名字段；未知键直接报错（`metric_view.rs:147-149`）。
9. **后端审计事件**：`crates/metric-catalog/governance.sql:8-23` 的 `metric.events` 有 `event_id/created_at/workspace/actor/action/outcome/duration_ms/name/revision/publication/source_id/source_version/binding_version/query_id/reason`；`record_failure` 不写资产版本列，`register`/`retire` 各只写部分列（`governance.rs:403-404`、`registration.rs:257`、`lifecycle.rs:144`）。

## 2. 接口清单（按能力四组，不按页面）

### 2.1 查询组

| 能力 | 现状 | 合同要求 |
|---|---|---|
| 受管查询（已发布模型执行） | 后端已有 | 平台只提交模型引用与参数，不提交 SQL 文本；响应含结果集与受管查询元信息 |
| 受管临时 SQL | 仅单模型消费 SELECT；需 `execute` + `sql` 授权位（`crates/metric-catalog/src/store/managed/query.rs:124-128`、`:182`），`dynamic_sql` 位只决定是否走动态许可执行（`query.rs:287` → `crates/metric-api/src/catalog/managed.rs:428` → `crates/metric-doris/src/policy.rs:191-200`），动态许可要求单来源扫描加聚合（`policy.rs:24-59`） | 维持现状；**多表临时 SQL 不在本合同范围**（另立规格，不改 047b 已验收合同）。智能体路径不开多表临时 SQL（item 21a）；SQL 工作区的人写任意只读 SQL 归 item 21b |
| 结果集合同 | 无 | 行数与字节上限、**超限整笔失败 413**、不做「多取一行判断截断」。查询结果集用**分页**，不引入流式；流式只属聊天代理（独立进程）。 |
| **受管查询元信息的时间过滤** | 无 | **元信息须含「实际生效的时间过滤」**（半开区间或等价过滤条件）。受管查询 SQL 由后端生成、平台无文本可解析，因此必须由后端给出。过渡期退路：取平台侧记录的受管查询请求里模型给出的时间过滤；两者不一致本身记为回归发现；都取不到判「区间不可核对」。**这是判分可核对性的前置，与 §2.3 的结构化口径端点前置是两件事，互不阻塞** |

### 2.2 目录组

- 后端已有 `/v1/catalog/{catalogs,schemas,objects,objects/{target},objects/{target}/dependents}`、`/v1/assets/published[/{name}]`、`/v1/assets/session`；`/v1/assets/session` 的能力位响应只含 `workspace`/`discover`/`read`/`execute`/`sql`（`sql` = `execute && sql`），**不暴露 `dynamic_sql`**（`crates/metric-catalog/src/store/managed/discovery.rs:26-40`）；`dynamic_sql` 作为 per-actor 授权位存在于 `Grants`（`crates/metric-catalog/src/lib.rs:173`），在受管查询票据上生效（`crates/metric-catalog/src/store/managed/query.rs:287`），受管路由整体需 metric-server 以 `--enable-catalog --enable-managed` 启动（`crates/metric-server/src/main.rs:29-34,50`）。
- 缺口：平台要的是**物理表目录**，后端以「已发布模型 + 登记对象」为中心。需要一层「后端目录 → 平台目录」映射与缓存合同（缓存失效条件随 `revision`/`publication` 变化）。
- **metric_view 必须是一等目录资产**，不是查询参数；Genie One「零 SQL 问数」的前提。后端侧「metric_view 作为一类资产进目录」大体已满足（055 已实现，`GET /v1/catalog/objects?kind=METRIC_VIEW` 存在），缺的是平台侧目录产品面。

### 2.3 口径组

- **口径只读端点**：落在 metric-server 的 **catalog 模式**，作为**新增只读路由** `/v1/assets/published/{name}/definition`（不是平台模式/gateway）。理由：口径是授权相关资产，读口径必须走 catalog 的主体与许可位（`Principal`/`Session`/`Grants` 与 PostgreSQL 都在 metric-catalog）；gateway 用服务身份代读不合适，且 gateway 今天既无主体也无目录连接。响应形状先按路径前缀 `/v1/` 承载、不引入版本 header；**显式版本 header 的形态与协商规则由本合同 §4 定稿，合同定稿后本端点同步采用**。读取成功的审计 action 用新增 action `read_published_definition`（不复用既有 `read`），最终名称以安全侧 `config/audit/code-mapping.md` 词表为准，若与 H6305 子串黑名单（黑名单含 `definition`）冲突则改名。
- **授权与审计**：复用 `access.read`、**不新增许可位**；审计新增一个 action（`metric.events` 的 `action` 是自由 text，无需 DDL）。
- **055 supersede 收窄**：只需针对「已发布口径可读」这一新增能力 supersede 055 的相关条款，**不动 describe**（055 的 describe 是 `/v1/catalog/objects/{target}`、用 per-object describe 位，与新端点无关）。口径端点**不新增 describe 能力**——055 的 describe 不动，口径只走新增只读路由 `/v1/assets/published/{name}/definition`。
- **返回内容**：模型名、`revision`、`publication`、维度与度量表达式、**时间口径**（定义为「表达式中出现的时间函数 + 模型 filter 的时间条件」；定义层今天没有「时间口径」这一结构，时间分桶在维度/度量表达式内或消费查询里，如 `DATE_TRUNC`，见 025/026/032/033/034；若要模型级时间口径字段，承认需要新字段与新切片）、模型 filter。
- **显示名与口径说明**：需后端新增字段（视图级与维度、度量级显示名 + 维度、度量级自然语言口径说明，允许为空），随 `revision` 发布；过渡期允许平台侧「后端限定名 → 显示名」映射表（只含显示名、不含口径结构，限定名或 `revision` 变化即失效）。改造面与迁移风险：解析白名单（未知键报错）、快照 `definition` 为不透明文本（`crates/metric-compiler/src/contract.rs:92-95`，`FORMAT` 与 checksum 不变）、`COMPILER` 常量 bump 会让全部既有快照失效 → `Error::Unavailable(503)`（`crates/metric-catalog/src/snapshot.rs:11-12`）、YAML `version` 只接受 `"0.1"`（`metric_view.rs:20,216-218`），是否升 `0.2` 待裁决。
- **排序**：口径端点先于多源绑定（前者复用 `access.read` + 现成已发布范围 SQL + 无 DDL；后者要动许可模型、能力白名单与发射器）。

### 2.4 治理组

- 当前用户可见性（能看到哪些资产）、审计写入与查询。
- 两套审计的关联方式在本合同约定（correlation id 贯穿请求级与执行级；后端 `metric.events` 有 `query_id`，平台侧需补对应字段）。
- 平台侧审计今天不记录查询（§1.7），合同落地时补齐。平台侧审计事件由平台产生；**数据访问类由后端唯一权威**。平台侧补记查询审计属 item 57 / item 41 范围（`_refusal` 与工具路径保留 reason、事件落 `decision_reason` / `decision_class`），本合同不规定其字段。

## 3. 身份：`end_user` 与 `actor` 分离

- **`actor`**：目录 actor / 服务身份，决定「能不能调、能调哪些模型」。后端已有 `Identity` 与能力位（§1.3）。
- **`end_user`**：最终用户身份，决定「看到哪些行哪些列」与审计归属。平台在入口处从会话取得（现状 `X-User-Id`，`src/genie/api/common.py:148-157`），**平台不得代为降级为服务账号**。SSO 前为 header-demo，事件必须标 `end_user_source`。
- `end_user` 的载体由身份切片定（SSO 前为 header-demo，事件必须标 `end_user_source`）；平台签名声明 + 后端校验的具体方案待身份切片确认；后端按 `end_user` 在逻辑计划层注入行列级授权。
- **现状查询路由的单一共享 Bearer 是身份透传切片要拆的第一件事**。
- **硬约束**：Rust 侧行级过滤与列掩码今天零实现零规格，所以身份透传切片**不能只传字段，必须同时交付策略模型**——只传字段会得到「有身份、无授权」的假合规。
- 主体层统一（`Directory::session(token)` 抽主体解析、与目录存储解耦）只解决 `actor`，不承载 `end_user`；主体层落地前查询路由不对多用户开放。

## 4. 错误体与版本协商

- **统一 envelope**：`{"error":{"code","message","details","retryable","trace_id"}}`。平台只按 `code` 分支，**禁止匹配 message 文本**；422 的 body 只有 `code` 与 `stage`，不得依赖 message。权限类错误不泄露资产存在性（无权限与不存在都不泄露结构）。
- **落点**：**新增路由一律采用统一 envelope**（`{"error":{"code","message","details","retryable","trace_id"}}`）；**显式版本 header 的形态与协商规则由本合同 §4 定稿**：请求声明、响应回显；破坏性变更走新路径前缀；不做静默兼容。**合同定稿后，ADR-007 决策 1 增补子条目第 6 条（当前写的是先按 `/v1/` 路径前缀、不引入 header）同步改为采用 header。**既有路由的路径、请求体、响应体与错误码不变（ADR-007 决策 1）。新增只读目录路由属既有集合的显式扩展，须在 ADR-007 列出并单独验收。
- **版本协商**：请求声明、响应回显显式合同版本 header（后端今天没有版本 header，只有 `Authorization`、`Content-Type`、`Idempotency-Key`）；破坏性变更走新路径前缀（`/v2` 已有先例），不做静默兼容——智能体层的提示词与工具描述会缓存旧形状。
- **拒答原因分两层**（与 ADR-009 决策 3 一致）：平台侧确定性层必须新增结构化 `reason`（`src/genie/tools/sql_tools.py:43-44` 今天丢弃 `SqlGuardError.reason`、事件只有自由文本 `error`）；后端错误码层存在折叠（§1.5），判定以 **reason 变体**为准、不以折叠后的码串为准，折叠未拆开前「不可执行」与「无权限」两类在事件里标 `lossy`。

## 5. 超限与预算语义

- 受管路径：413 `RESOURCE_LIMIT`（H4004）整笔失败。
- 独立查询路径统一改为 413（与受管路径一致，超限整笔失败），在身份/拆码切片中**显式 supersede `specs/040:27` 与 release-notes 的历史未决项**；本合同不单方面改已验收规格。
- 平台「多取一行判断截断」取消。
- 预算逐项定值待裁决（§7）：SQL 长度（平台 100 000 字符 vs 后端 16 KiB）、行数、响应字节、时限（平台 1000 行/10s vs 后端 256 KiB/10s 整请求）。

## 6. 前置与依赖

- **本合同是三条线的共同前置**：身份透传与 metric-duckdb（item 21，先定合同草案再排实现切片）、DuckDB 语义规则集 ADR（item 32，排在合同定稿之后）、ADR-009 的跨层检测（决策 7 前置）。ADR-009 在分支 `jimmylu/docs-adr-009-conflict-detection`（PR #17，draft，未合入 main）。
- **两个独立前置**：判分可核对性（§2.1 时间过滤）与结构化口径端点（§2.3），互不阻塞。
- 与冻结门禁、跨层事件 schema 的关系：合同不定字段与门禁规则，只要求事件能带 `metric_source` + `asset.version`（口径解释只认 `metric_source=backend_published_model` 且版本齐备）。

## 7. 待裁决清单

1. `end_user` 的载体与校验方式：**已裁决**——由身份切片定（SSO 前 header-demo，事件标 `end_user_source`）。
2. 预算：过渡期按**取平台与后端两者更严者**；定稿时给统一数值（仍待裁决）；配额归属按 `actor`。
3. 结果集用分页，不引入流式（流式只属聊天代理，独立进程）——**已裁决**。
4. 独立查询路径统一改为 413——**已裁决**；supersede `specs/040:27` 与 release-notes 历史未决项的责任在身份/拆码切片（见 §5）。
5. YAML `version` 是否升 `0.2`（显示名与口径说明字段）：**仍待裁决**；风险：`COMPILER` 常量 bump 会让全部既有快照失效 → `Error::Unavailable(503)`；由 Rust 后端给迁移方案后再定是否需 owner 拍板。
6. 口径端点**不新增 describe 能力**——**已裁决**：055 的 describe 不动，口径只走新增只读路由 `/v1/assets/published/{name}/definition`。
7. 平台侧审计补记录查询的落点与字段——**已裁决**：平台侧审计事件由平台产生、数据访问类由后端唯一权威；平台侧补记属 item 57 / item 41 范围（见 §2.4）。

## 8. 会签

草案 · 2026-12-26 · 数据架构师主笔 · 待产品负责人、安全与治理工程师、评测与质量工程师、Rust 平台后端工程师、智能体研发专家会签。会签前不作为实现或排期依据。
