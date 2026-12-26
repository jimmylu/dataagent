# data_agent 应用架构 + 代码架构现状清单与架构图草案

> **入库说明（item 24，2026-12-26）。** 本文件是**现状调研产物**（只读调研，不修改代码），此前只存在于工作区副本 `/Users/jimmylu/orca/workspaces/data_agent/bobtail/docs/agent/architecture/architecture-draft.md`，本次入库到 `docs/agent/architecture/` 以免丢失。
> **调研基线**是合并前的 `origin/jimmylu/repo-merge-p2` @ `a81280f`；该分支已随 PR #7 合入 `main`（`5412fa8`），因此文中的行号、路径与「未合入 `main`」等描述对应的是调研当时的状态。
> **会签状态已过时**：文中「ADR-007 与 PROJECT.md 仍为草案、待会签」的表述不再成立——两份文档现已会签并随 PR #7 合入 `main`。本次只修正这两处过时的会签状态描述（正文会签状态行与 §4.1 差异图的 TARGET 子图标签）与调研基线说明，**正文不改写**；其中的判断、差异清单与「需谁裁决」条目仍是调研当时的记录，不代表最新结论（动作归属真空已由 [ADR-008](../../decisions/008-action-ownership-and-registry.md) 记录）。

> 用途：团队对齐模块职责与边界。**只读调研产物**，不改代码、不提交、不推送、不开 PR。
> 调研基线：`origin/jimmylu/repo-merge-p2` @ `a81280f`（PR https://github.com/jimmylu/dataagent/pull/7 ，调研时未合入 `main`，现已随 PR #7 合入）。
> 调研方式：`git fetch origin` 后，在只读副本 `/Users/jimmylu/orca/workspaces/data_agent/repo-merge-p2`（该分支的干净 worktree，HEAD 与 `origin/jimmylu/repo-merge-p2` 一致）上阅读；未向任何远端写入。
> 先读了 `docs/decisions/007-process-and-mode-boundaries.md`（ADR-007，调研时为草案）、`docs/PROJECT.md`（产品边界，调研时为草案）、`docs/agent/migration/README.md`，再看代码。**调研时 ADR-007 与 PROJECT.md 都仍是草案、待会签**（现已会签并随 PR #7 合入 `main`，见本文件开头的入库说明），下文凡称「目标态」均指这两份文档。

---

## 0. 结论速览

| 维度 | 现状 | 与既定边界是否一致 |
|---|---|---|
| 进程边界 | Rust `metric-server`（3 种模式，query/catalog 互斥）+ `metric` CLI；Python `genie serve`（API + 前端托管 + 聊天代理同进程）；Web 由 `genie serve` 托管 | ✅ 与 ADR-007 决策 1/2/3 一致（平台能力未并入后端路由；互斥未解除）。⚠️ 聊天代理**不是独立进程**，与决策 2 目标态不一致（现状是 `genie serve` 内的线程 + SSE） |
| 跨层调用 | **平台层与 Rust 后端之间零 HTTP 调用**（`src/`、`tests/` 中无 `METRIC_*`、无对后端的 httpx/requests 调用） | ❌ README/PROJECT.md 说「两层通过 HTTP 合同接入」，代码里该合同**尚不存在** |
| 数据访问 | Python 直连 `data/demo.duckdb`（只读）；Rust 直连 PostgreSQL（目录）与 Doris（执行） | ⚠️ 现状被 ADR-007 决策 4 过渡期条款 (a) 冻结为「仅本地演示」，目标态要求只在 Rust 收口（`metric-duckdb` 尚不存在） |
| 授权 | 行级过滤/列掩码**只在 Python**（`src/genie/policy/sql_guard.py`，SQL 文本重写）；Rust 侧无任何等价实现，查询路由只有单一共享 Bearer | ❌ 与「行级过滤与列掩码在逻辑计划层注入」「平台不做权限判定」的目标态冲突；ADR-007 决策 3 承认身份透传缺口，但**未把平台侧自建授权写入冻结/退役条款** |
| 动作 | 唯一实现在 Python `src/genie/actions/`（UI 与 Genie Code 共用） | ⚠️ 既定方向是「动作只实现一次（**在 Rust**）」，而 ADR-007/PROJECT.md **都没有写动作归属** → 真空 |
| 资产模型 | 数据目录只有 `tables`（来自 DuckDB 元数据）；平台无 `metric_view` 概念 | ❌ 与「数据目录只保留 tables 与 metric_view 两类资产」不一致（缺一类） |
| 产品形态 | 六个平铺页面；`src/genie/one` 是路由智能体；问数把 SQL 返回给用户 | ❌ 双视图未落地；与「Genie One 零 SQL」不一致 |
| 门禁 | Rust 九阶段门禁 + Python(ruff/pytest) + Web(biome/tsc/vitest/playwright) | ⚠️ **没有任何门禁检查跨层边界**（Python 不直连 DB、平台不链接 crate、Web 不直连 DB、平台不自建授权） |

最需要先纠正的三处见 §5.1。

---

## 1. 应用架构现状

### 1.1 进程 / 服务清单

| # | 进程 / 交付物 | 启动方式 | 职责 | 对外接口 | 数据访问 |
|---|---|---|---|---|---|
| P1 | `metric-server`（bin，`crates/metric-server/src/main.rs`）**默认模式** | `metric-server [--bind 127.0.0.1:8080] [--mtls] [--allow-private-databases]` | 零扫描语义编译、互操作评估、探活；启动前自检编译路径 | `GET /healthz`、`GET /readyz`、`POST /v1/compile`、`POST /v1/interop/assess`（**无业务认证**；未开 `--mtls` 时只允许回环监听） | 不连任何数据库 |
| P2 | `metric-server --enable-query` | + 环境变量 `METRIC_QUERY_TOKEN`、`METRIC_DORIS_CONFIG`、`METRIC_DORIS_PASSWORD[_FILE]` | Doris 只读执行（`BoundReader` 计划许可，028/047b） | `POST/DELETE /v1/query/{source}/{id}`，**单一共享 Bearer**（`crates/metric-api/src/query.rs`，令牌以 SHA-256 摘要存内存）；并发上限 2（`query/registry.rs` 的 `CAPACITY = 2`） | **直连 Doris**（mysql 协议，`crates/metric-doris`） |
| P3 | `metric-server --enable-catalog [--enable-managed]` | + `METRIC_CATALOG_CONFIG[_FILE]`、`METRIC_CATALOG_PASSWORD[_FILE]` | 模型目录/版本/血缘/发布/回滚/撤销/受管查询/审计；`--enable-managed` 才开放 `/v1/catalog/*`、发布与受管 SQL | `/v1/assets/models*`、`/v1/catalog/*`、`/v1/assets/{session,published,sql,ddl,queries,audit}`（`crates/metric-api/src/catalog.rs`）；**按身份 Bearer**（配置里的 `identities[].{workspace,actor,token,write,access,managed,sources}`，`crates/metric-catalog/src/lib.rs`） | **直连 PostgreSQL**（`tokio-postgres`，`NoTls`）；`--enable-managed` 时经 `metric-providers` 只读拉取 Gravitino / Unity Catalog |
| — | 互斥约束 | `conflicts_with = "enable_query"`；`--enable-managed` `requires = "enable_catalog"` | 需要查询+目录时必须起两个进程 | — | 与 ADR-007 决策 3 一致，**未解除** |
| P4 | `metric` CLI（bin，`crates/metric-cli`） | `metric`（控制台）/ `metric compile|assess|query|catalog…` | 人与 Agent 的维护/发布/发现/消费入口；`metric serve` 不存在（`check_split.py` 断言退出码 2） | 无监听；只做出站调用 | **不直连任何数据库**，全部经 `metric-client`（回环 HTTP 或双向 TLS）访问 P1–P3 |
| P5 | 平台服务 `genie serve`（`src/genie/cli.py` → `uvicorn create_app`） | `uv run genie serve [--host --port]`，默认 `127.0.0.1:8000` | **一个进程同时承担**：平台 HTTP API、Web 前端托管（`web/dist`）、聊天代理（模型循环 + SSE）、Genie Code、动作注册表、评测 | `/api/v1/{agents,one,agent-definitions,actions,audit,policy,catalog,dashboards,chat,code,queries}`；SSE：`/api/v1/chat/...`、`/api/v1/code/...`、`/api/v1/agents/{id}/agent-mode`；`GET /*` → SPA；身份 = `X-User-Id`（演示级） | **直连 DuckDB**（`data/demo.duckdb`，`read_only=True`）；读写 `workspace/` JSON、`agents/*/agent.yaml`、`config/users.yaml`、审计 JSONL |
| P6 | 平台 CLI 会话（`genie` / `genie one` / `genie agent` / `genie ask` / `genie evaluate` / `genie seed` / `genie agents`） | `uv run genie …` | 终端问数与开发命令；**不经 HTTP**，进程内直接装配 `Services` | 终端输出 | 同 P5（直连 DuckDB + 本地文件） |
| P7 | Web 前端（`web/`，Vite + React 19 + TanStack Router/Query） | 生产：由 P5 托管 `web/dist`；开发：`pnpm dev`（`/api` 代理到 `127.0.0.1:8000`） | 六个产品面 + Genie Code 面板 | 只调 `/api/v1/*`（`web/src/lib/api/client.ts`，带 `X-User-Id`）；SSE 走 `web/src/lib/sse/client.ts` | **不直连任何数据库** |
| P8 | E2E 后端（`tests/e2e/serve.py`） | `uv run python -m tests.e2e.serve`（Playwright `webServer`） | 规则式假模型 + 临时数据目录，验证前端 | 同 P5 | 临时 DuckDB + 临时 workspace |
| 外部 | 模型端点 | `MINIMAX_BASE_URL`（默认 `https://api.minimax.cn/v1`），`src/genie/config/models.py` | LLM 推理 | OpenAI 兼容 | — |
| 外部 | PostgreSQL / Doris / Gravitino / Unity Catalog | 部署侧提供 | 目录元数据 / 分析执行 / 外部目录 | — | 仅 Rust 侧访问 |

### 1.2 数据与存储清单（谁拥有数据）

| 存储 | 位置 / 载体 | 拥有者 | 读写方 | 备注 |
|---|---|---|---|---|
| 分析数据（演示） | `data/demo.duckdb`（`.gitignore` 忽略，`genie seed` 生成） | **平台层** | `src/genie/backends/duckdb_backend.py`（只读连接、语句级超时） | 目标态降级为本地演示并按 ADR-007 决策 4 退役条件删除 |
| 平台产品元数据 | `workspace/{dashboards,queries,chats,drafts,evaluations,code,history}/*.json` + `workspace/revisions/` + 审计 JSONL | **平台层** | `src/genie/workspace/{store,revisions,audit,seed}.py` | 单进程文件锁 + 原子写；与后端 PostgreSQL 目录**完全独立** |
| Agent 定义 | `agents/<id>/agent.yaml`（含 `knowledge_store`、`example_sql`、`trusted_assets`、`benchmarks`、`instructions`） | **平台层** | `src/genie/agents/{definition,store,registry}.py` | 目标态口径权威在后端 metric view YAML（ADR-007 决策 5） |
| 身份与数据策略 | `config/users.yaml`（用户 → 组 → 表/行过滤/列掩码） | **平台层** | `src/genie/policy/{store,service}.py`（治理页可写） | 演示级；目标态平台「只转发、不做权限判定」 |
| 目录元数据 | PostgreSQL（格式 2/4/5；`crates/metric-catalog/*.sql`） | **Rust 后端** | `crates/metric-catalog` | ADR-007 决策 5 保留 |
| 分析执行 | Doris | **Rust 后端** | `crates/metric-doris` | 硬依赖，feature 化另立切片（迁移记录遗留） |
| 外部目录 | Gravitino / Unity Catalog（只读 HTTP） | 外部系统 | `crates/metric-providers` | 只读同步，外部描述不可引用/发布/查询 |

### 1.3 请求链路（现状 vs 目标态）

**现状（全部落在平台进程内，Rust 后端不参与产品链路）：**

```
Web(六个页面) --HTTP /api/v1 + X-User-Id--> genie serve
  ├─ 路由 → ActionRegistry（唯一动作实现，审计 + 可撤销）
  │            └─ api/queries.run_query → policy/sql_guard（只读校验 + 表白名单 + 行过滤 + 列掩码 + 行数上限）
  │                                        └─ backends/duckdb_backend → data/demo.duckdb
  ├─ /chat（SSE）→ chat/service.TurnRunner → one/router 或 runtime/builder（deepagents）
  │            └─ tools/sql_tools（describe_table / run_sql / run_trusted_asset）→ 同一个 sql_guard → DuckDB
  ├─ /code（SSE）→ code/service + code/agent（把 ActionRegistry 动作转成工具）→ 动作 → 同上
  └─ /catalog、/dashboards、/queries、/policy、/audit → 动作 / run_query / workspace 文件
模型调用：chat / code / actions.llm → MiniMax OpenAI 兼容端点
Rust 后端（metric-server / metric CLI）：今天只被「人 / Agent 用 CLI」或「未来平台」使用，产品链路零调用
```

**目标态（ADR-007 + PROJECT.md）：**

```
Web → 平台进程（非流式平台 API；平台模式或独立 gateway）→ 聊天代理独立进程（流式/模型循环）
平台/聊天代理 --HTTP 合同 + 最终用户身份透传--> Rust 后端
  ├─ 查询：metric-server --enable-query → metric-duckdb（内嵌、单进程、只读）  [行级过滤/列掩码在逻辑计划层注入]
  ├─ 目录/治理：metric-server --enable-catalog [--enable-managed] → PostgreSQL
  └─ 口径：后端 metric view YAML + emitter 唯一权威；平台只补充说明性上下文
平台侧 DuckDB（data/demo.duckdb）仅本地演示 → 满足退役条件后删除
```

### 1.4 应用架构图（Mermaid）

```mermaid
flowchart TB
  subgraph WEB["web/ · React+Vite（生产由 genie serve 托管 web/dist）"]
    W1["web/src/pages/*<br/>web/src/app/routes.ts（六个平铺产品面）"]
    W2["web/src/lib/api/client.ts<br/>web/src/lib/sse/client.ts<br/>X-User-Id"]
    W1 --> W2
  end

  subgraph PLATFORM["平台进程 genie serve · src/genie/api/app.py（FastAPI）"]
    R["src/genie/api/routers/*<br/>/api/v1/*"]
    ACT["src/genie/actions/*<br/>ActionRegistry（唯一动作实现）"]
    CHAT["src/genie/chat/service.py<br/>src/genie/one/router.py<br/>src/genie/runtime/builder.py"]
    CODE["src/genie/code/*（Genie Code）"]
    TOOLS["src/genie/tools/sql_tools.py"]
    GUARD["src/genie/policy/sql_guard.py<br/>只读校验+行过滤+列掩码+行数上限"]
    BE["src/genie/backends/duckdb_backend.py<br/>只读连接+语句超时"]
    WS["src/genie/workspace/*<br/>workspace/ JSON + 审计 JSONL"]
    POL["src/genie/policy/store.py + service.py<br/>config/users.yaml"]
    AGT["src/genie/agents/*<br/>agents/*/agent.yaml"]
    R --> ACT
    R --> CHAT
    R --> CODE
    CODE --> ACT
    CHAT --> TOOLS --> GUARD
    ACT --> GUARD
    GUARD --> BE
    ACT --> WS
    ACT --> POL
    ACT --> AGT
  end

  DUCK[("data/demo.duckdb<br/>平台自有 · 只读")]
  LLM["MiniMax OpenAI 兼容端点<br/>src/genie/config/models.py"]

  subgraph BACKEND["Rust 后端 · crates/metric-server（三种模式，query ⊥ catalog）"]
    S0["默认：/healthz /readyz<br/>/v1/compile /v1/interop/assess"]
    S1["--enable-query<br/>/v1/query/{source}/{id}<br/>单一共享 Bearer"]
    S2["--enable-catalog [--enable-managed]<br/>/v1/assets/* /v1/catalog/*<br/>按身份 Bearer"]
  end
  CLI["metric CLI · crates/metric-cli<br/>经 metric-client（回环 HTTP / mTLS）"]
  PG[("PostgreSQL<br/>crates/metric-catalog")]
  DORIS[("Doris<br/>crates/metric-doris")]
  EXT["Gravitino / Unity Catalog<br/>crates/metric-providers（只读）"]

  W2 --> R
  BE --> DUCK
  CHAT --> LLM
  CODE --> LLM
  ACT --> LLM
  S2 --> PG
  S2 --> EXT
  S1 --> DORIS
  CLI --> S0
  CLI --> S1
  CLI --> S2

  R -. "目标态①：HTTP 合同 + 用户身份透传（今天不存在）" .-> S1
  R -. "目标态②：目录/治理读经后端合同（今天不存在）" .-> S2
  DUCK -. "目标态③：降级为本地演示，满足退役条件后删除" .-> RETIRE["退役：duckdb_backend.py + 平台侧 SQL 生成"]
  GUARD -. "目标态④：行级过滤/列掩码迁到 Rust 逻辑计划层" .-> S1
```

---

## 2. 代码架构现状

### 2.1 Rust crate 清单（`Cargo.toml` workspace，11 个成员 + `test-support`）

| crate | 职责 | 内部依赖（方向：依赖 →） | 外部关键依赖 | 被 `scripts/check_split.py` 约束？ |
|---|---|---|---|---|
| `metric-tls` | 双向 TLS 1.3 凭据 | — | rustls | 间接（`metric-client` 依赖树检查） |
| `metric-db-host` | 数据库主机解析与私网/回环策略（`Resolver`、`Host`、`Address`） | — | — | 间接（禁止进入 CLI/SDK 依赖树） |
| `metric-compiler` | **语义层核心**：metric view YAML + 消费 SQL → DataFusion 类型化逻辑计划；零扫描；`backend/emitter`、`backend/doris`（`emit_doris`）、`planner/*`（同比/环比/滚动/排名/半可加）、`lineage` | — | datafusion 55.2、yaml-rust2 | 间接（禁止进入 CLI/SDK 依赖树） |
| `metric-interop` | 外部语义文档（Unity Catalog Metric View / Ossie）能否等价导入的评估（`/v1/interop/assess`） | `metric-compiler` | datafusion | 间接 |
| `metric-doris` | Doris 只读执行：`BoundReader` 计划许可（`models/permits.rs` 固定计划 + `policy.rs` 动态许可）、`control.rs` 取消/超时、`metadata.rs`、`numeric.rs` | `metric-db-host`、`metric-compiler` | mysql 28、datafusion | 间接 |
| `metric-catalog` | 目录领域与存储：模型版本/发布/回滚/血缘/表注册/结构演化/外部目录同步；**PostgreSQL 唯一读写方**；`provider.rs` 定义 `CatalogProvider` | `metric-db-host`、`metric-compiler` | tokio-postgres、sha2、uuid | 间接 |
| `metric-providers` | 外部目录只读适配器（Gravitino、Unity Catalog），只实现 `CatalogProvider`，不写远端 | `metric-catalog`、`metric-db-host`、`metric-tls` | reqwest | 间接 |
| `metric-api` | HTTP 传输层（axum）：编译/探活/评估路由、查询路由、目录路由；并发信号量（编译 4、目录 slots 8 / controls 2 / status 2）；请求体上限 256 KiB | `metric-catalog`、`metric-compiler`、`metric-doris`、`metric-interop` | axum 0.8 | 间接（禁止进入 CLI/SDK 依赖树） |
| `metric-server` | **bin `metric-server`**：CLI 模式开关、DB 绑定（`binding.rs`）、密钥读取（`secret.rs`）、TLS（`tls.rs`）、外部目录注册（`providers.rs`） | `metric-api`、`metric-catalog`、`metric-db-host`、`metric-doris`、`metric-providers`、`metric-tls` | axum、clap、hyper、tokio-rustls | ✅ 直接：bin 集合必须恰为 `{metric, metric-server}`；黑盒验证模式互斥、DB 凭据与私网策略 |
| `metric-client` | Rust SDK：回环 HTTP / 双向 TLS 客户端，编译/评估/查询/目录请求模型 | `metric-tls` | reqwest | ✅ 直接：依赖树禁止出现 `metric-server/api/doris/catalog/compiler/db-host`、`mysql`、`postgres`、`tokio-postgres`、`datafusion`、`arrow`、`axum`，且不得依赖 `metric-cli`/`clap` |
| `metric-cli` | **bin `metric`**：控制台（`console/*`）、`compile`/`assess`/`query`/`catalog(model)` 子命令、输入装配（`input.rs`、`model.rs`） | `metric-client`（dev-deps 才有 `metric-compiler`/`metric-api`/`metric-providers`/datafusion/mysql/axum） | clap、rustyline | ✅ 直接：直接依赖必须含 `metric-client`，不得含 `reqwest`/`hyper`/`http`；依赖树同 `metric-client` 的禁止清单 |
| `crates/test-support` | **不是 workspace 成员**（无 `Cargo.toml`），由集成测试用 `#[path = "../../test-support/*.rs"]` 引入：Doris/Gravitino/Unity/HTTP 假服务与 `oracle/*` 语义对照 | — | — | 否 |

依赖方向（无环）：`metric-server → metric-api → {metric-catalog, metric-compiler, metric-doris, metric-interop}`；`metric-catalog → {metric-db-host, metric-compiler}`；`metric-doris → {metric-db-host, metric-compiler}`；`metric-providers → {metric-catalog, metric-db-host, metric-tls}`；`metric-cli → metric-client → metric-tls`。
**`metric-cli`/`metric-client` 与服务端 crate 之间被门禁强制隔离**（进程拆分门禁），因此后端不存在「CLI 直连数据库」的第二条路径。

### 2.2 Python 包结构（`src/genie/`，约 8.6k 行；`tests/` 约 9k 行）

| 包 | 职责 | 关键文件 |
|---|---|---|
| `api/` | 应用装配、统一错误体、`Platform` 容器、身份解析（`X-User-Id`）、查询执行入口、前端托管、9 个路由模块 | `app.py`、`common.py`、`queries.py`（`run_query`/`check_query`）、`errors.py`、`static.py`、`routers/{actions,agents,audit,catalog,chat,code,dashboards,policy,queries}.py` |
| `actions/` | **唯一动作实现**：`ActionRegistry`（参数校验、审计、失败回滚、撤销），页面动作与 Genie Code 共用 | `registry.py`、`sql.py`、`dashboards.py`、`agents.py`、`governance.py`、`catalog.py`、`chat.py`、`common.py`、`keep_result.py`、`llm.py` |
| `agents/` | Agent 定义模型与校验（含 SQL 只读/表白名单校验）、YAML 原子写、内存注册表、草稿 | `definition.py`（`AgentDefinition`/`KnowledgeStore`/`TrustedAsset`/`Benchmark`）、`store.py`、`registry.py`、`draft.py` |
| `backends/` | 数据后端协议与实现、演示数据生成 | `base.py`（`SqlBackend` 协议，注释要求只读）、`duckdb_backend.py`、`seed.py` |
| `policy/` | 身份、用户/组/权限、**SQL guard（授权执行点）**、治理页策略读写与效果预览 | `identity.py`、`store.py`、`sql_guard.py`、`service.py` |
| `tools/` | 每个 Genie Agent 的三个工具（`describe_table`/`run_sql`/`run_trusted_asset`），全部经 guard | `sql_tools.py` |
| `runtime/` | deepagents 装配（工具白名单 `RestrictTools`、工具/模型调用预算）、上下文、提示词、`Services` | `builder.py`、`context.py`、`prompts.py`、`query.py`（`guard_for`）、`services.py` |
| `semantic/` | 语义上下文挑选与拼装（表、业务词、指标定义、取值字典、示例 SQL、可信资产、业务规则） | `context.py` |
| `one/` | Genie One 路由智能体（只允许 `task` 工具，子 agent 按用户权限编译） | `router.py` |
| `chat/` | 聊天会话与回合：JSON 会话文档、工作线程 + asyncio 队列 + SSE、停止/收敛、历史 | `service.py` |
| `code/` | Genie Code：把动作转成工具、页面上下文、步骤可见、撤销、删除需确认 | `agent.py`、`service.py` |
| `dashboards/` | 仪表盘模型（过滤器注入）与并行取数 | `model.py`、`service.py` |
| `evals/` | 基准题运行与评测记录 | `runner.py`、`service.py` |
| `workspace/` | 平台元数据存储：JSON 资源、撤销栈、审计 JSONL、示例数据 | `store.py`、`revisions.py`、`audit.py`、`seed.py` |
| `session/` | 终端会话（CLI）：循环、渲染、事件、流、历史、启动检查 | `loop.py`、`render.py`、`events.py`、`stream.py`、`history.py`、`startup.py` |
| `config/`、`streaming.py`、`validation.py`、`cli.py` | 配置与模型工厂、SSE 基类、字段校验、Typer CLI | — |

### 2.3 Web 目录结构（`web/`，219 个 ts/tsx，约 30k 行）

| 目录 | 内容 |
|---|---|
| `web/src/app/` | `routes.ts`（**六个平铺产品面**：chat/sql/dashboards/catalog/agents/governance）、`router.tsx`、`providers.tsx`、`api.ts`、`sse.ts`、`queries.ts`、`identity-sync.tsx`、`shell/`、`state/` |
| `web/src/pages/` | `chat/sql/dashboards/catalog/agents/governance.tsx` + `surface-page.tsx` + `not-found.tsx` |
| `web/src/features/` | `agents/`（含 benchmarks/evaluations 面板）、`catalog/`、`chat/`、`code/`（Genie Code 面板）、`dashboards/`、`governance/`、`sql/` |
| `web/src/lib/` | `api/client.ts` + `api/endpoints/*`（9 个：agent-definitions、agents、audit、catalog、chat、code、dashboards、policy、queries）、`api/errors.ts`、`sse/client.ts`、`identity.ts`（**演示用户清单 alice/bob/carol/dave**）、`form-errors.ts`、`format.ts`、`hotkeys.ts` |
| `web/src/components/`、`styles/`、`test/` | 通用组件、样式、测试脚手架 |
| `web/e2e/` | 5 个 Playwright 用例（smoke、chat-to-dashboard、dashboard-persistence、code-dashboard-widget、code-agent-definition） |

### 2.4 规格与门禁组成

| 体系 | 范围 | 形态 | 机器门禁 |
|---|---|---|---|
| `specs/`（**仅后端**） | `crates/`、`scripts/`、`validation/`、`deploy/` | 69 个切片目录，每个含 `spec.toml`、`spec.md`、`plan.md`、`tasks.md`、`evidence.md` | `scripts/check_specs.py`：状态合法、验收 ID 与 `spec.md` 中 `H\d{3,}` 一一对应、`test_file` 存在且含 `test_name`、路径不得越出 ROOT |
| `openspec/`（**仅平台层**） | `src/genie/`、`tests/`、`web/`、`agents/`、`config/` | `openspec/specs/` 10 个能力（agent-builder、cli-session、dashboards、data-catalog、genie-chat、genie-code、governance、platform-api、sql-workspace、web-shell）；`openspec/changes/archive/` 4 个已归档变更 | **无机器门禁**（人工评审，见 `AGENTS.md`） |
| `scripts/check.py` | Rust 后端 | 九阶段：`test_harness.py` → `check_specs.py` → `cargo fmt --check` → `cargo clippy -D warnings` → `cargo test --workspace --all-features` → `cargo doc` → `check_split.py` → `check_tls.py` → `check_console.py`；日志写 `.artifacts/check.log` | ✅ |
| 其他后端脚本（不在 `check.py`） | 交付与验收 | `check_compose.py`、`check_database_network.py`、`package_service.py`、`managed_load.py`、`systemd_drill.py`、`benchmark_compile.py`、`scripts/acceptance/` | 手动/独立授权 |
| Python | `src/`、`tests/` | `uv sync --frozen`、`uv run ruff check .`（`extend-exclude = ["scripts","validation"]`）、`uv run pytest` | ✅ |
| Web | `web/` | `pnpm lint`（biome）、`pnpm build`（tsc + vite）、`pnpm test`（vitest）、`pnpm test:e2e`（playwright，后端 = `tests/e2e/serve.py`） | ✅ |
| CI | `.github/workflows/ci.yml` | `changes`（按路径过滤）→ `rust-gate`（crates/specs/scripts/validation/deploy/Cargo*/rust-toolchain/about）、`python`（src/tests/agents/config/pyproject/uv.lock）、`web`（web/）、`web-e2e`（needs python+web）；`security.yml` 每周 `cargo audit` | ✅ |

**门禁缺口（重要）**：`check_split.py` 只约束 **Rust 两个 bin 的依赖树**。没有任何门禁检查：① `src/`、`web/` 不得直连数据库；② 平台层不得链接 `metric-*`；③ 平台层不得自建授权执行点；④ Python 调后端只能走 HTTP 合同；⑤ `docs/`、`openspec/` 改动不触发任何 CI 作业（`changes` 过滤未覆盖）。

### 2.5 跨层调用越界检查（现状）

| 检查项 | 结论 | 证据 |
|---|---|---|
| Python 是否调用 Rust 后端 | **否，零调用** | `src/`、`tests/` 中无 `METRIC_*`、无对后端的 httpx/requests 调用（仅 `tests/test_api_chat.py` 用 httpx 调平台自身） |
| Python 是否直连数据库 | **是** | `src/genie/backends/duckdb_backend.py`、`seed.py` 直接 `import duckdb`；无 psycopg/sqlalchemy/sqlite3/pymysql |
| Web 是否直连数据库 | **否** | 只 `fetch` `/api/v1/*`（`web/src/lib/api/client.ts`、`sse/client.ts`） |
| 平台层是否保留自有数据后端 | **是** | `data/demo.duckdb` + `DuckDbBackend`；元数据来自 `backend.tables()`（DuckDB 系统表），不经后端目录 |
| 平台层是否保留自有元数据栈 | **是** | `workspace/` JSON、`agents/*/agent.yaml`、`config/users.yaml`、审计 JSONL，与后端 PostgreSQL 目录并行 |
| 平台层是否自建授权执行点 | **是** | `src/genie/policy/sql_guard.py`（行过滤/列掩码/表白名单/只读/行数上限，SQL 文本重写）；`policy/service.py` 治理页可写策略；身份为 `X-User-Id` 演示级 |
| 平台层是否实现指标语义 | **是** | `agents/sales/agent.yaml` 的 `knowledge_store.sql_expressions`（`semantic/context.py` 渲染为「## 指标定义」）、`instructions`（口径规则）、`example_sql`、`trusted_assets` |
| 后端是否有行级过滤/列掩码 | **否** | `crates/*/src` 无 row filter / column mask 实现（仅 `metric-catalog/src/sync.rs` 的「脱敏审计」措辞，指外部目录同步事件） |
| 后端是否支持按用户身份执行 | **部分** | 目录路由有 per-actor 身份（`workspace/actor/token/write/access/managed/sources`）；**查询路由只有单一共享 Bearer** |
| 后端是否接受任意只读 SQL | **否** | 查询路径只执行 `BoundReader` 计划许可（固定计划 + 047b 单表动态许可）；平台 DuckDB 路径接受任意只读 SELECT |
| 动作是否只实现一次 | **平台内是，跨层否** | 唯一实现在 `src/genie/actions/`（UI 与 Genie Code 共用）；但少量写操作绕过注册表：`chat/service.py`、`code/service.py`、`evals/service.py`、`api/routers/queries.py`（draft）、`api/routers/agents.py`（draft）、`dashboards/service.py`（restore）、`workspace/seed.py` |
| 平台内部是否有循环依赖 | **是** | `api/common.py` → `genie.actions` →（`actions/sql.py`、`actions/dashboards.py`）→ `genie.api.queries` → `genie.api.common`；动作层不是独立可复用模块 |

### 2.6 代码模块依赖图（Mermaid）

```mermaid
flowchart LR
  subgraph RUST["crates/ · Rust workspace（11 成员）"]
    TLS["metric-tls"]
    DBH["metric-db-host"]
    COMP["metric-compiler<br/>DataFusion 逻辑计划 + emitter"]
    IOP["metric-interop"]
    DORIS["metric-doris<br/>Doris 只读执行 + 计划许可"]
    CAT["metric-catalog<br/>PostgreSQL 目录"]
    PROV["metric-providers<br/>Gravitino / Unity 只读"]
    API["metric-api<br/>axum 路由"]
    SRV["metric-server<br/>bin · 模式开关"]
    CLIENT["metric-client<br/>Rust SDK"]
    CLI["metric-cli<br/>bin metric"]
    TS["crates/test-support<br/>非成员 · #[path] 引入"]
  end

  IOP --> COMP
  DORIS --> DBH
  DORIS --> COMP
  CAT --> DBH
  CAT --> COMP
  PROV --> CAT
  PROV --> DBH
  PROV --> TLS
  API --> CAT
  API --> COMP
  API --> DORIS
  API --> IOP
  SRV --> API
  SRV --> CAT
  SRV --> DBH
  SRV --> DORIS
  SRV --> PROV
  SRV --> TLS
  CLIENT --> TLS
  CLI --> CLIENT
  TS -.测试期.-> CLI
  TS -.测试期.-> PROV
  TS -.测试期.-> CAT

  GATE["scripts/check_split.py<br/>bin 集合恰为 metric + metric-server<br/>CLI/SDK 依赖树禁 server/api/doris/catalog/<br/>compiler/db-host/mysql/postgres/datafusion/axum"]
  GATE -.约束.-> CLI
  GATE -.约束.-> CLIENT
  GATE -.约束.-> SRV

  subgraph PY["src/genie/ · Python 平台与智能体层"]
    PYAPI["api/（app·common·queries·routers·static）"]
    PYACT["actions/（ActionRegistry 唯一实现）"]
    PYCHAT["chat/ · one/ · runtime/ · tools/ · semantic/"]
    PYCODE["code/（Genie Code）"]
    PYGUARD["policy/（sql_guard 授权执行点 · store · service）"]
    PYBE["backends/（duckdb_backend · seed）"]
    PYWS["workspace/（JSON · revisions · audit · seed）"]
    PYAGT["agents/（definition · store · registry）"]
    PYEVAL["evals/ · dashboards/ · session/ · config/ · cli.py"]
    PYAPI --> PYACT
    PYAPI --> PYCHAT
    PYAPI --> PYCODE
    PYAPI --> PYEVAL
    PYCODE --> PYACT
    PYCHAT --> PYGUARD
    PYACT --> PYGUARD
    PYACT --> PYWS
    PYACT --> PYAGT
    PYGUARD --> PYBE
    PYCHAT --> PYAGT
    PYACT -. "循环依赖" .-> PYAPI
  end

  subgraph WEB["web/src/"]
    WP["pages/ · app/routes.ts（六个产品面）"]
    WF["features/{chat,sql,dashboards,catalog,agents,governance,code}"]
    WL["lib/api（client + endpoints）· lib/sse · lib/identity.ts"]
    WP --> WF --> WL
  end

  subgraph SPEC["规格与门禁"]
    SP["specs/（69 切片）<br/>scripts/check_specs.py"]
    OS["openspec/specs（10 能力）<br/>无机器门禁"]
    SC["scripts/check.py（九阶段）"]
    SC --> SP
    SC --> GATE
  end

  WL -->|"HTTP /api/v1 + X-User-Id"| PYAPI
  PYBE -->|"直连（现状）"| DUCK[("data/demo.duckdb")]
  PYAPI -. "目标态：HTTP 合同 + 身份透传（今天不存在）" .-> SRV
  OS -.覆盖.-> PY
  OS -.覆盖.-> WEB
  SP -.覆盖.-> RUST
```

---

## 3. 模块职责与边界表

| 模块 | 职责 | 拥有的数据 | 对外契约 | 明确不做什么 | 现状与目标的差距 |
|---|---|---|---|---|---|
| `crates/metric-server`（bin） | 进程与模式开关、DB 绑定、密钥、TLS、外部目录注册 | 无（配置来自环境变量/挂载文件） | 三种模式的路由集合；`--enable-query` ⊥ `--enable-catalog` | 不承载平台能力、不承载流式与模型运行时（ADR-007 决策 1/2） | ✅ 一致。目标态可能新增「平台模式」（只承载非流式平台 API），形态未定 |
| `crates/metric-api` | HTTP 传输：编译/评估/查询/目录路由、并发与体积上限、错误分类 | 无 | `/v1/*` 路由与错误体 | 不做语义判定（交给 compiler/catalog） | 目标态需新增身份透传与逐用户授权；查询路由现为单一共享 Bearer |
| `crates/metric-compiler` | 语义编译（零扫描）、逻辑计划、emitter、血缘 | 无 | `CompileRequest/Response`、`CompiledQuery`、`emit_doris` | 不连数据库、不执行 | 目标态需新增 DuckDB emitter + 在逻辑计划层注入行级过滤/列掩码；**今天两者都不存在** |
| `crates/metric-catalog` | 目录领域、版本/发布/回滚/血缘/注册/演化/外部同步；PostgreSQL 唯一读写方 | PostgreSQL（格式 2/4/5） | 目录 HTTP 合同 + `CatalogProvider` trait | 不执行分析查询 | 已有 per-actor 身份，可作身份合同基础；无 metric view 资产在平台侧的呈现合同 |
| `crates/metric-doris` | Doris 只读执行、计划许可、取消/超时、类型与数值转换 | 无 | `BoundReader`、`QueryResult` | 不接受任意 SQL（只跑许可计划） | 目标态 `metric-duckdb` 与之同构；Doris 需 feature 化为可选后端（未做） |
| `crates/metric-providers` | 外部目录只读适配 | 无（不写远端） | `CatalogProvider` 实现 | 不导入、不发布、不查询外部对象 | ✅ 与既定方向一致 |
| `crates/metric-client` / `metric-cli` | SDK 与 CLI，全部经 HTTP 访问后端 | 无 | CLI 命令与退出码、JSON 输出 | **不直连数据库**（门禁强制） | ✅ 一致 |
| `crates/metric-interop` / `metric-db-host` / `metric-tls` / `test-support` | 互操作评估 / 数据库主机策略 / TLS / 测试支撑 | 无 | 各自内部 API | — | ✅ 一致 |
| `src/genie/api` | 平台 HTTP API、统一错误体、身份解析、前端托管 | 无 | `/api/v1/*`（新旧两套错误体） | 不做业务判定（薄封装，转 `actions`） | 与 `actions` 存在循环依赖；「平台模式 vs 独立 gateway」未定 |
| `src/genie/actions` | **唯一动作实现**（参数校验、审计、回滚、撤销） | 无（经 context 写 store） | `ActionRegistry.describe/invoke` | 不直接写 store（除少数绕过点） | 既定方向要求动作在 Rust 实现一次；归属**未在任何 ADR 写明**；存在绕过注册表的写路径 |
| `src/genie/policy` | 身份、用户/组/权限、**SQL guard 授权执行点**、治理页策略读写 | `config/users.yaml` | `Permissions`、`SqlGuard.rewrite`、`PolicyService` | 不做认证（演示级 `X-User-Id`） | 目标态平台「只转发、不做权限判定」；实现位置是 SQL 文本重写而非逻辑计划层；ADR 未把它列入冻结/退役条款 |
| `src/genie/backends` | 数据后端协议与 DuckDB 只读实现、演示数据 | `data/demo.duckdb` | `SqlBackend.execute/tables` | 不写业务数据（只读连接；`seed` 例外） | 目标态降级为本地演示并退役；`metric-duckdb` 尚不存在 |
| `src/genie/tools` + `runtime` + `semantic` | Agent 工具、deepagents 装配与预算、语义上下文 | 无 | 三个工具、编译后的 agent | 工具不得绕过 guard（代码注释与 `RestrictTools` 保证） | 语义上下文含「指标定义」，与「口径归后端」张力（见 §5.3） |
| `src/genie/one` | Genie One 路由（按权限编译子 agent） | 无 | `build_router` | 自身无 SQL 工具 | 目标态是「零 SQL 的视图」，现状是路由智能体且问数返回 SQL |
| `src/genie/chat` + `code` | 聊天会话/SSE、Genie Code 页面助手 | `workspace/chats`、`workspace/code` | `/api/v1/chat/*`、`/api/v1/code/*`（SSE） | 不做权限判定（转 policy） | **与平台 API 同进程**；ADR-007 决策 2 要求聊天代理独立进程 |
| `src/genie/workspace` + `agents` + `evals` + `dashboards` | 平台产品元数据、Agent 定义、评测、仪表盘 | `workspace/`、`agents/` | 各自服务 API | 不做语义与授权 | 目标态元数据边界未划定（哪些迁后端、哪些留平台） |
| `web/` | 六个产品面 + Genie Code 面板 | 浏览器本地状态 | 只调 `/api/v1/*` | 不直连数据库、不做权限判定 | 双视图未落地；数据目录只有 tables |
| `specs/` + `scripts/` | 后端规格与门禁 | 规格与证据 | `check.py` 九阶段 | 不覆盖平台层 | 跨层边界无门禁 |
| `openspec/` | 平台层能力规格与变更 | 规格 | 人工评审 | 不覆盖后端 | 无机器门禁；CI 路径过滤未覆盖 `openspec/`、`docs/` |

---

## 4. 现状 vs 目标

### 4.1 差异图（Mermaid）

```mermaid
flowchart LR
  subgraph NOW["现状（origin/jimmylu/repo-merge-p2 @ a81280f）"]
    N1["平台进程 genie serve<br/>API + 前端托管 + 聊天代理 + Genie Code<br/>（单进程）"]
    N2["授权执行点：src/genie/policy/sql_guard.py<br/>SQL 文本重写（sqlglot）"]
    N3["数据访问：src/genie/backends/duckdb_backend.py<br/>→ data/demo.duckdb（任意只读 SELECT）"]
    N4["口径：agents/*/agent.yaml<br/>knowledge_store.sql_expressions + instructions"]
    N5["元数据：workspace/ JSON + agents/ + config/users.yaml + 审计 JSONL"]
    N6["身份：X-User-Id（演示级）+ config/users.yaml"]
    N7["资产：数据目录只有 tables（来自 DuckDB 元数据）"]
    N8["产品面：六个平铺页面；问数返回 SQL"]
    N9["Rust 后端：compile/assess + query(共享 Bearer, 计划许可) + catalog(per-actor)；<br/>产品链路零调用"]
    N10["动作：src/genie/actions/（Python 唯一实现）"]
    N1 --> N2 --> N3
    N1 --> N4
    N1 --> N5
    N1 --> N6
    N1 --> N7
    N1 --> N8
    N1 --> N10
  end

  subgraph TARGET["目标态（ADR-007 + PROJECT.md；调研时为草案待会签，现已会签）"]
    T1["平台模式或独立 gateway（非流式平台 API）<br/>+ 聊天代理独立进程（流式/模型循环）"]
    T2["授权执行点：Rust 逻辑计划层<br/>行级过滤 + 列掩码 + 审计（按最终用户）"]
    T3["数据访问：metric-duckdb（内嵌·单进程·只读）<br/>平台不保留自有数据后端"]
    T4["口径：后端 metric view YAML + emitter 唯一权威<br/>平台只补充说明性上下文"]
    T5["元数据：PostgreSQL 目录（后端）<br/>平台经 HTTP 合同读取"]
    T6["身份：最终用户身份透传到后端；平台不持查询令牌、不做判定"]
    T7["资产：数据目录只有 tables + metric_view"]
    T8["产品面：Genie One 视图（零 SQL）+ Analytics and AI 视图"]
    T9["Rust 后端：API + CLI；query ⊥ catalog 不解除；Doris 可选"]
    T10["动作：只实现一次（在 Rust）"]
    T1 --> T2 --> T3
    T1 --> T4
    T1 --> T5
    T1 --> T6
    T1 --> T7
    T1 --> T8
    T1 --> T10
  end

  N1 -. "①进程拆分" .-> T1
  N2 -. "②授权迁移（最大缺口）" .-> T2
  N3 -. "③数据访问收口" .-> T3
  N4 -. "④口径归属" .-> T4
  N5 -. "⑤元数据边界（未裁定）" .-> T5
  N6 -. "⑥身份合同（未裁定）" .-> T6
  N7 -. "⑦资产模型" .-> T7
  N8 -. "⑧产品形态" .-> T8
  N9 -. "⑨后端能力补齐" .-> T9
  N10 -. "⑩动作归属（ADR 真空）" .-> T10
```

### 4.2 差异清单

| # | 项 | 现状 | 目标 | 差距性质 |
|---|---|---|---|---|
| ① | 聊天代理进程 | 与平台 API、Web 托管同进程（`genie serve`） | 独立进程 | 部署形态差距；ADR-007 决策 2 已写明，代码未动 |
| ② | 授权执行点 | Python `sql_guard.py`（SQL 文本重写）；治理页可写策略 | Rust 逻辑计划层按用户执行；平台只转发 | **最大缺口**；后端无任何等价实现；ADR 未把平台侧授权列入冻结/退役条款 |
| ③ | 数据访问 | 平台直连 `data/demo.duckdb`，接受任意只读 SELECT | `metric-duckdb` 内嵌只读执行，平台不保留数据后端 | 过渡期冻结（ADR-007 决策 4(a)）；`metric-duckdb` 不存在；后端只跑许可计划，不接受任意 SQL |
| ④ | 口径归属 | `agents/*/agent.yaml` 的 `sql_expressions`（渲染为「指标定义」）、`instructions`、`trusted_assets` | 后端 YAML + emitter 唯一权威；平台只补充说明性上下文 | ADR-007 决策 4 与决策 5 表述存在张力（见 §5.3） |
| ⑤ | 元数据边界 | 平台自持 `workspace/`、`agents/`、`config/users.yaml`、审计 JSONL | 平台不直读后端元数据库，经 HTTP 合同 | 「产品元数据 vs 语义元数据」未划线 |
| ⑥ | 身份 | `X-User-Id` 演示级 + 平台策略文件 | 最终用户身份透传；平台不持查询令牌 | ADR-007 决策 3 已承认缺口并设为切换前置条件 |
| ⑦ | 资产模型 | 只有 `tables` | `tables` + `metric_view` | 平台完全没有 metric view 概念 |
| ⑧ | 产品形态 | 六个平铺页面；问数返回 SQL；评测在 Agent 构建器内 | 两个视图；Genie One 零 SQL | PROJECT.md 已标注「双视图尚未落地」 |
| ⑨ | 后端能力 | 查询路由单一共享 Bearer、只跑许可计划；Doris 硬依赖 | 逐用户授权、`metric-duckdb`、Doris 可选 | 需两个独立切片（身份透传、metric-duckdb）+ feature 化 |
| ⑩ | 动作归属 | Python `src/genie/actions/` 唯一实现 | 「动作只实现一次（在 Rust）」 | ADR-007/PROJECT.md 都没写动作归属 → 真空 |
| ⑪ | 跨层合同 | 平台与后端零 HTTP 调用 | 两层只通过 HTTP 合同接入 | 文档已宣称「通过 HTTP 接入」，代码里合同不存在 |
| ⑫ | 门禁 | 无跨层边界门禁 | —（未定义） | 需新增（见 §5.9） |

---

## 5. 分歧与风险（逐条判断 + 需谁裁决）

### 5.1 最需要先纠正的三处（我的判断）

1. **授权执行点的归属与过渡口径（②）**——今天行级过滤/列掩码**只**存在于 Python 的 SQL 文本重写里，Rust 侧完全没有；ADR-007 决策 3 说「平台不得自行实现等价的权限判定」，但决策 4 的冻结/退役条款只覆盖 SQL 语义路径，**没有覆盖授权路径**。结果是：现状既被判定为「目标态违规」，又缺少明确的冻结与退役条件。**需产品负责人 + 数据架构师裁决**：是否把 `policy/sql_guard.py` + `policy/service.py` 明确写入冻结条款与退役条件（与 `duckdb_backend.py` 同批退役，还是先迁到后端再退役）。这是最容易在后续切片里被「顺手加固平台侧授权」从而加深返工的地方。
2. **平台与后端之间不存在 HTTP 合同（⑪）**——README 与 PROJECT.md 都说「两层通过 HTTP 合同接入」，代码里平台对后端零调用。任何依赖该合同的排期（身份透传、metric-duckdb、目录读）都还没有落点。**需数据架构师裁决**：先定合同草案（平台需要哪些后端接口、错误体、身份头、版本协商），再排切片；否则平台侧会继续在 Python 里补齐本该由后端提供的元数据与授权能力。
3. **动作归属未裁定（⑩）**——既定方向是「动作只实现一次（在 Rust）」，而唯一实现在 Python，且 `api/` ↔ `actions/` 存在循环依赖。若最终要在 Rust 侧实现动作，现在不拆 `api`/`actions` 的耦合会让迁移成本随页面数量线性上升。**需产品负责人裁决**：动作是留在平台层（把既定方向改写为「动作在平台层只实现一次」），还是迁到 Rust（则需先拆循环依赖并定义动作合同）。

### 5.2 平台侧授权与「逻辑计划层注入」的落差
- 判断：目标态要求行级过滤/列掩码在**逻辑计划层**注入，而后端 `metric-compiler` 已产出 DataFusion 逻辑计划（技术可行），但**没有任何实现**；平台侧实现是 SQL 文本重写，语义覆盖面（CTE、JOIN、子查询、谓词深度 `depth < 2` 限制）与后端编译器的语义模型不共享，两套实现无法互相验证。
- 需裁决：数据架构师——过滤/掩码的语义归属与注入点（后端逻辑计划），以及平台侧实现退役前是否允许继续演进（例如 `depth < 2` 这类限制是否算「新增语义」）。

### 5.3 指标语义双写（ADR-007 内部张力）
- 事实：`agents/sales/agent.yaml` 的 `knowledge_store.sql_expressions` 被 `src/genie/semantic/context.py` 渲染为「## 指标定义」（净销售额、订单数、客单价），`instructions` 写明「金额一律指净销售额」；ADR-007 决策 4 要求口径唯一归属后端 emitter，决策 5 又把 `sql_expressions` 列为允许的「示例写法」。
- 判断：这是**同一份 ADR 内的表述冲突**，不是单纯的代码违规。现状下平台事实上参与了口径定义。
- 需裁决：数据架构师 + 产品负责人——`sql_expressions`/`instructions` 是否算「指标语义」；若算，需给出迁移到后端 metric view 的路径与冻结口径；若不算，需在 ADR 中把「示例写法」的边界写死（不得被当作口径依据、不得进入评测）。

### 5.4 元数据边界真空
- 事实：平台自持 `workspace/`（仪表盘/查询/会话/草稿/评测/Genie Code/历史 + 撤销栈 + 审计）、`agents/`、`config/users.yaml`；后端自持 PostgreSQL 目录。ADR-007 只说「平台不直接读写后端元数据库」，没有说平台自有元数据将来是否迁后端。
- 判断：需要一条「产品元数据 vs 语义元数据」的划分线。审计尤其敏感：平台审计（JSONL）与后端审计（`/v1/assets/audit`）是两套，治理页只看得到前者。
- 需裁决：产品负责人（产品元数据归属）+ 数据架构师（审计与策略的唯一权威）。

### 5.5 身份合同缺口
- 事实：平台用 `X-User-Id`（演示级，`web/src/lib/identity.ts` 硬编码四个演示用户）；后端目录路由已有 per-actor 身份（`workspace/actor/token/write/access/managed/sources`），查询路由只有单一共享 Bearer。
- 判断：后端目录侧的 per-actor 模型是现成的身份合同基础，但「最终用户身份」与「目录 actor」不是同一概念（一个是登录用户，一个是工作区内的操作者），直接复用会混淆。
- 需裁决：数据架构师——透传字段、令牌签发方、用户与 actor 的映射、审计主体；产品负责人——真实认证（SSO）接入时机。

### 5.6 后端执行面能力与平台需求不匹配
- 事实：后端查询路径只执行 `BoundReader` 许可计划（固定计划 + 047b 单表动态许可）；平台 SQL 工作区/仪表盘/问数都需要**任意只读 SELECT**（跨表 JOIN、聚合、日期函数）。
- 判断：这是迁移到后端合同的**最大技术缺口**，比 `metric-duckdb` 本身更大。若不先决定「后端是否支持受管临时 SQL（多表）」，平台无法切换，退役条件 2/3 无法满足。
- 需裁决：数据架构师——`metric-duckdb` 的接口形态（编译 metric view 后的受管查询 vs 受管临时 SQL），以及与 047b 的关系。

### 5.7 DuckDB 语义差异口径（ADR-007 明确声明不含）
- 事实：PROJECT.md 要求「已确认的语义差异必须在产品里可见，不得静默降级」，而 ADR-007 范围声明把「DuckDB 语义规则集口径」排除在外。
- 判断：缺口是**已知且被有意留空**的，但它同时是退役条件的前置（否则切换后可能出现静默降级）。
- 需裁决：数据架构师——另立 ADR 的责任人与时间点。

### 5.8 平台内部耦合与绕过动作注册表
- 事实：`api/common.py` → `actions` → `api/queries.py` → `api/common.py` 循环依赖；`chat/service.py`、`code/service.py`、`evals/service.py`、`api/routers/{queries,agents}.py`（草稿）、`dashboards/service.py`（restore）、`workspace/seed.py` 直接写 store，绕过 `ActionRegistry`（因此绕过其审计/回滚/撤销）。
- 判断：会话/回合/评测属于「运行状态」可视为合理例外；草稿与仪表盘恢复属产品资源，绕过会让「动作只实现一次」在平台内部也不成立。
- 需裁决：平台层负责人（工程口径）——是否把草稿/恢复纳入注册表；无需产品裁决。

### 5.9 门禁缺口（跨层边界无机器约束）
- 事实：`check_split.py` 只管 Rust 两个 bin 的依赖树；无门禁检查 Python/Web 直连数据库、平台自建授权、平台链接 crate；CI 的 `changes` 过滤不含 `docs/`、`openspec/`。
- 判断：ADR-007 的边界目前**只靠人**。建议新增一个跨层门禁（例如 `scripts/check_layers.py`，纳入 `check.py` 与 CI）：禁止 `src/`、`web/` 出现 `duckdb`/`psycopg`/`sqlalchemy` 等直连库（按退役条件分阶段白名单）、禁止平台层 import 任何 `metric-*`、禁止在 `src/genie/policy` 之外出现授权注入逻辑。
- 需裁决：数据架构师 + 平台层负责人——门禁清单与引入时机（过早会阻塞过渡期，过晚边界会漂移）。

### 5.10 文档口径与代码不一致（低风险但会误导排期）
- 事实：根 `README.md` 写「两层各自独立构建、独立部署，通过 HTTP 接入」；`docs/agent/README.md` 与根 README 把平台 SQL guard 描述为「数据授权是独立的确定性层」，未标注为过渡态；`docs/PROJECT.md` 已正确标注「尚未调用后端 API」。
- 判断：会签时需同步修订 README/`docs/agent/README.md`，明确「平台侧授权与 DuckDB 属过渡期冻结路径」。
- 需裁决：文档负责人，随 ADR-007 会签一并处理。

### 5.11 Doris 硬依赖与 feature 化（迁移记录已列为遗留）
- 事实：`scripts/check.py` 使用 `--all-features`，无 feature 化；`Cargo.lock`/workspace 无 duckdb 依赖。
- 判断：不阻塞当前调研，但影响 `metric-duckdb` 落地后的门禁矩阵。
- 需裁决：数据架构师——feature 化切片与门禁矩阵调整的时机。

---

## 附：核对过的关键事实索引

- 模式互斥：`crates/metric-server/src/main.rs`（`conflicts_with = "enable_query"`、`requires = "enable_catalog"`）。
- 路由集合：`crates/metric-api/src/lib.rs`（编译/探活/评估）、`src/query.rs`（`/v1/query/{source}/{id}`，令牌以 SHA-256 摘要存内存）、`src/catalog.rs`（`/v1/assets/*`、`/v1/catalog/*`，`--enable-managed` 才开放目录/发布/受管 SQL）。
- 目录身份：`crates/metric-catalog/src/lib.rs`（`identities[].{workspace,actor,token,write,access,managed,sources}`、`authenticate`）。
- 进程拆分门禁：`scripts/check_split.py`（bin 集合、CLI/SDK 依赖树禁止清单、模式组合黑盒、DB 凭据与私网策略、CLI HTTP 合同）。
- 平台授权执行点：`src/genie/policy/sql_guard.py`（只读校验、表白名单、行过滤、列掩码、行数上限、`depth < 2` 限制）、`src/genie/policy/store.py`、`src/genie/policy/service.py`。
- 平台数据访问：`src/genie/backends/duckdb_backend.py`（`read_only=True`、线程 + `con.interrupt()` 超时）、`src/genie/backends/seed.py`、`src/genie/config/settings.py`（`db_path = root/data/demo.duckdb`，**不可通过环境变量配置**）。
- 平台零后端调用：`src/`、`tests/` 中无 `METRIC_*` 与对后端的 HTTP 调用。
- 动作唯一实现：`src/genie/actions/registry.py` + 6 个注册模块（sql/dashboards/agents/governance/catalog/chat/common）。
- 前端只调 API：`web/src/lib/api/client.ts`（`X-User-Id`）、`web/src/lib/identity.ts`（演示用户）、`web/vite.config.ts`（`/api` 代理）。
- 规格与门禁：`specs/`（69 切片，`scripts/check_specs.py`）、`openspec/specs/`（10 能力，无机器门禁）、`scripts/check.py`（九阶段）、`.github/workflows/ci.yml`（四作业 + 路径过滤）。
