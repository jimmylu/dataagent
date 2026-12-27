# item 54 补充评估（只读调研）

## 0. 基准 ref 与结论

- 基准 ref：`origin/main`，commit `fb243e9b3e7c567e84a94be3148c892fcae6dbd6`。已确认 `5412fa8a21b80c8a9f6cdfb4dc4ed93bbbd2f6eb`（PR #7）是它的祖先；本地 `main` 仍为 `30d3dd720abb9df2b5c79e3478c365bb01c4e5c1`，不能作为基准。以下所有 `file:line` 均按 `origin/main` 读取。
- A 结论：如果 item 54 只要求审计 `reason` 能区分“口径/不可执行”与请求错误，最小方案是 (a)，但必须补兼容映射；如果“保留 code/stage/path”是硬验收，选 (b-lite)，且要把诊断带到审计出口。不要选 (c)。
- B 结论：独立查询路径的审计建议**单列**，不纳入 item 54；共享令牌只产生服务身份，不能代替逐用户审计。若要做过渡可见性，另开一个明确标注“service-account audit”的小切片。
- C 结论：INV-11 可用一个对外仍映射 404 的内部错误变体实现，但必须限定在新端点专用 helper，避免改变现有所有 `Principal::model` 行为；审计事件不记路径/URI/端点名即可保留现有路由名。成功读的 fail-closed 503 与 `047a:41` 一致；现有失败审计继续 best-effort、不得阻断。

## A. 编译错误保留 code/stage/path

### A.1 现状类型与可取字段

- `metric_compiler::compile` 的签名是 `Result<CompiledQuery, CompileError>`：`crates/metric-compiler/src/lib.rs:290`。
- `CompileError` 定义：`crates/metric-compiler/src/lib.rs:99-106`。字段是公开的 `code: ErrorCode`、`stage: Stage`、`path: String`、`message: String`；没有 `code()` 方法，调用方直接读字段。
- `ErrorCode` 定义：`crates/metric-compiler/src/lib.rs:28-46`；稳定码串在 `crates/metric-compiler/src/lib.rs:60-81`，包含 `InvalidRequest`、`UnsupportedSyntax`、`UnknownRelation`、`UnknownField`、`InvalidMeasure`、`InvalidQuery`、`TypeError`、`ResourceLimit` 等。
- `Stage` 定义：`crates/metric-compiler/src/lib.rs:48-58`；阶段串在 `:84-95`（`request/definition/catalog/query_parse/query_bind/plan/internal`）。
- 对外诊断形状：`Diagnostic` 在 `crates/metric-compiler/src/contract.rs:146-152`，`ErrorResponse` 在 `:154-174`；`From<CompileError>` 在这里把 `code/stage/path` 转成 JSON 字符串（内部错误会脱敏成 `internal`）。
- 丢失点确实是两处 `map_err(|_| Error::InvalidRequest)?`：`crates/metric-doris/src/policy.rs:271`（登记查询）与 `crates/metric-doris/src/policy.rs:313`（普通/动态查询）。在 `:313` 的错误闭包中，`CompileError` 仍在手，能拿到 `code`、`stage`、`path`、`message`；当前 `|_|` 把它们全丢了。
- `metric_doris::Error` 当前是 `crates/metric-doris/src/lib.rs:46-64`，只有无 payload 的 `InvalidRequest`；`Reason` 是 `crates/metric-compiler/src/backend/mod.rs:152-168`，目前没有 `UnsupportedSyntax`。`Reason` 是 `Copy`，`metric_doris::Error` 不是 `Copy`（也未 `Clone`）。
- 独立查询分类：`crates/metric-doris/src/text.rs:14-45`；`InvalidRequest` 返回 `("INVALID_REQUEST","compile")`（`:18`），`Rejected(Reason)` 的未列分支落到 `POLICY_BLOCKED/policy`（`:19-28`）。HTTP 状态由 `crates/metric-api/src/query.rs:58-67` 决定，`InvalidRequest | Rejected(_)` 都是 422。
- 受管登记查询分类：`crates/metric-api/src/catalog/managed.rs:152-160`，`InvalidRequest | Rejected(_) | Schema` 全部成为目录 `Error::Policy`。受管 SQL 提交另在 `crates/metric-api/src/catalog/managed.rs:407-410` 把 `InvalidRequest if sql` 变成 `Error::InvalidQuery`；`sql` 包含 `Submission::Sql` 与 `Submission::Scoped`（`:26-31,331`）。

### A.2 三种最小改法对比

| 改法 | 做法 | 侵入性/波及面 | 保留字段 | 对外码串 | 测试影响 |
|---|---|---|---|---|---|
| (a) Reason 分流 | 在 `policy.rs:271/313` 按 `ErrorCode::UnsupportedSyntax` 生成 `Error::Rejected(Reason::UnsupportedSyntax)` | 最小；改 `Reason`、两处 policy、`text.rs`/`managed.rs` 兼容分支 | 只保留“unsupported syntax”这一语义，**不保留 stage/path** | 不加兼容会变（见 A.3）；加兼容可保持 | 必须新增 policy/HTTP 回归；不改兼容分支会改既有码串断言 |
| (b) Error 变体 | `metric_doris::Error::Compile(Box<CompileDiagnostic>)`，诊断含 `code/stage/path`（不必带 message） | 中等；要改所有 Doris 消费 match，且审计穿过 managed 边界时还要携带上下文 | 可保留三者 | 显式兼容映射时不变；直接暴露 compile code 会变 | 新增字段/HTTP/审计测试；若改 catalog Error payload 会扩大 |
| (c) 旁路记录 | 不改 Error，另存 request-scoped/全局上下文，或把 payload 塞回 `InvalidRequest` | 看似小，实际更大：要跨 `spawn_blocking`、registry、`Session::complete` 和 HTTP 审计；全局/thread-local 会串请求 | 可设计成保留，但不天然持久 | 可不变 | 需要并发、取消、错误路径测试；若给 `InvalidRequest` 加字段，已是 (b) 且破坏所有构造点 |

补充：
- `metric_doris::Error` 当前没有 `Copy` 或尺寸断言；没有搜索到 `size_of::<...Error>`/Copy 假设。新增 `Box<CompileDiagnostic>` 可避免枚举体变大；直接内联 `CompileError` 会显著变大，但仍不会破坏现有 `Copy`（因为本来就不是 Copy）。
- `metric_catalog::Error` 目前是 `Copy`（`crates/metric-catalog/src/lib.rs:37-62`），`crates/metric-api/src/catalog.rs:442` 分类后又在 `:459` 使用 `error`。不要把带 `String` 的诊断直接塞进这个枚举而不先处理复制/所有权；更小的做法是让 managed 层返回一个带诊断的审计上下文，或把诊断作为独立的 `AuditFailure` 传递。

### A.3 对外码串逐条判定

**当前基线**
- 独立查询：`Error::InvalidRequest` -> `("INVALID_REQUEST","compile")`（`text.rs:18`），HTTP 422（`query.rs:60`）。
- 受管 SQL：编译错误先成为 `DorisError::InvalidRequest`，`managed.rs:408` 在 `sql` 分支变成目录 `Error::InvalidQuery`，对外 422 `INVALID_QUERY`（`catalog.rs:102`）。
- 受管登记查询：`managed.rs:154` 把 `DorisError::InvalidRequest` 变成目录 `Error::Policy`，对外 422 `POLICY_BLOCKED`（`catalog.rs:112`）。

**选 (a) 后**
- 独立查询：`Reason::UnsupportedSyntax` 是新 `Rejected(_)`，会命中 `text.rs:26` 的 `_ => "POLICY_BLOCKED"`，所以从 `INVALID_REQUEST/compile` 变成 `POLICY_BLOCKED/policy`。状态仍 422（`query.rs:60`），但码串和 stage 都变了。
  - 若要保留旧码串：在 `crates/metric-doris/src/text.rs:18-19` 增加 `Error::Rejected(Reason::UnsupportedSyntax) => return ("INVALID_REQUEST","compile")`（放在通用 `Rejected` 前）。
  - 若接受新码串：需在 `text.rs:20-28` 显式加 `UnsupportedSyntax` 分支，并更新 030/044/046 合同与测试；不能让它误落 `POLICY_BLOCKED`。
- 受管 SQL：`Error::Rejected(Reason::UnsupportedSyntax)` 不再匹配 `managed.rs:408` 的 `InvalidRequest if sql`，而走 `classify` 的 `Rejected(_) => Error::Policy`，因此从 `INVALID_QUERY` 变成 `POLICY_BLOCKED`（均 422）。保留旧码需在 `managed.rs:407-410` 的 `match` 前加 `DorisError::Rejected(Reason::UnsupportedSyntax) if sql => Error::InvalidQuery`。
- 受管登记查询：原本就是 `InvalidRequest -> Error::Policy`，新 `Rejected` 仍被 `managed.rs:154` 映射为 `Error::Policy`，**不改变**。若希望代码自解释，可在 `:154` 增加显式分支，但功能上 `Rejected(_)` 已覆盖。
- `managed.rs:389-394` 的终态 `Some(Err(_))` 仍记 `Failed`；`query/registry.rs:98-103` 只特殊处理 `CancelUnconfirmed`，其余 wildcard，不受新 Reason 影响。

**选 (b) 后**
- 若 `text.rs:14-45` 不处理新变体，它无法通过 exhaustive match；必须加 arm。若 arm 返回旧 `("INVALID_REQUEST","compile")`，独立查询对外不变；若返回 `compile.code.as_str()`/`compile.stage.as_str()`，则对外合同变化（通常应为新切片单独批准）。
- `query.rs:58-67` 的 wildcard 会把新变体当 502；必须把 `Error::Compile(_)` 加入 `:60` 的 422 分支，否则状态码回退。
- `managed.rs:152-160` 的 wildcard 会把新变体落 `_ => Error::Backend`（502）；必须为登记查询加 `Compile(_) => Error::Policy`（或专门的 policy 原因）。`managed.rs:407-410` 必须为 `sql` 加 `Compile(_) => Error::InvalidQuery`，否则 SQL 提交也变 502/其他。若要保持旧对外合同，以上映射应返回旧码；内部诊断只用于审计。
- 若把诊断继续带进 `metric_catalog::Error`，还要改 `catalog.rs:98-120` 的 exhaustive classification，并处理 `metric_catalog::Error` 的 Copy/Clone；否则诊断到 HTTP handler 前已丢失，审计仍拿不到 stage/path。

**选 (c) 后**
- 单独旁路本身不改变任何对外码串，但只有把旁路接到失败审计后才产生价值；基线审计 API 没有这个参数（见 A.4），因此实际不是“无侵入”。

### A.4 推荐改法与需同步位置

**按 item 54 的最小范围，推荐 (a)**：新增一个 `Reason` 语义（例如 `UnsupportedSyntax`），只在 `policy.rs:271/313` 分流 `ErrorCode::UnsupportedSyntax`，其他 compile 错误仍走 `InvalidRequest`。这是唯一能在不改变 `metric_doris::Error` 尺寸、不把 `String` 穿过 `Copy` 的 `metric_catalog::Error`、不新增跨任务审计上下文的前提下，让审计区分“不支持语法”与“请求无效”的方案。它**不保留 stage/path**，必须在验收文字里明确这一点。

**若题目中的“保留 code/stage/path”是硬验收，则推荐 (b-lite)，而不是 (a)**：定义 `CompileDiagnostic { code: ErrorCode, stage: Stage, path: String }`，让 `metric_doris::Error::Compile(Box<CompileDiagnostic>)` 携带它（不携带 `message`，避免把内部错误文本带入审计/日志）。需要同步：
1. `crates/metric-doris/src/lib.rs:47-64` 新增变体；`policy.rs:271/313` 构造诊断。
2. `crates/metric-doris/src/text.rs:14-45`（exhaustive）增加兼容 arm；若保持旧合同，返回 `("INVALID_REQUEST","compile")`。
3. `crates/metric-api/src/query.rs:58-67` 把 `Compile(_)` 加入 422 分支。
4. `crates/metric-api/src/catalog/managed.rs:152-160` 登记路径映射为 `Error::Policy`；`:407-410` 的 SQL 路径显式映射为 `Error::InvalidQuery`。
5. `managed.rs:389-394`、`query/registry.rs:98-103` 无需语义修改（wildcard/终止态）。
6. 审计出口：基线 `record_failure` 只接收 `action/code/duration_ms`（`crates/metric-catalog/src/store/managed/governance.rs:393-415`），`metric.events` 也没有 stage/path 列（`crates/metric-catalog/governance.sql:8-24`）。必须新增 `record_read/record_failure` 的审计上下文参数或受控列；若选择把诊断放进 `metric_catalog::Error`，要处理 `catalog.rs:442,459` 对 Copy 的依赖。不要把这些字段拼进未经约束的 `message`。

**不推荐 (c)**：基线 `record_failure` 只有三参数（`governance.rs:393-415`），`Managed::execute` 又通过 `spawn_blocking` 和 registry 完成（`managed.rs:383-410`）。旁路必须绑定请求/task，且要能穿过这些边界；全局或 thread-local 会在并发查询间串线，且不进入持久审计。把 payload 加到 `Error::InvalidRequest` 也会破坏 `metadata.rs:101`、`policy.rs:161,208,271,313` 及测试中的构造/模式匹配，实质就是 (b) 的更大版本。

### A.5 只做前两项变体、不动编译错误一路的缺口

- 若 item 54 只新增 `MultiSourceUnsupported`/`SourceMismatch`，`policy.rs:271/313` 仍把所有 `compile()` 错误变成 `Error::InvalidRequest`。因此所有编译失败在审计里仍是同一个 `invalid_request` 语义（item 54 若映射为 `PolicyInvalidRequest` 也仍是一个桶），无法区分 `UNSUPPORTED_SYNTAX` 与无效请求。
- 具体受影响场景：合法 AST 超出语义子集（例如消费查询 JOIN/子查询、非法聚合/函数形状）与 JSON/请求结构错误、未知关系/字段、类型错误、解析错误、资源限制等，最终都只留下同一个编译失败桶。`UnsupportedSyntax` 不会单独出现。
- 三条入口的后果不同但都不可区分：
  - 独立查询：都从 `text.rs:18` 得到 `INVALID_REQUEST/compile`（若没有新分支），审计无法还原编译器 code/stage/path。
  - 受管登记查询：都在 `managed.rs:154` 落为 `Error::Policy`，审计只看 `POLICY_BLOCKED`，无法知道是“不支持语法”还是普通策略/请求拒绝。
  - 受管 SQL：都在 `managed.rs:408` 落为 `Error::InvalidQuery`，审计只看 `INVALID_QUERY`；连 `UNSUPPORTED_SYNTAX` 与普通绑定错误都混在一起。
- 影响面：审计统计会把产品能力缺口（用户请求的合法语义超出后端支持）算成请求错误；无法据此定位“口径缺失/不可执行”的模型或查询族；也不能满足 item 54 想要的“不可执行 vs 无权限 vs 口径缺失”三分。新增 `MultiSourceUnsupported`/`SourceMismatch` 只覆盖读取器绑定来源不匹配/多来源，不覆盖编译器的 `UNSUPPORTED_SYNTAX`。stage/path 也会继续丢失，排障只能回到原始响应或重跑编译器。

### A.6 `tests.rs:400/735/740` 的来源核实

- `crates/metric-doris/src/tests.rs:393-401`：测试先把 catalog 表名改为 `sales_detail`（`:393`），再把定义中的 `items` 改为 `sales_detail`（`:394-397`），随后 `reader.execute(&input)`（`:399`）断言 `Err(Error::Rejected(Reason::ReadBlocked))`（`:400`）。这个路径在 `BoundReader::prepare_with` 的 `table.name != self.logical`（`policy.rs:307-309`）返回 `DENIED`；拆分 `SourceMismatch` 后这里应改成 `Err(Error::Rejected(Reason::SourceMismatch))`，并同步断言/相关测试。它不经过 `policy.rs:304-305` 的多表分支。
- `crates/metric-doris/src/tests.rs:732-740`：先撤销 `sales_detail` 的 SELECT（`:732`），执行后断言 `ReadBlocked`（`:733-736`）；再给 `items` 授予 SELECT（`:737`），仍执行同一绑定并断言 `ReadBlocked`（`:738-741`）。这两条失败来自 `policy.rs:338-379` 的 `verify`：`SHOW`/metadata/`DESC` 等 Doris 权限检查失败，`:360,372,378` 都映射 `DENIED`（`policy.rs:15`），不经过 `policy.rs:307-309` 的来源名检查，因此拆分 `SourceMismatch` 后**不受影响**，仍应断言 `ReadBlocked`。
- `tests.rs:387-391` 的 `plan.emit_doris_for_table(..., "other", ...)` 走编译器后端 `Reason::ReadBlocked`，也不属于 `SourceMismatch` 的来源分支；不要误改。

## B. 独立查询路径（`--enable-query`）审计代价

### B.1 现状逐条核实

- `crates/metric-api/src/query.rs` 全文没有审计写入、数据库写入或审计 sink 调用：`failure` 只构造 JSON（`:50-55`），`execution_error` 只选状态/分类（`:58-67`），`handle`/`submit`/`execute` 的失败都直接返回 response（`:78-234`）。没有 `record_*`/INSERT/metric.events 引用。
- `Service` 只有 `reader`、`token` 摘要、内存 `registry`（`crates/metric-api/src/query.rs:36-40`），没有 Principal、Session、workspace、catalog 或 PostgreSQL 连接。`query_routes` 只把共享 token 的 SHA-256 摘要存进 `Service`（`:25-29`）；请求身份也只是同一摘要（`:89-90`），用于 registry 的提交/取消归属（`:126-142`），不是持久主体。
- `metric-server` 的 `--enable-query` 与 `--enable-catalog` 互斥：`crates/metric-server/src/main.rs:27`（`conflicts_with = "enable_query"`）。`--enable-catalog` 分支才读取 `METRIC_CATALOG_CONFIG`/`METRIC_CATALOG_PASSWORD`（`:44-49`）；`--enable-query` 分支只读取 `METRIC_QUERY_TOKEN` 和 Doris reader（`:62-67`）。
- `binding::reader` 只读取 `METRIC_DORIS_CONFIG` 与 `METRIC_DORIS_PASSWORD`（`crates/metric-server/src/binding.rs:25-30`），不读取 PostgreSQL/catalog 凭据；查询路径没有 workspace/actor 概念。
- ADR-007 明确不解除 query/catalog 互斥（`docs/decisions/007-process-and-mode-boundaries.md:37-49`）：两模式来自不同授权假设；查询路由持共享 Bearer，目录路由持 PostgreSQL 凭据与受管工作区；平台不得把共享令牌当用户身份，逐用户审计属于身份透传切片（`:44-49`）。

### B.2 三种方案代价

**(a) 复用 `metric.events`（PostgreSQL）**
- 不可行于当前合同：需要给 query 模式新增 PostgreSQL 凭据、workspace、actor/Session 与 schema 约定，等于合并 query/catalog 两类凭据和故障域。`main.rs:27` 的互斥正是为了隔离这两类授权假设；ADR-007 决策 3（`:37-49`）明确不解除，需另立 ADR，不能作为 item 54 的小改动。
- 即使强行只连 PG 不暴露 catalog 路由，也会绕过现有 `Session`/workspace 授权模型，且 `Service` 没有可填的 workspace/actor（`query.rs:36-40`）；无法正确写 `metric.events` 的租户字段。

**(b) 新增轻量 sink（JSONL 到 stdout/文件）**
- 需要的组件：`QueryAuditEvent` 记录结构（至少 `timestamp/query_id/action/outcome/code/stage/reason/actor=共享令牌服务身份/duration_ms`，字段可空规则）；sink trait（record + 错误）；配置面（如 `METRIC_QUERY_AUDIT_FILE` 或明确的 stdout 模式，启动时校验）；失败策略；行格式/字段上限；并发写入串行化；轮转/磁盘限额/重开策略。日志不得写 SQL、definition 正文、响应体、Bearer、原始错误；`actor` 只能写“共享查询令牌”标签或非敏感稳定标识，不能伪造成用户。
- 必须覆盖所有拒绝路径：`query.rs` 的鉴权失败（`:91-96`）、路径/来源/UUID/媒体类型（`:97-117`）、提交/重复/忙碌/取消（`:128-199`）、编译与执行错误（`:220-234`）都要在返回前记录，否则“可还原拒答原因”不完整。当前这些路径分散且 `failure()` 直接返回 `Response`，需要集中化或 guard，工作量不小。
- “先落盘再返回”若作为硬要求：文件 sink 需 `append`+flush/fsync（或外部保证）；stdout 不能证明落盘，只能算可收集日志。同步写入会阻塞请求并受磁盘/管道背压影响；若失败则 fail-closed 返回 503，若 fail-open 则不满足审计可靠性。轮转需外部 logrotate 或进程内限额，进程内轮转还要处理并发和重开失败。
- 对合同的影响：`specs/030-doris-query-api/spec.md:7-13` **没有写“无审计”**；它写的是无持久任务/无多租户（`:13`），所以新增审计不是直接违反 030，但属于新的可观察副作用，必须在 030（或新切片）明确动作、字段、失败策略和保留期。`specs/044-server-client-split/spec.md:10` 规定 CLI 成功 JSON 写 stdout、错误 JSON 写 stderr；`crates/metric-cli/tests/query.rs:91-94` 断言失败 stdout 为空、stderr 可解析，`:220-227` 断言成功 stderr 为空、stdout 可解析。server 端 JSONL 若写 server stdout 不会改变 CLI 这两个流，但测试/部署必须防止 stdout 与协议输出混淆；若写 server stderr，`tests/support/mod.rs:63-75` 只读取第一行 `metric listening on` 后丢弃读取端，后续 JSONL 既不会被测试收集，也可能因管道关闭得到 EPIPE，因此不能把 stderr 当作可靠 sink。`specs/046-remote-api-tls/spec.md:9` 只保留现有 Bearer/权限，未固定输出流；H4604/H4606 的回归仍需覆盖。
- 测试面：sink 序列化/脱敏、所有失败分支、query_id 关联、取消/超时/编译失败、并发行完整性、写失败/磁盘满/轮转、重启恢复、CLI stdout/stderr 回归、TLS 远程查询回归；若要 fail-closed，还要测 sink 不可用时 503 且不返回结果。

**(c) 维持现状，只在报告单列**
- 成本最低，不改合同、不增加凭据/故障域；代价是 `--enable-query` 完全没有审计，不能按 query_id 还原拒答原因，也不能做合规追溯。作为 item 54 之外的已知缺口记录最诚实。

### B.3 过渡期价值判断

- 当前只有一个共享令牌身份：`query.rs:25-29` 只保存摘要，`:89-90` 的 digest 仅用于任务归属；即使加 sink，也只能记录“服务身份/共享令牌使用者”，不能还原自然人。ADR-007:46-49 已把逐用户审计列为身份透传前置条件。
- 因此 (b) 在过渡期仍有**运维价值**：可以还原 query_id、失败码、stage、reason、时间、耗时，定位是编译、权限、配额、超时还是后端故障；但**没有逐用户归责价值**，不能作为“谁查了什么”的合规审计，也不能满足平台接入后的用户授权目标。若做，字段必须标成 `service_account`/`shared_token`，并在合同里写明不可归因到自然人。

### B.4 建议与最小范围

- 建议**单列，不纳入 item 54**。item 54 的审计 taxonomy 应先在受管目录/固定发布路径收口；独立查询是互斥的遗留模式，当前没有 workspace/actor/PG，硬塞进 item 54 会把身份合同、凭据隔离和 sink 运维一起拖入。
- 若后续单独立项，最小可用范围是：仅覆盖 `--enable-query` 的已鉴权请求；记录结构化事件（无 SQL/正文/令牌）；文件 JSONL（明确轮转、限额、写失败策略），暂不做 metric.events；以 service-account audit 命名；待身份透传落地后再替换/补充为逐用户审计。不要先做 stdout 并把“可见”冒充“已落盘”。

## C. 事实 / 推断 / 未核实（含任务 C 前置）

### C.1 INV-11：隐藏 404 与真实 404 的可实现性

- 现状无法在 HTTP/审计层区分：`Principal::model` 对不在 `access.models` 的模型直接返回 `Error::NotFound`（`crates/metric-catalog/src/lib.rs:195-203`）；`Principal::definition` 先调用 `model`，再在 `access.read == false` 时返回 `Error::Forbidden`（`:206-212`）。`Session::show` 调用 `definition`（`crates/metric-catalog/src/store.rs:168-175`），真正查不到 revision 时在 `:193` 也返回 `Error::NotFound`。所以“模型不可见”和“模型/revision 不存在”共用同一个 `NotFound`。
- HTTP 映射同样合并：`crates/metric-api/src/catalog.rs:98-120` 中 `Error::NotFound => (404, "NOT_FOUND")`（`:107`），`Error::Forbidden => (403, "FORBIDDEN")`（`:106`）；`catalog_error` 对其它变体走 wildcard（`:122-143`）。失败审计入口只能看到 `Error::NotFound`，不能知道是否因授权隐藏。
- 最小改法：在 `metric_catalog::Error`（`crates/metric-catalog/src/lib.rs:37-62`）增加一个**unit 变体**（例如 `NotAuthorizedHidden`/`HiddenNotFound`），仍 `Copy`，不要加 payload；仅给新 definition 端点增加专用 helper，例如由 `Principal::model` 的 `Err(NotFound)` 转换为 `HiddenNotFound`，保留 `definition` 的 `Forbidden` 分支。不要全局改 `Principal::model`：现有多个路径依赖精确 `NotFound`（如 `store.rs:292-294`、`store/graph.rs:109-111`、`store/lifecycle.rs:85-87`、`store/managed/evolution.rs:322`），全局改会改变这些内部重映射。
- 需要同步的 match：`crates/metric-api/src/catalog.rs:98-120` 的 exhaustive classification 增加 `HiddenNotFound => (404, "NOT_FOUND")`（对外仍 404）；`:122-143` wildcard 无需改。新端点在新读方法/HTTP handler 中先匹配该变体，写审计 `outcome=denied, error_class=authz, reason=not_authorized`（item 54 的 `Reason::NotAuthorized` 可承载），再返回同一 404；真实 `NotFound` 不得写 `not_authorized`。`catalog.rs:441-458` 的通用失败审计只能看到最终错误，因此要么在映射前审计，要么让 handler 保留内部变体直到审计完成。
- 注意 `Principal::definition` 的 `Forbidden`（无 read 权限）是 403，不是隐藏 404；若新端点决定连 read 权限也隐藏，必须单独定义规则，不能误把现有 `Forbidden` 全改成 404。以上区分只针对 `Principal::model` 的隐藏 NotFound。

### C.2 H6305 黑名单、路径与 `object_refs`

- H6305 验收断言在 `crates/metric-cli/tests/catalog/acceptance/observability.rs:131-142`：把整个审计报告 `report.to_string()`（`:131`）转成文本后，逐项 `assert!(!text.contains(hidden), ...)`（`:142`）；黑名单含 `"definition"`（`:138`），还含 `"SELECT"`、`"stock_detail"`、token 等（`:132-140`）。spec `specs/063-catalog-acceptance/spec.md:48` 也要求审计/状态不含令牌、用户 SQL、对象全名。
- 因此若审计事件记录 `/v1/assets/published/{name}/definition`、URI 或含 `definition` 的端点名，H6305 的整报告子串匹配**必然失败**。但 H6305 只看审计输出，不看 HTTP 路由表；按 PM 定稿，端点路径保持 `/v1/assets/published/{name}/definition` 不变，审计事件**不记录路径、URI、端点名**即可满足，不需要改路由名。
- 现有审计写入点均没有 path/URI/endpoint 字段：
  - `metric.events` schema 只有 workspace/actor/action/outcome/duration_ms/name/revision/publication/source_id/source_version/binding_version/query_id/reason（`crates/metric-catalog/governance.sql:8-24`），没有路径列。
  - `Session::mark` 的 INSERT 字段在 `crates/metric-catalog/src/store/managed/governance.rs:217-221`；`revoke` 的 INSERT 在 `:321-325`；失败写入 `record_failure` 的 INSERT 在 `:403-404`；审计投影 `SELECT` 在 `:384-387`，都没有 path/URI/endpoint。
  - `crates/metric-api/src/catalog.rs:441-458` 只把 `action`/`code`/duration 交给 `record_failure`；`action` 的推导（`:251-267`）是有限动作名，不把原始路径写入。
- 基准 ref 中**不存在** `object_refs` 字段/常量（`git grep object_refs origin/main` 无结果）；因此目前没有现成 `object_refs` 形状会把路径带进来。若 item 54 新增它，应把它定义为受控稳定对象标识（如对象 ID/名称/发布号/revision/引用类别），并明确禁止路径、URI、端点名、definition 正文和 SQL；不能直接复用原始 HTTP 请求结构。资产名称 `name` 与 publication/revision 已有列可承载，`object_refs` 只应补充受控引用。

### C.3 fail-closed、延迟与降级开关

- 现状成功分支不写审计：`crates/metric-api/src/catalog.rs:436-440` 的 10 秒 `operation` 成功后在 `:440` 直接返回 `response`；只有错误分支 `:441-458` 才调用 `record_failure`。失败审计使用剩余预算 `10s - elapsed`（`:444-452`），超时/失败只累加 `audit_failures`（`:454-456`），然后仍在 `:459` 返回原始错误，**不阻断响应**。`record_failure` 本身每次 `connect().await?` 后执行单条 INSERT（`governance.rs:393-415`）；连接有 3 秒超时（`crates/metric-catalog/src/store.rs:43-53`），没有连接池。
- 新 definition 端点要求“成功先落盘再返回”：必须在 `Ok(response)` 返回前等待 `record_read` 成功；不能沿用 `:440` 直接返回。若 sink/DB 失败，返回 503，不能返回 200。既有失败审计 `catalog.rs:441-458`（以及 managed 终态失败审计 `crates/metric-api/src/catalog/managed.rs:395-401`）必须继续保持不阻断当前响应，不能把 PM 的 fail-closed 规则扩散到所有失败事件。
- 503 与 `specs/047a-sql-console/spec.md:41` 一致：该行允许 502/503/504 表示后端失败、服务不可用或超时。最小实现可复用现有 `Error::Unavailable` -> 503 `CATALOG_UNAVAILABLE`（`catalog.rs:118`）；若产品要求审计专用码，则新增 `AUDIT_UNAVAILABLE`，但需同时更新错误合同和测试。`CATALOG_UNAVAILABLE` 的好处是不扩大对外码集合；无论选哪个，状态码必须是 503 且不得先返回定义正文。
- 延迟评估：现有 managed 成功查询每次产生 3 条审计事件（生产证据 `docs/plans/2026-12-22-production-readiness/evidence.md:85-96`），端到端 p50 约 200–211ms、p95 约 239–278ms（同文件 `:47-53`），但这些数字包含 Doris 执行，**不是单条 metric.events INSERT 的独立基准**。纯读端点若新增一次独立 `connect` + INSERT，会有新连接（最长 3s）和写入/提交开销；现有发布读使用 `read_only(true)` 事务（`crates/metric-catalog/src/store/managed/discovery.rs:64-69`），不能直接在其中写审计。更小的实现是结束只读事务后复用同一 PostgreSQL 连接执行 INSERT，或让新 definition 读使用可写事务并在 commit 前写审计，再返回；无论哪种，都应纳入现有 10 秒总预算并实测。
- 当前 `catalog.rs:445-452` 的剩余预算逻辑**不适用于成功读路径**（成功在 `:440` 已返回）。若把成功审计塞进外层 `timeout(Duration::from_secs(10), operation)`，审计超时会被 `:438` 统一映射成 `Error::Timeout`（504），而不是 PM 要求的 sink 不可用 503；实现时要显式区分“读超时”和“审计失败/审计超时”，或在审计阶段映射为 503，同时保持总预算上限。
- 降级开关：**建议不设**。PM 已倾向 fail-closed；一个运行时“关闭审计”开关会把合规路径变成默认/紧急可绕过状态，且引入两套行为和测试矩阵。运维应急应通过停止/下线端点或恢复 PostgreSQL 处理，而不是让同一端点在无审计时继续返回正文。若担心可用性，只加不含正文的计数/告警和明确 503 指标，不加审计旁路。

### C.4 日志/tracing 与反断言

- 生产 server 没有 request/response body logging 或 tracing middleware：`crates/metric-server/src/main.rs:95,99` 仅 `eprintln!` 退出信号和监听地址；`crates/metric-api`/`metric-catalog` 未发现 `tracing` 依赖或 body 日志宏。`query.rs:50-55` 只构造 JSON 响应，不打印请求；`catalog.rs` 的 action 推导不输出路径/正文。
- 测试中的 `println!("sql=...")`/`println!("result=...")` 在 `crates/metric-doris/src/tests.rs:667-700`，属于被忽略的容器测试诊断，不是生产 server 日志；CLI 的 stdout/stderr 是用户协议输出（`specs/044-server-client-split/spec.md:10`），也不能当 server 应用日志。
- 实现任务书应写死反向断言：对新增 definition 端点，捕获 server stdout/stderr、应用日志和审计报告，断言不包含 response body、definition 原文、`SELECT`/SQL 文本、令牌、路径/URI/端点名（至少包含 H6305 的 `definition` 黑名单）；并验证审计字段只含资产标识、受控 object_refs、reason 等允许字段。

### C.5 事实 / 推断 / 未核实

**事实（基准 ref 已核实）**
- `CompileError` 已携带 `code/stage/path/message`（`metric-compiler/src/lib.rs:99-106`）；丢失发生在 `policy.rs:271/313`。
- 当前编译错误在独立查询、受管 SQL、受管登记查询三条路径分别落为 `INVALID_REQUEST`、`INVALID_QUERY`、`POLICY_BLOCKED`（`text.rs:18`、`managed.rs:154,407-410`）。
- 独立查询 `Service` 无 Principal/Session/workspace/PG（`query.rs:36-40`），`main.rs:27` 互斥，`binding.rs:25-30` 只读 Doris 配置。
- `metric.events` 现有 schema/写入/投影均无 path/URI/endpoint；基准无 `object_refs`（`governance.sql:8-24`、`governance.rs:217-221,321-325,384-387,393-415`）。
- H6305 对整个审计报告做 `contains("definition")` 断言（`observability.rs:131-142`）。
- 成功读目前不审计，失败审计 best-effort（`catalog.rs:440-459`）；`047a:41` 允许 503。

**推断（基于上述事实的工程判断）**
- 保留 stage/path 的 (b-lite) 若要把信息送达 HTTP 审计，不能只改 `metric_doris::Error`；必须在 managed/catalog 边界保留诊断，或让 managed 层先写审计，否则会被 `Error::Policy/InvalidQuery` 吞掉。
- 独立查询轻量 sink 的运维价值存在，但在共享令牌下不能称为逐用户审计；纳入 item 54 会扩大凭据、身份和 sink 运维边界。
- 复用读取连接/事务并在返回前 commit，通常比每次新建 PG 连接更适合纯读端点的延迟；但缺少单条 INSERT 的独立基准，不能给出未经测量的毫秒承诺。

**未核实/限制**
- 未运行测试、基准或数据库；所有性能数字来自仓库既有证据，不能替代本机对 definition 端点的实测。
- `object_refs` 在基准 ref 无实现，无法核实其未来形状；本报告只给出约束建议。
- `Principal::definition` 之外是否存在未来端点自定义的 404 隐藏策略未核实；本报告只按当前 `model`/`definition` 实现判断。
