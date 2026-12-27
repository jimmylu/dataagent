# 后端错误码混装评估：POLICY_BLOCKED 与 RESOURCE_LIMIT

只读核实，仓库 `data_agent`（分支 `jimmylu/research-metric-view-readonly`）。本轮未修改仓库任何文件、未提交、未推送、未建分支、未触碰 PR #15 / PR #16。安全与治理工程师的映射表 `config/audit/code-mapping.md` 不在本工作区（`config/` 下只有 `users.yaml`），按要求未去其它 worktree 查，以下全部按代码自行核实。

---

## 0. 前置事实修正（重要，先看这条）

安全工程师的前提「catalog 路由里 POLICY_BLOCKED 是授权闸门（主体无权）」**与代码不符**。

`metric_catalog::Error::Policy` 全仓只有 3 处（`rg -n 'Error::Policy' crates/`）：

| 位置 | 现状 | 语义 |
|---|---|---|
| `crates/metric-api/src/catalog/managed.rs:154` | `DorisError::InvalidRequest \| DorisError::Rejected(_) \| DorisError::Schema => Error::Policy` | 执行面计划/物理合同不获许可 |
| `crates/metric-catalog/src/store/managed/publish.rs:274` | `if snapshot.queries.is_empty() { return Err(Error::Policy); }` | 发布时快照里没有任何登记查询 |
| `crates/metric-api/src/catalog.rs:112` | `Error::Policy => (StatusCode::UNPROCESSABLE_ENTITY, "POLICY_BLOCKED")` | 映射本身 |

目录侧的**授权拒绝全部走别的码**：`Error::Unauthorized`（401）、`Error::Forbidden`（403）、`Error::NotFound`（404），映射在 `crates/metric-api/src/catalog.rs:104-106`；授权判定在 `crates/metric-catalog/src/store/managed/query.rs:70-73`（`!grants.execute || !grants.sql` → `Forbidden`）、`:105-108`、`:125-128`，以及 `crates/metric-catalog/src/store/managed/governance.rs:380-382`（`!self.principal.managed.audit` → `Forbidden`）。

规格口径与代码一致，也不支持「授权闸门」读法：
- `specs/040-managed-publications/spec.md:18`：「`POLICY_BLOCKED` 表示计划或物理合同不获许可」。
- `specs/047a-sql-console/spec.md:41`：「422 `POLICY_BLOCKED` 表示计划未获许可」。
- `specs/047b-dynamic-sql-policy/spec.md:16`（H4724）：「拒绝仍为 422 `POLICY_BLOCKED`」。

**结论**：不存在「catalog=授权 / compiler=语义」的二分。真正的混装是另外两件事：
1. 查询路径把 14 个 `Reason` 变体中的 9 个折叠成同一个 `POLICY_BLOCKED`（`crates/metric-doris/src/text.rs:26`）。
2. 目录路径比查询路径更粗：`crates/metric-api/src/catalog/managed.rs:154` 的 `Rejected(_)` 直接丢弃 `Reason`，连查询路径已经能区分的 5 个码也一并抹平。

---

## 1. 问题一：POLICY_BLOCKED 混装

### 1.1 结论（建议）

- 建议**不要现在单独拆码**，采用「随身份透传切片一起拆」，但**先做一次不改码、不改合同的审计补列**（见第 4 节最小可行范围）。
- 拆码本身不能让审计可区分：失败事件今天只写 5 列，`reason`/`query_id`/`name` 全为空。必须先补列。
- 「只在审计侧按条件区分」今天不可行：信息在 `managed.rs:154` 和 `text.rs:26` 两处已经丢失，目录响应体也只有 `code`，审计侧没有可用的区分维度。

### 1.2 依据：产生点与映射链路（事实）

**链路 A：独立查询路径 `POST /v1/query/local/{id}`（`--enable-query`）**

- `Reason` 枚举：`crates/metric-compiler/src/backend/mod.rs:152-167`，14 个变体，`#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]`。
- `DorisError`：`crates/metric-doris/src/lib.rs:47-64`，其中 `Rejected(Reason)`（`:50`）。
- 码映射：`crates/metric-doris/src/text.rs:15-47` 的 `impl Error { fn classification(&self) -> (&'static str, &'static str) }`。
  - `:21-25` 五个 `Reason` 已有独立码：`DATA_LOSS`、`MISSING_SOURCE_FACT`、`READ_BLOCKED`、`UNKNOWN_BUILD`、`UNVERIFIED_COMBINATION`。
  - `:26` `_ => "POLICY_BLOCKED"` 覆盖其余 9 个：`UnknownEngine`、`MissingSetting`、`SettingMismatch`、`UnknownOperator`、`UnknownLineage`、`UnverifiedShape`、`LossyOperation`、`PolicyBlocked`、`UnverifiedLocal`。
  - `:29` stage 固定为 `"policy"`。
- HTTP 映射：`crates/metric-api/src/query.rs:58-67` 的 `execution_error`：`Error::InvalidRequest | Error::Rejected(_) => 422`，`Timeout => 504`，`Cancelled => 409`，其余 `_ => 502`；码与 stage 取自 `error.classification()`（`:65`）。
- 响应体：`crates/metric-api/src/query.rs:50-56` 的 `failure`，`{"query_id":…,"error":{"code":…,"stage":…}}`。
- **无审计**：`crates/metric-api/src/query.rs` 全文无 `audit` / `events` / `record_failure`（`rg` 结果为空）。

**链路 B：目录受管路径（`--enable-managed`）**

- `classify`：`crates/metric-api/src/catalog/managed.rs:152-160`
  - `:154` `DorisError::InvalidRequest | DorisError::Rejected(_) | DorisError::Schema => Error::Policy`（**丢 Reason**）
  - `:155` `Timeout => Error::Timeout`；`:156` `Cancelled => Error::Cancelled`
  - `:157` `DorisError::RowLimit | DorisError::ByteLimit => Error::TooLarge`
  - `:158` `_ => Error::Backend`
  - 调用点：`crates/metric-api/src/catalog/managed.rs:211`、`:409`（`:409` 处还有 `DorisError::InvalidRequest if sql => Error::InvalidQuery` 的前置分流）。
- HTTP 映射：`crates/metric-api/src/catalog.rs:98-120` 的 `classification`（穷尽 `match`），`:112` `Error::Policy => (422, "POLICY_BLOCKED")`。
- 响应体：`crates/metric-api/src/catalog.rs:122-144` 的 `catalog_error`。除 `Error::DdlSyntax(offset)`（附 `offset`）与 `Error::RetirementBlocked{..}`（附 `blockers`）外，一律落到 `crates/metric-api/src/catalog.rs:93-96` 的 `failure`，body 只有 `{"error":{"code":code}}`——**没有 stage、没有 reason、没有 detail**。
- 审计写入：`crates/metric-api/src/catalog.rs:441-458`。`:442` 取 `(status, code)`；`:443` `if let Some(managed) = &service.managed`（非受管模式不写失败审计）；`:449` `session.record_failure(action, code, elapsed.as_millis() as i64)`；`:454-457` 写失败时累加 `audit_failures`。
- `record_failure` 实现：`crates/metric-catalog/src/store/managed/governance.rs:393-415`，SQL 为 `INSERT INTO metric.events(workspace,actor,action,outcome,duration_ms) VALUES($1,$2,$3,$4,$5)`——**只写 5 列，错误码写进 `outcome` 列**。

**链路 C：目录发布路径**

- `crates/metric-catalog/src/store/managed/publish.rs:274`：`snapshot.queries.is_empty()` → `Error::Policy` → 同一个 422 `POLICY_BLOCKED`。

### 1.3 响应体与审计今天能区分到什么程度（事实）

**响应体**
- 查询路径：`code` + `stage`（`policy`）。5 个 `Reason` 可区分，9 个不可。
- 目录路径：只有 `code`。连那 5 个已细分的 `Reason` 也被 `managed.rs:154` 抹平。
- 编译路径（对比）：`crates/metric-compiler/src/contract.rs:155-174` 的 `ErrorResponse`/`Diagnostic` 带 `code`/`stage`/`path`/`message`，区分度最高。

**审计**
- `metric.events` 列定义：`crates/metric-catalog/governance.sql:8-25`，15 列：`event_id, created_at, workspace, actor, action, outcome, duration_ms, name, revision, publication, source_id, source_version, binding_version, query_id, reason`。`outcome text NOT NULL`（`:14`）**无 CHECK 约束**，因此写新码串不需要 DDL。
- 失败事件（`record_failure`）只填 `workspace/actor/action/outcome/duration_ms`；`query_id`、`name`、`reason` 全为 NULL。
- `reason` 列只在 `mark()` 路径写入（`crates/metric-catalog/src/store/managed/governance.rs:215-221` 等，revoke/recover 语义）。
- 触发器 `metric.record_change()`（`crates/metric-catalog/governance.sql:32-64`）为 `admit`/`complete` 写全上下文（含 `query_id`）。
- `metric.completions.outcome` 只有 `success/failed/unconfirmed/cancelled`（`crates/metric-catalog/managed.sql:46-53`；`crates/metric-catalog/governance.sql:5-6` 迁移时加了 `cancelled`），**不含错误码**。
- `QueryStatus`（`crates/metric-catalog/src/store/managed/governance.rs:94-102`）只有 `query_id/model/publication/revision/binding_version/state`，**无错误码字段**。

**今天已可行的区分（事实）**
- 准入前 vs 准入后：靠 `admit` / `complete` 触发器事件（`governance.sql:44-53`）。
- 登记查询 vs 临时 SQL：`metric.admissions.query_name`，临时 SQL 写 `'@sql'`（`crates/metric-catalog/src/store/managed/query.rs:272`）。
- **按错误码区分**：`outcome` 列就是码串，且已有验收断言依赖它——`crates/metric-cli/tests/catalog/governance/evolution.rs:345` 断言 `action='read' AND outcome='RESOURCE_LIMIT' AND actor='bulk'`；`specs/058-schema-evolution/evidence.md:32` 记录「被 413 拒绝的请求在 `metric.events` 留有 `action='read'`、`outcome='RESOURCE_LIMIT'` 的记录」。**因此只要 HTTP 码拆开，审计侧按码区分自动成立，代价为零**。

**今天不可行的区分（事实）**
- 具体命中哪个 `Reason`（信息在 `text.rs:26` / `managed.rs:154` 已丢）。
- 命中哪一条预算（`reason` 列为空）。
- 执行面限额 vs 响应体限额（两者都变成 `DorisError::ByteLimit` → `Error::TooLarge`）。
- 查询路径的任何审计（完全无写入）。
- 非 `--enable-managed` 模式的失败审计（`catalog.rs:443` 守卫）。

**运维文档要求今天做不到（事实）**
- `docs/operations.md:465`：「区分原因时对照审计中的失败事件与 `model status` 终态，不要按返回码推断具体规则」——失败事件无 `reason`/`query_id`，`QueryStatus` 无错误码，这条建议不可执行。
- `docs/operations.md:572`：把 `POLICY_BLOCKED` 与 `BINDING_MISMATCH` 并列给同一处置，无法按原因分流。

### 1.4 拆码改造面清单（POLICY_BLOCKED）

| # | 文件:行 | 现状 | 需要做什么 | 风险 / 未知 |
|---|---|---|---|---|
| 1 | `crates/metric-compiler/src/backend/mod.rs:152-167` | `Reason` 14 变体，`Copy` | 拆码不需要改枚举；如需新语义原因才加变体 | 加变体是编译器公共 API 变更 |
| 2 | `crates/metric-doris/src/text.rs:21-29` | 5 个细分码 + `:26` `_ => "POLICY_BLOCKED"` | 给 9 个变体各配稳定码（建议 `UNKNOWN_ENGINE`/`MISSING_SETTING`/`SETTING_MISMATCH`/`UNKNOWN_OPERATOR`/`UNKNOWN_LINEAGE`/`UNVERIFIED_SHAPE`/`LOSSY_OPERATION`/`POLICY_BLOCKED`/`UNVERIFIED_LOCAL`） | 查询路径对外码变更=破坏性；`specs/030:9` 只写「策略或语义拒绝 422」未逐码列举（相对宽松），但 `specs/047a:15` 要求「稳定错误码」 |
| 3 | `crates/metric-api/src/catalog/managed.rs:152-160` | `classify` 丢 `Reason` | 保留 `Reason`（`Error::PolicyBlocked(Reason)` 或返回 `(Error, Option<Reason>)`） | `metric_catalog::Error` 是 `Copy`（`crates/metric-catalog/src/lib.rs:37-38`）；H4004 单测 `managed.rs:459-470` 需同步 |
| 4 | `crates/metric-catalog/src/lib.rs:37-60` | `Error` 枚举 19 变体 | 新增变体（如 `PolicyBlocked(Reason)`、`ResultRowLimit`、`ResultByteLimit`、`ResponseTooLarge`） | 公共枚举；仓库内穷尽 `match` 已核实只有 `catalog.rs:98-120`（`rg 'Error::Policy'/'Error::TooLarge'` 仅命中 `catalog.rs:110,112`、`managed.rs:154,157,463,466`、`publish.rs:274`）；**仓库外消费者未核实** |
| 5 | `crates/metric-api/src/catalog.rs:98-120` | 穷尽映射，`:112` → `(422,"POLICY_BLOCKED")` | 新变体仍映射到既有 `(422,"POLICY_BLOCKED")`（零合同变更），或映射到新码（破坏性） | 新码会破坏 `specs/001:117`「code/stage/path 为稳定机器字段」与 `specs/047a:13,15` |
| 6 | `crates/metric-api/src/catalog.rs:122-144` + `:93-96` | 除 `offset`/`blockers` 外 body 只有 `code` | 如需在响应体带 `reason`，要扩 `catalog_error` | 破坏 `specs/040:18`「错误只返回目录 `error.code`」、`specs/038:40`「错误仅返回 `error.code`」，以及 `scripts/check_console.py:399` 的精确相等断言 |
| 7 | `crates/metric-api/src/catalog.rs:441-458` | `record_failure(action, code, elapsed)` | 传入 `query_id`/`name`/`reason`；**必须在 `:268` 构造 `operation` 之前预捕获** path 里的 `id`/`name` | 事实：`:269` `let Path(path) = path.map_err(\|_\| Error::Invalid)?;` 消费 `path`，失败分支（`:441-459`）只剩 `action`/`error`/`service`/`session`/`started`；`:240-243` 已在闭包前借用过 `path`，预捕获可行 |
| 8 | `crates/metric-catalog/src/store/managed/governance.rs:393-415` | 只写 5 列 | 扩为写 `query_id`/`name`/`reason` | 列已存在（`governance.sql:17,23,24`），`outcome` 无 CHECK（`:14`）→ **无需 DDL**；写入仍受 `catalog.rs:445-452` 的剩余 10 秒预算约束 |
| 9 | `crates/metric-catalog/src/store/managed/publish.rs:274` | 空 `queries` → `Error::Policy` | 若拆码，给独立码（如 `NO_REGISTERED_QUERY`）或保留 | 该情形超出 `specs/040:18`「计划或物理合同不获许可」的口径（推断为历史遗留） |
| 10 | `crates/metric-cli/src/console/output.rs:44-89` | 码白名单 + `:66` `.unwrap_or("SERVICE_ERROR")` + `:77` `POLICY_BLOCKED` 提示 | 新码必须进白名单与 hint 表 | 不改则新码静默显示为 `SERVICE_ERROR`（用户可见回归） |
| 11 | `crates/metric-client/src/lib.rs:17-21` | `Failure::{Input, Service, Rejected{status, detail}}`，不按码分支 | 无需改 | 仓库外按 `detail["code"]` 分支的调用方需同步（未核实） |

**Doris 专用 vs 公共路径**
- Doris 专用：`crates/metric-api/src/catalog/managed.rs:152-160`（`classify(DorisError)`，Doris 14 变体 → 目录 5 类）、`crates/metric-doris/src/text.rs:15-47`（查询路径专用分类）。
- 公共：`crates/metric-api/src/catalog.rs:98-120`（HTTP 映射）、`:122-144`（响应体）、`crates/metric-catalog/src/store/managed/governance.rs:393-415`（审计）、`crates/metric-cli/src/console/output.rs:44-89`（CLI 展示）、`crates/metric-compiler/src/lib.rs:76`（`ErrorCode` 码串）。

### 1.5 对规格与验收的影响（POLICY_BLOCKED）

**写进合同/文档的码**
- `specs/001-semantic-compile/spec.md:117`：`code/stage/path` 为稳定机器字段，`message` 不作为精确匹配合同。
- `specs/040-managed-publications/spec.md:18`：错误只返回目录 `error.code`；`POLICY_BLOCKED` 表示计划或物理合同不获许可。
- `specs/047a-sql-console/spec.md:13`：既有子命令的「错误码」保持 044、046 合同；`:15`：表格模式用「稳定错误码」；`:41`：422 `POLICY_BLOCKED` 表示计划未获许可。
- `specs/047b-dynamic-sql-policy/spec.md:16`（H4724）：「拒绝仍为 422 `POLICY_BLOCKED`」；`specs/047b-dynamic-sql-policy/spec.toml:2` `status = "implemented"`。
- `specs/044-server-client-split/spec.md:17`（H4403）：核对路径、认证隔离、UUID、正文与错误码。
- `specs/030-doris-query-api/spec.md:9`：策略或语义拒绝 422（未逐码列举）；错误只含 `query_id` 与 `error.code/stage`。
- `docs/operations.md:440`、`:447`、`:465`、`:572`；`docs/cli-deployment.md:554`。

**断言（拆码会被打破的）**
- `scripts/check_compose.py:253`、`:256`、`:259`（`(shifted, 422, 'POLICY_BLOCKED', 'fixed')`、窗口函数用例 `'tester'`）。
- `scripts/check_console.py:147`（mock 返回 `dict(error=dict(code='POLICY_BLOCKED', message=TOKEN))`）、`:296`（`self.wait('POLICY_BLOCKED')`）、`:399`（`self.assertEqual(error['error'], dict(code='POLICY_BLOCKED'))`——**精确相等，body 多任何字段即失败**）。
- `crates/metric-cli/tests/catalog/managed.rs:221`、`:399`、`:404`。
- `crates/metric-cli/tests/catalog/governance/evolution.rs:462`、`:527`、`:602`、`:613`。
- `crates/metric-cli/tests/catalog/governance/registration.rs:274`、`:652`。
- `crates/metric-doris/src/tests.rs:1033`、`:1037`（断言 `Some(Error::Rejected(Reason::PolicyBlocked))`，断的是 `Reason` 不是码，拆码不受影响）。
- `crates/metric-compiler/tests/backend_capabilities.rs:342`（`report.reasons.contains(&Reason::PolicyBlocked)`，同上）。

**门禁约束**
- `scripts/check_specs.py:10-46`：`spec.md` 中 `H\d{3,}` 集合必须与 `spec.toml` 的 `[[acceptance]]` 完全一致（`:44-46`），且 `test_file` 必须存在并含 `test_name`（`:36-40`）。改动已 `implemented` 切片的断言，必须同步 `spec.toml` 或另立切片。
- `specs/040-managed-publications/spec.toml:20-22`：H4004 → `test_file = "crates/metric-api/src/catalog/managed.rs"`、`test_name = "reader_limits_map_to_resource_limit"`。

**是否破坏性变更 / 需要 supersede**
- 是。目录侧加响应体字段破坏 `specs/038:40`、`specs/040:18` 与 `scripts/check_console.py:399`；改码破坏 `specs/001:117`、`specs/047a:13,15`、`specs/047b:16`（H4724 已验收）。
- **无错误码版本协商机制**：未见任何错误码版本字段或协商（未核实 `specs/046-remote-api-tls` 的错误码条款）。因此只能靠 supersede + release note。
- 先例：`docs/plans/2026-12-22-release-readiness/release-notes.md:87`、`:139` 把「改码」当行为变更公告。

---

## 2. 问题二：RESOURCE_LIMIT 混装

### 2.1 结论（建议）

- RESOURCE_LIMIT 的混装比 POLICY_BLOCKED 更宽：**同一个码串横跨 4 个 HTTP 状态（413/422/502 各自不同层）**，目录侧 15 个产生点里只有 1 个是执行面限额。
- 建议只拆「执行面 vs 响应体 vs 目录内部预算」三类，且**对外仍可保持 413 `RESOURCE_LIMIT`**，把区分放进审计 `reason` 列。目录内部 13 处尺寸/预算型 `TooLarge` 不建议拆码（成本高、价值低）。
- 编译路径（`ErrorCode::ResourceLimit`）已经带 `stage`/`path`，今天就能区分预算项，**不建议拆**。

### 2.2 依据：产生点与映射链路（事实）

**413 · 目录路径**：`crates/metric-api/src/catalog.rs:110` `Error::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "RESOURCE_LIMIT")`。`Error::TooLarge` 产生点共 15 处：

| # | 位置 | 语义 |
|---|---|---|
| 1 | `crates/metric-catalog/src/lib.rs:73` | `parse_request`：请求体 > `MAX_REQUEST_BYTES` |
| 2 | `crates/metric-catalog/src/snapshot.rs:237` | `check_size`：序列化快照 > `MAX_REQUEST_BYTES` |
| 3 | `crates/metric-catalog/src/store.rs:318` | 修订快照文本 > `MAX_REQUEST_BYTES` |
| 4 | `crates/metric-catalog/src/store/registration.rs:178` | 来源 metadata > `MAX_REQUEST_BYTES - 512` |
| 5 | `crates/metric-catalog/src/store/graph.rs:37` | `bounded()`：序列化值 > `MAX_REQUEST_BYTES` |
| 6 | `crates/metric-catalog/src/store/graph.rs:44` | `budget()`：`visits > MAX_VISITS` 或 `depth > MAX_DEPTH` |
| 7 | `crates/metric-catalog/src/store/managed/objects.rs:201` | describe item > `MAX_REQUEST_BYTES` |
| 8 | `crates/metric-catalog/src/store/managed/objects.rs:358` | `rows > filter.limit` 或 body > `MAX_REQUEST_BYTES` |
| 9 | `crates/metric-catalog/src/store/managed/query.rs:76` | scoped SQL > `MAX_SQL_BYTES` |
| 10 | `crates/metric-catalog/src/store/managed/query.rs:132` | SQL > `MAX_SQL_BYTES` |
| 11 | `crates/metric-catalog/src/store/managed/discovery.rs:154` | discovery detail > `MAX_REQUEST_BYTES` |
| 12 | `crates/metric-catalog/src/store/managed/evolution.rs:413` | `rows > MAX_DEPENDENTS` |
| 13 | `crates/metric-catalog/src/store/managed/evolution.rs:492` | dependents body > `MAX_REQUEST_BYTES` |
| 14 | `crates/metric-api/src/catalog.rs:373` | HTTP body `to_bytes(body, MAX_REQUEST_BYTES)` 失败 |
| 15 | `crates/metric-api/src/catalog/managed.rs:157` | `DorisError::RowLimit \| DorisError::ByteLimit => Error::TooLarge`（**唯一执行面**） |

另有响应体超限：`crates/metric-api/src/catalog/managed.rs:443` 成功响应序列化后 `bytes.len() > MAX_REQUEST_BYTES` → `DorisError::ByteLimit`，经 `:409` 的 `classify` 落到同一个 `Error::TooLarge`。

**413 · 独立查询路径**：`crates/metric-api/src/query.rs:147`，`BytesRejection` 为 413 时硬编码 `failure(error.status(), Some(id), "RESOURCE_LIMIT", "request")`。

**413 · 编译/评估路径**：`crates/metric-api/src/lib.rs:97-109`，`payload()` 把 413 的 `BytesRejection` 转成 `ErrorCode::ResourceLimit` + `Stage::Request` + 「请求体超过256 KiB」。

**422 · 编译/评估路径**：`ErrorCode::ResourceLimit`（码串在 `crates/metric-compiler/src/lib.rs:76`）经 `crates/metric-api/src/lib.rs:150-158` 的 `_ => StatusCode::UNPROCESSABLE_ENTITY`。src 侧产生点 14 处：`crates/metric-compiler/src/contract.rs:71`、`sql.rs:404`、`:415`、`sql_source.rs:210`、`:467`、`:584`、`definition.rs:124`、`definition/derived.rs:22`、`:151`、`query.rs:322`、`metric_view.rs:172`、`:254`、`crates/metric-interop/src/document.rs:65`、`:255`。

**502 · 独立查询路径（不同码但同族）**：`crates/metric-doris/src/text.rs:39-40`（`RowLimit → "ROW_LIMIT"`、`ByteLimit → "BYTE_LIMIT"`，stage `"execute"`），状态码由 `crates/metric-api/src/query.rs:58-66` 的 `_ => 502` 决定。`specs/040-managed-publications/spec.md:27` 明确「独立查询路径的 502 `ROW_LIMIT` / `BYTE_LIMIT`（CLI 退出 1）不变」。

**客户端自生（与服务端无关，但共用同一字符串）**：`crates/metric-cli/src/main.rs:146`、`crates/metric-cli/src/console.rs:43`、`crates/metric-cli/src/console/editor.rs:237`。

### 2.3 响应体与审计可区分性（事实）

- 目录响应体只有 `code`（`catalog.rs:93-96`）→ 15 个产生点全部同码同体。
- 查询路径有 `code` + `stage`，`request`（`:147`）与 `execute`（`text.rs:39-40`）可区分。
- 编译路径有 `code`/`stage`/`path`/`message`（`crates/metric-compiler/src/contract.rs:155-174`）→ 预算项今天已可区分（`specs/062-semantic-interoperability/spec.md:167`、`:169` 就是靠 stage/path 区分 413 request 与 422 definition）。
- 审计：目录失败事件 `outcome='RESOURCE_LIMIT'`，已验收（`crates/metric-cli/tests/catalog/governance/evolution.rs:345`、`specs/058-schema-evolution/evidence.md:32`）。但行/字节超限、响应体 256 KiB 超限、依赖数超限、SQL 16 KiB 超限**同码同列**，`reason` 为空 → 不可区分。
- 查询路径无审计。
- **手册冲突（事实）**：`docs/operations.md:574` 对「读取器行数或字节超限」与「成功响应体超过 256 KiB」给出**相反**处置（前者提高 `max_rows`/`max_bytes` 重新发布，后者提高限额无效、只能收紧查询），但响应与审计都无法判断命中哪一条。

### 2.4 拆码改造面清单（RESOURCE_LIMIT）

| # | 文件:行 | 现状 | 需要做什么 | 风险 / 未知 |
|---|---|---|---|---|
| 1 | `crates/metric-api/src/catalog/managed.rs:152-160` | `RowLimit \| ByteLimit` 合并为 `TooLarge` | 拆成「读取器行超限 / 读取器字节超限 / 响应体超限」三个目录错误 | `:443` 产生的响应体 `ByteLimit` 与读取器 `ByteLimit` 同型，需在 `:443` 换用不同 `DorisError` 或在 classify 前带标记；H4004 单测 `:459-470` 与 `specs/040:27` 需同步 |
| 2 | `crates/metric-catalog/src/lib.rs:37-60` | `Error` 枚举 | 新增 `ResultRowLimit`/`ResultByteLimit`/`ResponseTooLarge` | 公共枚举；`catalog.rs:98-120` 穷尽 match 需同步；仓库外消费者未核实 |
| 3 | `crates/metric-api/src/catalog.rs:98-120` | `:110` → `(413,"RESOURCE_LIMIT")` | 新变体仍映射到 `(413,"RESOURCE_LIMIT")`（零合同变更）或新码 | 新码破坏 `specs/040:16,18,27`、`specs/047a:41`、`specs/038:40`、`specs/058:43`、`docs/integration.md:257` |
| 4 | `crates/metric-api/src/catalog.rs:441-458` + `crates/metric-catalog/src/store/managed/governance.rs:393-415` | 失败事件 5 列 | 补 `query_id`/`name`/`reason`（`reason` 写具体预算项） | 无需 DDL；`outcome` 无 CHECK |
| 5 | `crates/metric-api/src/query.rs:147` | 硬编码 `RESOURCE_LIMIT`/`request` | 与目录同码不同层；执行面超限已是 `ROW_LIMIT`/`BYTE_LIMIT`（502），无需改 | `docs/plans/2026-12-22-release-readiness/release-notes.md:87` 记录「查询路径是否也改为 413 待 owner 决定」——**是否已裁决未核实** |
| 6 | `crates/metric-api/src/lib.rs:97-109` + `:150-158` | 413 走 `payload` 硬编码、其余 `_ => 422` | 编译侧不建议拆（已有 stage/path） | 若拆需动 14 处 src 产生点 + 大量测试（`crates/metric-compiler/tests/*`、`crates/metric-api/tests/*`、`crates/metric-cli/tests/*`） |
| 7 | `crates/metric-catalog/src/lib.rs:73`、`snapshot.rs:237`、`store.rs:318`、`store/registration.rs:178`、`store/graph.rs:37,44`、`store/managed/objects.rs:201,358`、`store/managed/query.rs:76,132`、`store/managed/discovery.rs:154`、`store/managed/evolution.rs:413,492` | 13 处目录内部尺寸/预算型 `TooLarge` | **建议不拆码**，只在审计 `reason` 里区分 | 拆则需逐个改 + 逐个补测试，收益仅审计粒度 |
| 8 | `crates/metric-cli/src/console/output.rs:44-89` | 白名单含 `RESOURCE_LIMIT`（`:63`），无专属 hint（落到 `_ => "请检查输入。"`） | 新码需进白名单与 hint | 不改则显示 `SERVICE_ERROR` |

### 2.5 对规格与验收的影响（RESOURCE_LIMIT）

**写进合同/文档的码**
- `specs/040-managed-publications/spec.md:16`、`:18`、`:27`（H4004）；`specs/040-managed-publications/evidence.md:36`、`:54`、`:87`、`:93`、`:101`、`:112`；`specs/040-managed-publications/tasks.md:7`。
- `specs/047a-sql-console/spec.md:41`（413 超限）；`specs/038-doris-deployment`（`specs/038*/spec.md:40`：413 超大）；`specs/001-semantic-compile/spec.md:133`（body 或结构预算超限 413 或 422 `RESOURCE_LIMIT`/`request`）。
- `specs/062-semantic-interoperability/spec.md:167`（413 `RESOURCE_LIMIT`/`request`）、`:169`（422 `RESOURCE_LIMIT`/`definition`/`/document`）。
- `specs/058-schema-evolution/spec.md:43`（413 `RESOURCE_LIMIT`：依赖版本超过 32 个或响应超限）。
- 预算型合同：`specs/002-sql-source/spec.md:68`、`:69`；`specs/003-computed-dimensions/spec.md:17`；`specs/004-scalar-dimensions/spec.md:18`；`specs/005-arithmetic-dimensions/spec.md:11`；`specs/006-measure-input-expressions/spec.md:14`；`specs/007-typed-aggregates/spec.md:21`；`specs/018-derived-measures/spec.md:9`；`specs/019-measure-filtering/spec.md:18`；`specs/021-sql-source-derived-tables/spec.md:9`；`specs/022-sql-source-cte/spec.md:11`；以及 `specs/009`/`010`/`011` 的 evidence。
- 文档：`docs/integration.md:257`；`docs/operations.md:439`、`:574`；`docs/plans/2026-12-22-release-readiness/release-notes.md:13`、`:87`、`:139`。

**断言**
- `crates/metric-api/src/catalog/managed.rs:459-470`（H4004，`specs/040-managed-publications/spec.toml:20-22` 映射）。
- `crates/metric-api/tests/assess.rs:135`、`:159`；`crates/metric-api/tests/compile.rs:107`、`:199`。
- `crates/metric-cli/tests/query/http.rs:103`；`crates/metric-cli/tests/query.rs:132`；`crates/metric-cli/tests/compile.rs:1189`、`:1196`、`:1210`；`crates/metric-cli/tests/assess.rs:215`、`:218`。
- `crates/metric-cli/tests/catalog/acceptance/scale.rs:352`；`crates/metric-cli/tests/catalog/acceptance/observability.rs:61`、`:72`；`crates/metric-cli/tests/catalog/governance/evolution.rs:301`、`:345`。
- `crates/metric-catalog/src/tests.rs:179`、`:316`（断言 `Error::TooLarge`）。
- **`scripts/check_compose.py`、`scripts/check_console.py`、`scripts/check_tls.py`、`acceptance/lab.py` 中无 RESOURCE_LIMIT 断言**（`rg` 结果为空）——拆 RESOURCE_LIMIT 不触碰这三个门禁脚本。

**破坏性判定**
- 改码破坏上列合同；只补审计列不破坏任何断言。
- 先例证明「改码=行为变更」需公告：`docs/plans/2026-12-22-release-readiness/release-notes.md:87`、`:139`；其中 `:87` 的「查询路径是否也改为 413 待 owner 决定」至今未见结论（未核实）。

---

## 3. 三选一建议与理由

**建议：选 2 —— 随身份透传切片一起拆码；但在此之前先做一次不改码、不改合同的审计补列（第 4 节）。**

理由（每条都有代码依据）：

1. **只拆码不补列，审计仍然不可区分。** 失败事件只写 5 列（`crates/metric-catalog/src/store/managed/governance.rs:400-412`），`reason`/`query_id`/`name` 全空；`QueryStatus` 也无错误码（`:94-102`）。
2. **「只在审计侧按条件区分」今天不可行。** 目录侧 `Reason` 在 `crates/metric-api/src/catalog/managed.rs:154` 被丢弃，查询侧 9 个 `Reason` 在 `crates/metric-doris/src/text.rs:26` 被折叠；目录响应体只有 `code`（`crates/metric-api/src/catalog.rs:93-96`）。审计侧没有可用的区分维度。
3. **拆码是破坏性变更，且没有版本协商。** 依据 `specs/001-semantic-compile/spec.md:117`、`specs/047a-sql-console/spec.md:13`/`:15`、`specs/040-managed-publications/spec.md:18`（只返回 `error.code`）、`specs/038*/spec.md:40`，以及 `scripts/check_console.py:399` 的精确相等断言。与身份透传切片共用一次 supersede + 一次 release note，成本最低、评审面最集中。
4. **CLI 会静默降级。** `crates/metric-cli/src/console/output.rs:66` 的 `.unwrap_or("SERVICE_ERROR")` 会把任何新码显示成 `SERVICE_ERROR`；必须与拆码同批改白名单与 hint。
5. **不做拆码也可以先解决一半问题。** `outcome` 列已经是码串且无 CHECK 约束（`crates/metric-catalog/governance.sql:14`），补 `reason`/`query_id` 后，审计侧即可按「码 + 原因 + 查询」区分，零合同风险。

**前置条件（需要裁决）**
- (a) 是否接受对外码表变更（若是，需要 supersede 哪些切片：040、047a、047b、001、038、058）。
- (b) 是否允许目录错误体增加 `reason`/`detail` 字段（会破坏 `specs/038*/spec.md:40`、`specs/040-managed-publications/spec.md:18` 与 `scripts/check_console.py:399`）。
- (c) 独立查询路径是否统一改为 413（`docs/plans/2026-12-22-release-readiness/release-notes.md:87` 未决）。
- (d) 审计列扩展是否需要迁移窗口——**不需要 DDL**，列已存在（`crates/metric-catalog/governance.sql:17,23,24`）。
- (e) 明确不在 PR #15 / PR #16 里顺手改（本轮遵守）。

**需要谁裁决**
- 码表变更与 supersede 范围：规格 owner（040/047a/047b/001/038/058）+ 项目经理。
- 审计列与 `reason` 词表：安全与治理工程师（与 `config/audit/code-mapping.md` 对齐，该文件不在本工作区）。
- 查询路径 413/502 统一：owner（release-notes:87 的历史未决项）。
- CLI 白名单与 hint：CLI 负责人。

---

## 4. 如果现在拆：最小可行范围（零合同变更）

目标：让审计可区分，**HTTP 状态码、错误码串、响应体全部不变**。改动 4 个文件、5 个点：

1. `crates/metric-catalog/src/store/managed/governance.rs:393-415`
   - 现状：`INSERT INTO metric.events(workspace,actor,action,outcome,duration_ms)`。
   - 做什么：扩为写 `query_id`、`name`、`reason` 三列（列已存在，`crates/metric-catalog/governance.sql:17,23,24`；`outcome` 无 CHECK，`:14`）→ **无 DDL**。
   - 风险：写入仍受 `crates/metric-api/src/catalog.rs:445-452` 的剩余 10 秒预算约束；写失败只累加 `audit_failures`，不阻断响应（现状如此）。

2. `crates/metric-api/src/catalog.rs:441-458`
   - 现状：`session.record_failure(action, code, elapsed)`（`:449`），managed 守卫在 `:443`。
   - 做什么：在 `:268` 构造 `operation` 之前预捕获 path 中的 `id`/`name`（`:269` `let Path(path) = path.map_err(...)` 会消费 `path`，失败分支拿不到），并把由 `error` 派生的 `reason` 一并传入。
   - 风险：预捕获需 clone 字符串；`:240-243` 已在闭包前借用 `path`，不冲突。

3. `crates/metric-api/src/catalog/managed.rs:152-160`
   - 现状：`:154` 丢 `Reason`；`:157` 把 `RowLimit`/`ByteLimit` 合并。
   - 做什么：`Error::Policy` 改为带 `Reason` 的新变体；`RowLimit` / 读取器 `ByteLimit` / 响应体 `ByteLimit`（`:443` 产生）拆成三个不同变体。
   - 风险：`metric_catalog::Error` 是 `Copy`（`crates/metric-catalog/src/lib.rs:37-38`），`metric-catalog` 已依赖 `metric-compiler`（`crates/metric-catalog/Cargo.toml:11`），`Reason` 可直接用。

4. `crates/metric-api/src/catalog.rs:98-120`
   - 做什么：为新变体加映射条目，**仍返回 `(422,"POLICY_BLOCKED")` / `(413,"RESOURCE_LIMIT")`**；响应体不动（`catalog_error` 不改）。
   - 风险：无对外变化；`scripts/check_console.py:399` 的精确相等断言不受影响。

5. 同步 H4004 单测 `crates/metric-api/src/catalog/managed.rs:459-470`（`classify` 断言需改为新变体；`specs/040-managed-publications/spec.toml:20-22` 的 `test_file`/`test_name` 不变，`scripts/check_specs.py:36-46` 仍通过）。

**不包含**：改码串、改响应体、改 `specs/`、改 CLI 白名单、改查询路径。做完这一步，审计即可按「码 + reason + query_id + name」区分，且对外零破坏。

---

## 5. 事实 / 推断 / 未核实

**事实**（本报告所有 `file:line` 均已在当前工作区核实）
- 第 0 节的三处 `Error::Policy` 与授权码（401/403/404）的分工。
- 第 1.2、1.3、2.2、2.3 的映射链路、列定义、审计写入列、断言位置。
- 第 1.4、2.4 的改造面清单行号。
- 第 1.5、2.5 的规格与断言清单。
- `crates/metric-api/src/query.rs` 无任何审计写入。
- 仓库内对 `metric_catalog::Error` 的穷尽 `match` 只有 `crates/metric-api/src/catalog.rs:98-120`（`rg 'Error::Policy'` / `'Error::TooLarge'` 全量命中已列出）。

**推断**
- `crates/metric-catalog/src/store/managed/publish.rs:274` 的「无登记查询」归入 `POLICY_BLOCKED` 超出 `specs/040-managed-publications/spec.md:18` 的口径，属历史遗留。
- 目录内部 13 处尺寸/预算型 `TooLarge` 保持同码、只在审计 `reason` 区分，是成本最低的划分。
- 拆码后若不同步 `crates/metric-cli/src/console/output.rs:44-89`，新码会显示为 `SERVICE_ERROR`（由 `:66` 的 `unwrap_or` 推出）。
- 编译路径已有 `stage`/`path`，拆 `ErrorCode::ResourceLimit` 的边际收益低于目录侧。

**未核实**
- `config/audit/code-mapping.md` 不在本工作区，未去其它 worktree 查。
- `specs/046-remote-api-tls/spec.md` 的错误码条款未逐条读。
- `specs/062-semantic-interoperability/spec.md:188`、`specs/063-catalog-acceptance/spec.md:51` 的「兼容」段落未读。
- `docs/plans/2026-12-22-release-readiness/release-notes.md:87` 的未决问题是否已有后续裁决。
- 仓库外消费者是否按 `detail["code"]` 分支；`metric_catalog::Error` 是否被仓库外穷尽 `match`。
- `specs/047b-dynamic-sql-policy/spec.toml:20-24` 各验收项的 `test_file` 未逐个打开核对断言内容。
- 门禁九阶段中除 `check_specs`/`check_console`/`check_compose` 外，其余阶段是否对错误码有隐式断言未逐个脚本通读。

---

## 6. 与既有规格/文档不一致或有真空的点

1. `docs/operations.md:465` 要求「对照审计中的失败事件与 `model status` 终态区分原因，不要按返回码推断」——今天不可执行：失败事件无 `reason`/`query_id`（`crates/metric-catalog/src/store/managed/governance.rs:400-412`），`QueryStatus` 无错误码（`:94-102`）。
2. `docs/operations.md:574` 对两种 413（读取器限额 vs 响应体 256 KiB）给出相反处置，但响应体与审计都无法区分（`crates/metric-api/src/catalog/managed.rs:157` 与 `:443` 汇入同一 `Error::TooLarge`）。
3. `specs/040-managed-publications/spec.md:18`「错误只返回目录 `error.code`」与 `specs/038*/spec.md:40`「错误仅返回 `error.code`」，同安全审计需要 `reason`/`detail` 直接冲突：要么改规格，要么审计只能靠 `outcome` 列里的码串。
4. 目录 `POLICY_BLOCKED` 覆盖 `crates/metric-catalog/src/store/managed/publish.rs:274` 的「发布快照无登记查询」，与 `specs/040-managed-publications/spec.md:18`「计划或物理合同不获许可」的口径不符。
5. 独立查询路径（`--enable-query`）完全无审计、无主体概念；`crates/metric-api/src/query.rs:123-141` 的 `Service::cancel` 无归属校验，与 `specs/030-doris-query-api/spec.md:9`「仅可取消该身份在本进程提交的活动任务」存在实现缺口（本轮复核仍成立）。
6. 全仓无错误码版本协商机制：任何拆码都是破坏性变更，只能靠 supersede + release note，没有协商退路。
7. `scripts/check_console.py:399` 用 `assertEqual(error['error'], dict(code='POLICY_BLOCKED'))` 精确相等，把「响应体只有 code」钉死在门禁里——任何给目录错误体加字段的改动都会先撞门禁，而不是先撞规格评审。
