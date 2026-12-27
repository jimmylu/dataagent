# 当前产品边界

更新于 2026-12-26。

## 产品边界

> 本节已由**产品负责人与数据架构师会签（2026-12-26）**；本节只写**目标态**。合并前的**现状**记录在下方「切片状态与验证记录」小节，不受本节影响。

仓库现在包含两层，各自独立构建、独立部署，目标态通过 HTTP 合同接入（**该合同尚未落地：平台层今天对后端零 HTTP 调用**，见 [ADR-008](decisions/008-action-ownership-and-registry.md) 与下文「目标边界」）；本节只写目标态：

| 层 | 位置 | 交付形态 | 规格体系 |
|---|---|---|---|
| 语义层后端（Metric View） | `crates/`、`specs/`、`scripts/`、`validation/`、`deploy/` | 只提供 HTTP API（`metric-server`）、命令行客户端 `metric` 与 Rust SDK | `specs/` 切片 |
| 平台与智能体层（Genie） | `src/genie/`、`tests/`、`agents/`、`config/`、`web/` | 平台服务 `genie serve`（FastAPI）与 Web 前端（`web/`，由 `genie serve` 托管） | `openspec/` |

**术语。** 本文「**后端**」指 Rust 语义层（`crates/`、`metric-server`、`metric` CLI）；「**平台层**」指 `genie serve` 与 `web/`。目标态下身份、授权、数据访问与后端侧审计都归后端；**产品写操作（动作）留在平台层**，动作的入参校验、产品级权限判定（谁能执行该动作、谁能进入该页面、谁能改哪个产品资源，不含数据权限）、审计、失败回滚与撤销由平台层动作注册表承担，数据授权（表、行过滤、列掩码）不在动作层判定（见 [ADR-008](decisions/008-action-ownership-and-registry.md)）。平台能力里的非流式平台 API 在目标态由平台模式或独立 gateway 承载（形态待 ADR-007 后续切片裁决）。承载形态不得使产品写操作在 Rust 侧出现第二套实现：凡属动作的写接口只能由平台层动作注册表提供，平台模式若采用只承载不含产品写操作的接口。治理页的数据策略（用户、组、行过滤、列掩码）目标态归后端，治理页经后端能力读写，平台侧只保留产品角色（谁能进哪个视图、页面）；数据策略迁后端前，平台侧策略写操作按过渡期冻结路径处理。智能体、Web 产品面与页面级助手仍由平台层进程承载（聊天代理始终是独立进程，Web 由 `genie serve` 托管），平台层不再持有数据后端与数据权限判定（见 [ADR-007](decisions/007-process-and-mode-boundaries.md) 决策 1、决策 2）。上表的两层是合并时的交付形态，不等于目标态的职责划分。

### 目标边界

- **Rust 后端只提供 API 与 CLI。** 后端不建设 Web 前端，也不提供页面级交互；它的交互面就是 HTTP API、`metric` 命令和 Rust SDK。
- **Web 前端属于 data_agent 产品层。** `web/` 的产品面与页面级助手 Genie Code 都归平台与智能体层，能力规格在 `openspec/specs/`（genie-chat、genie-code、sql-workspace、dashboards、data-catalog、agent-builder、governance、platform-api、web-shell、cli-session），门禁是 `pnpm lint`、`pnpm build`、`pnpm test`、`pnpm test:e2e`。
- **数据访问只在 Rust 侧收口；平台层不持有数据后端。** 只读执行面归后端：DuckDB 以内嵌、单进程、只读连接的方式运行在后端（新增 `metric-duckdb`，与 `metric-doris` 同构）。平台侧 `src/genie/backends/duckdb_backend.py` 降级为本地演示数据（`data/*.duckdb`，配置路径 `data/demo.duckdb`，`.gitignore` 忽略、文件不在仓库内，运行时由 `genie seed` 生成），不承载产品查询路径，并按 [ADR-007](decisions/007-process-and-mode-boundaries.md) 决策 4 的退役条件删除。过渡期 SQL 语义口径唯一归属后端 emitter，平台侧不自行实现指标语义；口径权威来源与合并规则见 ADR-007 决策 5。
- **最终用户身份透传到后端。** 平台不得持有查询共享令牌，不做数据权限判定；行级过滤、列掩码与后端侧审计都在后端按用户执行。详见 ADR-007 决策 3。（产品级权限判定——谁能执行某个动作、谁能进入某个页面、谁能改哪个产品资源——留在平台层动作注册表，见下一条与 ADR-008。）
- **动作在平台层只实现一次，Rust 只提供被动作调用的能力。** 产品写操作（产品资源的创建、修改、删除）由平台层动作注册表 `src/genie/actions/` 唯一实现，页面与智能体共用同一注册表；入参校验、产品级权限判定（谁能执行该动作、谁能进入该页面、谁能改哪个产品资源，不含数据权限）、审计、失败回滚与撤销都在平台层，**数据权限判定（表、行、列可见性）不在平台层**。后端不实现动作，只提供被动作调用的查询、目录与口径能力。**动作不得成为绕过授权的后门**：任何动作最终的数据访问都经后端合同并带最终用户身份，动作层不做数据权限判定、只转发最终用户身份。动作不得直连数据库、不得持有后端执行令牌，只能经后端 HTTP 合同调用；**该合同尚未存在**——平台层今天对后端零 HTTP 调用，动作的数据访问今天经平台侧 DuckDB（过渡期冻结路径，见 ADR-007 决策 4）。会话与回合运行状态、评测运行状态与种子数据不算动作；现有绕过注册表的写路径的归类与处置方向见 [ADR-008](decisions/008-action-ownership-and-registry.md)。
- 两层之间只通过 HTTP 合同接入，不互相链接代码。**这是目标态：合同尚未落地，现状平台层对后端零调用**，依赖该合同的排期（身份透传、`metric-duckdb`、目录读、动作改走后端）都还没有落点。
- `specs/` 的切片编号只属于后端，`openspec/changes/` 只属于平台层，两者互不复用；跨两层的改动在两边各留记录并互相引用。

### 过渡期约束

平台改为调用后端 emitter 之前（即身份透传与 `metric-duckdb` 两个切片落地前）：

- **问数结果只作演示**：不作为产品口径，**不计入 60 题评测与试点验收**。
- **试点门槛的评测**在 `metric-duckdb` 与身份透传两个切片落地后才开始。
- 平台现有 SQL 路径在此期间冻结为「不新增指标语义、不作为口径权威、仅服务本地演示」（与 ADR-007 决策 4 过渡期条款 (a) 一致）；切换到后端合同的前置是身份透传切片落地，未落地不得切换。
- **冻结范围按路径点名**（与 ADR-007 决策 4 过渡期条款 (a) 同口径，避免歧义）：`src/genie/api/queries.py` 的 `run_query`（SQL 工作区、仪表盘、目录样本）、`src/genie/tools/sql_tools.py` 的 `run_sql` / `run_trusted_asset`（智能体路径）、`src/genie/evals/runner.py`（评测，经 `build_guard` 过 guard）。三条入口今天都直连平台侧 DuckDB。
- **平台侧授权与平台侧 DuckDB 同批冻结。** `src/genie/policy/sql_guard.py`、`src/genie/policy/service.py` 与 `src/genie/backends/duckdb_backend.py` 在同一冻结批次内、冻结起点相同。平台侧 DuckDB 冻结为「不新增指标语义、不作为口径权威、仅服务本地演示」；平台侧数据授权在过渡期仍是唯一执行点，冻结为「只修 bug、不新增语义、不得放宽现有限制」，**不降级为演示**。平台侧 DuckDB 按 ADR-007 决策 4 的退役条件 0—3 退役。平台侧授权（`src/genie/policy/sql_guard.py`、`src/genie/policy/service.py` 与 `config/users.yaml` 策略编辑）另按 C0—C9 退役：C0、C1、C5、C6 与 ADR-007 决策 4 的退役条件 0—3 是同一组；C2（跨层合同）、C3（28 条越权用例负向测试）、C4（语义对照）、C7（审计统一）是授权路径另加的判据，C8（审计可靠性三分法）、C9（审计词表门禁）是 C7 的前置。C3、C4 在平台产品面切换到后端合同之前判定并归档；C8、C9 在 C7 之前判定；C0—C9 全部满足后才删除 `SqlGuard` 的生产调用点。60 题回归不是平台侧授权的退役判据（它衡量问数口径质量，与授权无因果关系），只作为双跑对照期的伴随检查：同一身份下两条路径的结果差异逐条记录并裁决，差异清单不空不得切换。判据与时点由安全与治理工程师定。（C0—C9 的完整定义在 `docs/agent/security/authz-freeze-retire-draft.md`；该文件合入 `main` 之前本处只写编号与一句话释义，合入后改为引用路径。）
- **口径双写冻结（平台侧口径定义冻结）。** `agents/*/agent.yaml` 的 `knowledge_store.sql_expressions`、`instructions` 里的口径规则，以及 `trusted_assets` 中决定数字怎么算的部分（度量、聚合、派生口径、时间口径）算指标语义；`trusted_assets` 的其余部分（纯参数化过滤、排序、行数限制）不属于指标语义，但与 `example_sql`、`benchmarks` 同批冻结，判据为示例与评测资产：过渡期冻结不新增，收敛为引用而非删除（`instructions` 过渡期整字段只读），`metric_view` 进目录后逐条迁为 metric view；评测不得以平台侧 `sql_expressions` 作为口径依据。**冻结字段清单以 [ADR-007](decisions/007-process-and-mode-boundaries.md) 决策 5『口径权威来源与合并规则』中『冻结按字段执行，口径归属按内容判定』一条为准。** **冻结须落到全部写入路径**：`agent.set_knowledge`、`agent.add_trusted_asset`、`agent.update_definition`、`agent.save` 与草稿路由（`PUT /api/v1/agent-definitions/{agent_id}/draft`），前端对应字段编辑一并禁用；新增能力走 P0 草案 `openspec/changes/catalog-metric-view-assets`（尚未合入 `main`）。
- 冻结期内动作层不得新增绕过注册表的产品写路径，也不得新增直连数据库的路径；SQL 草稿、Agent 草稿与仪表盘撤销纳入注册表之前（见 ADR-008 决策 2），这些操作仍不经注册表，Genie Code 不覆盖它们。

### 产品布局：两个视图

owner 已定的产品布局是**两个视图**。映射已由产品负责人确认（2026-12-26）：

| 视图 | 面向 | 产品面（现状路径） |
|---|---|---|
| **Genie One 视图** | 普通用户 | 问数（`/chat`） |
| **Analytics and AI 视图** | 分析与治理用户 | SQL 工作区（`/sql`）、仪表盘（`/dashboards`）、数据目录（`/catalog`）、Agent 构建器（`/agents`）、Genie Agent 会话、治理（`/governance`）、Genie Code、评测 |

- **Genie One 视图零 SQL**：答案是结论 + 口径说明（引用哪个 `metric_view` 的哪个版本）+ 可选图表，**不展示 SQL**；有权限的用户可跳到 **Analytics and AI 视图**查看 SQL 与口径详情。
- Genie Code 与 Genie Agent 会话**只在 Analytics and AI 视图**，显示后端生成的受管查询 SQL；两个视图的智能体路径**都只用受管查询工具**。
- 评测是 **Analytics and AI 视图的一级入口**（60 题评测集是团队级资产）；Agent 构建器内只保留该 Agent 的基准题。现状没有独立页面，待办。
- 口径覆盖不到的问题要**明确拒答**，并给出可用的 `metric_view` 列表或跳转 SQL 工作区，**不得用自由 SQL 兜底**。

> **双视图尚未落地**：现状是六个平铺页面（`web/src/app/routes.ts` 的 `productSurfaces`），`src/genie/one` 目前是路由智能体（`build_router`）而非视图。**Genie One 入口在 `metric_view` 资产进目录前不对试点用户开放。**

### 产品约束

- **数据目录只保留两类资产**：`tables` 与 `metric_view`。其他类型的资产不进数据目录。
- **已确认的语义差异必须在产品里可见**：DuckDB 与 Spark/Doris 的已确认语义差异必须以口径说明的形式在产品里可见，**不得静默降级**。
- **Genie One 视图零 SQL**：Genie One 视图不向用户暴露 SQL，口径来自受治理的 metric view。

## 切片状态与验证记录

> 本节记录的是**合并前的事实**，不随本次改写；上方“产品边界”写的是目标态。

### 合并现状（历史事实）

- 平台层当前的数据后端是 DuckDB 只读实现（`src/genie/backends/duckdb_backend.py`，配置路径 `data/demo.duckdb`，`.gitignore` 忽略、文件不在仓库内，运行时由 `genie seed` 生成），**尚未调用后端 API**；后端层的执行引擎仍是 Doris。
- 平台产品查询（SQL 工作区、仪表盘、目录样本）今天经 `src/genie/api/queries.py` 的 `run_query` 直连平台 DuckDB；经 `src/genie/tools/sql_tools.py` 的 `run_sql` 与 `run_trusted_asset` 的只有智能体路径，评测经 `src/genie/evals/runner.py`。
- 平台内部的聊天 SSE、Genie Code、旧 API 与静态前端今天在同一个 `create_app` 进程里（`src/genie/api/app.py` 约 118-126 挂路由、153-269 旧 API 与 SSE、271 挂前端）；「聊天代理独立进程」今天只对 `metric-server` 成立。
- 平台层当前在 Python 进程内自行生成并执行 SQL；后端 `metric-duckdb` 尚不存在。
- 后端查询路由当前只认单一共享 Bearer（`METRIC_QUERY_TOKEN`），目录路由持 PostgreSQL 凭据；尚不支持最终用户身份透传。
- 前端当前是六个平铺页面（`web/src/app/routes.ts`），`src/genie/one` 是路由智能体而非视图。
- 两层之间目标态只通过 HTTP 合同接入，不互相链接代码；合并时平台层尚未调用后端 API（见本节上文平台层数据后端一条）。

[001—005 复盘与后续迭代计划](plans/2026-12-13-semantic-compile-roadmap.md) 记录能力缺口、切片顺序和里程碑。

[M6 完成后的仓库架构复盘](plans/2026-12-15-m6-architecture-review/README.md) 记录进入 M7 前的架构风险、验收缺口和建议改进顺序。

[M9 统一元数据目录](plans/2026-12-16-m9-unified-catalog/README.md) 已实现 [052 目录领域模型](../specs/052-catalog-domain/spec.md)、[053 PostgreSQL 注册](../specs/053-catalog-registry/spec.md)、[054 Doris 元数据采集](../specs/054-doris-metadata-discovery/spec.md)、[055 统一发现](../specs/055-unified-discovery/spec.md) 和 [056 会话命名空间与限定名查询](../specs/056-catalog-name-resolution/spec.md)。受管库可[离线升级到格式 5](operations.md#可选升级到格式-5)，统一记录表和指标模型的身份、版本、字段及依赖。部署方[开启表注册](operations.md#可选开启-doris-表注册)后，维护者可通过 `metric catalog register` 采集清单中的表结构。[按对象授权](operations.md#配置统一目录发现)后使用 `SHOW OBJECTS` 和 `DESCRIBE` 查看元数据。[057 动态来源绑定](../specs/057-dynamic-source-binding/spec.md) 让已登记的表按[独立许可](operations.md#动态来源绑定057)参与受管执行。[058 表结构演化](../specs/058-schema-evolution/spec.md) 增加只读的 `metric catalog dependents`，对照两个表版本列出差异、固定旧版本的模型与发布及影响判定，规格中 E1—E6 已于 2026-12-22 按推荐批准。表变化后旧发布被拒绝，不会自动切换版本。[059 外部目录适配接口与同步引擎](../specs/059-catalog-provider/spec.md) 在目录层加入只读的 `CatalogProvider` 接口、同步引擎和[可选附加表](operations.md#可选安装外部目录同步表059)，用脚本化测试服务验证分页、部分失败、权限变化、断点恢复与原子切换；规格中 D1—D6 已于 2026-12-22 按推荐批准，E1—E24 已批准或代批。[060 Gravitino 只读接入](../specs/060-gravitino-integration/spec.md) 交付第一个真实适配器和入口：部署方[按配置登记 Gravitino 实例](operations.md#可选接入-gravitino060)后，操作者用 `metric catalog sync` 把 Metalake 中 `jdbc-doris` 目录的表描述只读同步到本地索引，有 `managed.external` 的身份用 `metric catalog external` [查看](integration.md#同步和查看外部目录)。已用 Gravitino 2.0.0 与 Doris 4.1.3 实测映射、授权变化与类型差异；外部描述不能被引用、发布或查询，规格中 G1—G11 已于 2026-12-22 按推荐批准。[061 Unity Catalog 只读接入](../specs/061-unity-catalog-integration/spec.md) 交付第二个适配器：[登记 Unity Catalog 实例](operations.md#可选接入-unity-catalog061)后，同样的入口可同步一个元存储中的表、视图与 Metric View 描述，按远端 `table_id` 识别对象。已用开源 Unity Catalog 0.8.0 实测表类型、分页、四类授权身份与删表重建；外部 Metric View 只保存定义原文，不进入本地模型，规格中 U1—U8 已于 2026-12-22 按推荐批准。[063 目录验收](../specs/063-catalog-acceptance/spec.md) 交付一套可重复运行的验收：服务包自带格式 5 升级工具并在备份副本上验证升级与恢复，1 万张表规模下的目录读取，外部目录中止、不可用与撤权，受管发布竞争、查询中撤销与旧绑定缺失，以及端到端正确性；实测记录见[证据](../specs/063-catalog-acceptance/evidence.md)，规格中 S1—S6 已于 2026-12-22 按推荐批准。

新版 CLI 和 v2 SQL 接口支持按[会话命名空间](integration.md#切换目录和-schema)查询已发布模型，v1 保留短名合同。管理员可在 `local.default` 外配置业务别名。模型作者可按授权引用表 UUID 和固定版本。注册、发现和引用都不授予执行权。外部目录目前有 Gravitino 和 [Unity Catalog](../specs/061-unity-catalog-integration/spec.md)（开源 0.8.0）的只读浏览，外部 Metric View 只保存定义原文；外部对象的关联与导入留给后续切片。[互操作评估](semantic-interop.md)（[062](../specs/062-semantic-interoperability/spec.md)）可以判断一份 Unity Catalog Metric View 或 Ossie 定义能否等价地搬进本地模型：只有与 Apache Spark 4.3.0 差分执行一致的写法才判为等价并给出草稿，其余列出差异并拒绝；它不导入也不发布；规格中 S1—S8 已于 2026-12-22 按推荐批准。

M4.5 Doris 端到端查询与 M6 高级分析指标已完成本机业务验收。[M7 指标资产管理与服务治理](plans/2026-12-15-m7-asset-governance-design/README.md) 的 038—042 已实施。[043 Doris 独立服务交付验收](../specs/043-doris-service-acceptance/evidence.md) 通过本机功能验证，尚未生产放行。[运维手册](operations.md) 和[开发集成手册](integration.md) 说明本机与受控网络的部署和接入边界。编译器保持零扫描。

- [M8 容器化交付](plans/2026-12-13-semantic-compile-roadmap.md#m8-容器化交付)从 [044 进程拆分](../specs/044-server-client-split/spec.md) 开始。`metric-cli` 提供 `metric`，供人和 Agent 维护、发布、发现和消费语义模型。所有业务操作在进程内调用 `metric-client` Rust SDK，经回环 HTTP 或双向认证的 HTTPS 访问独立的 `metric-server`。服务端负责零扫描编译、配置、身份权限和执行。
- [045 数据库网络连接](../specs/045-database-network/spec.md) 允许服务端显式启用隔离私网中的 PostgreSQL 和 Doris，密码可从挂载文件读取。数据库连接未加密。
- [046 远程 API](../specs/046-remote-api-tls/spec.md) 允许显式启用双向 TLS 1.3，在受控网络分开部署客户端和服务端。所有远程路由要求客户端证书，查询和目录继续检查 Bearer 身份和业务权限。默认明文 HTTP 仅限回环。
- [047 容器交付](../specs/047-oci-compose/spec.md) 提供 Linux amd64 非 root 受管服务镜像构建、单服务 Compose 和独立 CLI 包。外置数据库与密钥。本机隔离网络已验证[重建与运行时镜像回退](../specs/047-oci-compose/evidence.md)，多架构和生产规模验收仍在规划中。
- [047a 交互式 SQL 控制台](plans/2026-12-16-cli-interaction.md) 支持终端直接输入受管语义 SQL、发现发布、运行登记查询和脚本读取 JSON。临时 SQL 默认关闭，需要 `managed.execute` 和 `managed.sql`，仍受现有 Doris 计划许可限制。见[单机试查](cli-deployment.md#84-查库存)。048—051 暂停。
- [047b 动态执行许可](../specs/047b-dynamic-sql-policy/spec.md) 在受管临时 SQL 上增加可选的 `managed.dynamic_sql` 授权，允许在当前发布的单表模型中组合维度、度量、过滤、排序和行数限制。默认及登记查询仍使用固定计划。
- Rust纯后端，只提供API与CLI；后端层不建设Web前端（Web 前端属于 data_agent 产品层，见本页“产品边界”一节与 `openspec/specs/`）。
- [001首个语义编译切片](../specs/001-semantic-compile/spec.md)状态为`implemented`。H101—H111已通过[本地验收](../specs/001-semantic-compile/evidence.md)，含真实HTTP与CLI冒烟。[依赖审计](../specs/001-semantic-compile/dependencies.md)仍因3项传递依赖停维而未通过。
- [002 SQL 来源](../specs/002-sql-source/spec.md) 状态为 `implemented`。H201—H210 已通过[本地验收](../specs/002-sql-source/evidence.md)，覆盖内存执行、生产零扫描和真实 HTTP 与 CLI 对照。
- API 与 CLI 接收 Spark metric view 0.1 结构的 YAML 定义，物理表 schema 来自请求内 catalog。`source` 接受表名或受限 SELECT，支持显式列投影、别名、WHERE 和一次 INNER 或 LEFT 等值 JOIN。定义层只看来源输出列，消费查询只看公开维度和度量，仍不支持 JOIN。
- [003 计算维度](../specs/003-computed-dimensions/spec.md) 状态为 `implemented`。H301—H308 已通过[本地验收](../specs/003-computed-dimensions/evidence.md)。两类来源的 `dimensions[].expr` 支持搜索式 CASE。消费查询可按公开维度过滤、分组和排序。
- [004 标量函数维度](../specs/004-scalar-dimensions/spec.md) 状态为 `implemented`。H401—H407 已通过[本地验收](../specs/004-scalar-dimensions/evidence.md)。维度及 CASE 结果可组合 `UPPER`、`LOWER` 和 `COALESCE`。简单 CASE、嵌套 CASE 和其他标量函数延后。
- [005 整数算术维度](../specs/005-arithmetic-dimensions/spec.md) 状态为 `implemented`。H501—H507 已通过[本地验收](../specs/005-arithmetic-dimensions/evidence.md)。维度、CASE 结果和 COALESCE 参数支持 int64 加减乘除、取余和正负号。除法向零截断，执行时检查溢出和除零。浮点运算延后。
- [006 聚合参数表达式](../specs/006-measure-input-expressions/spec.md) 状态为 `implemented`。H601—H607 已通过[本地验收](../specs/006-measure-input-expressions/evidence.md)。SUM、COUNT 和精确 COUNT DISTINCT 可对行表达式聚合。
- [007 类型化聚合](../specs/007-typed-aggregates/spec.md) 状态为 `implemented`。H701—H707 已通过[本地验收](../specs/007-typed-aggregates/evidence.md)。MIN 和 MAX 接受 int64 和 Decimal 行表达式，忽略 NULL，全 NULL 或全局空集时返回 NULL。字符串极值延后。
- [008 纯维度查询](../specs/008-dimension-only-query/spec.md) 状态为 `implemented`。H801—H806 已通过[本地验收](../specs/008-dimension-only-query/evidence.md)。消费查询可显式按一个或多个公开维度分组并省略 MEASURE。定义仍须包含至少一个度量。明细查询、SELECT DISTINCT 和序号分组延后。
- [009 固定精度 Decimal](../specs/009-decimal-semantics/spec.md) 状态为 `implemented`。H901—H907 已通过[本地验收](../specs/009-decimal-semantics/evidence.md)。两类来源支持最高 38 位的 `decimal(p,s)`，可精确过滤、分组、排序、求和、取极值和计数。`ROUND` 在中点向远离零的方向舍入。过滤值必须能精确表示。`SUM` 扩展精度，执行时检查最终范围。
- [010 AVG 平均值](../specs/010-average-measures/spec.md) 状态为 `implemented`。H1001—H1007 已通过[本地验收](../specs/010-average-measures/evidence.md)。AVG 按非空行数求均值，合并分区后舍入。int64 返回 `decimal(23,4)`，Decimal 保留整数位并最多增加 4 位小数。全 NULL 或全局空集返回 NULL。
- [011 多聚合组合度量](../specs/011-composite-measures/spec.md) 状态为 `implemented`。H1101—H1107 已通过[本地验收](../specs/011-composite-measures/evidence.md)。度量按查询粒度聚合后计算利润、价差和加权单价，相同聚合只计算一次。支持 int64 加减乘和相同小数位的 Decimal 加减。组合除法以 int64 为分母时沿用 AVG 的定点精度规则，分母为零时返回 NULL。
- [012 后端能力判断](../specs/012-backend-capabilities/spec.md) 状态为 `implemented`。H1201—H1208 已通过[本地验收](../specs/012-backend-capabilities/evidence.md)。Rust 调用方可用 `CompiledQuery::assess_backend` 只读检查计划依赖、Doris 改写候选、证据缺口、策略限制和已知数据损失。历史探针只提供提示，实际执行须另经 028 许可。
- [013 生成 Doris SQL](../specs/013-doris-sql-emitter/spec.md) 提供 `CompiledQuery::emit_doris`，返回参数化 SELECT、类型化参数、预期 schema 与未提升证据等级的报告。仅供差分验证，见[验收记录](../specs/013-doris-sql-emitter/evidence.md)。
- [014 Doris 执行差分](../specs/014-doris-execution-parity/spec.md) 提供显式启用的本机单节点集成测试。[13 个用例](../specs/014-doris-execution-parity/evidence.md) 的适配后结果与错误均符合预期。Doris 协议缺少直接计数列非空标记，按绑定位置和实际值核验。保留 `Unverified`，未开放生产下推。
- [015 Decimal 行级加减乘](../specs/015-decimal-arithmetic/spec.md) 已通过[本地与 Doris 差分验收](../specs/015-decimal-arithmetic/evidence.md)。维度及聚合参数支持金额乘数量、折扣及成本扣减。每步保留小数位并检查范围。Decimal 行级除法和取余仍拒绝。
- [016 聚合后 Decimal 比例](../specs/016-decimal-ratios/spec.md) 支持毛利率等金额比例。Decimal 分母的商固定为可空 `decimal(38,6)`，中点远离零，分母为零返回 NULL，溢出报错。见[本地与 Doris 差分验收](../specs/016-decimal-ratios/evidence.md)。
- [017 聚合后常量与标量表达式](../specs/017-aggregate-scalar-expressions/spec.md) 支持单位换算、百分比、外层 ROUND、COALESCE 和搜索式 CASE。每个度量展开后至少包含一次聚合。见[本地与 Doris 差分验收](../specs/017-aggregate-scalar-expressions/evidence.md)。
- [018 同模型派生度量](../specs/018-derived-measures/spec.md) 支持聚合外 `MEASURE(name)` 和前向引用。收入、成本、利润与毛利率按查询粒度计算，共享相同聚合。编译器拒绝环和超预算展开。见[本地与 Doris 差分验收](../specs/018-derived-measures/evidence.md)。
- [019 HAVING 度量过滤](../specs/019-measure-filtering/spec.md) 支持消费查询在分组或全局聚合后按基础及派生度量过滤。可只输出维度，筛选度量无需出现在结果中。见[本地与 Doris 差分验收](../specs/019-measure-filtering/evidence.md)。
- [020 业务模型综合验收](../specs/020-business-metric-parity/spec.md) 用订单和广告的 17 个指标验证全局、单维、双维、空集和溢出。固定数据在 DataFusion 和 Doris 上通过[适配后对照](../specs/020-business-metric-parity/evidence.md)。生产编译仍只生成计划，后端结论保持 `Unverified`。
- [021 来源子查询](../specs/021-sql-source-derived-tables/spec.md) 允许 `FROM` 和 `JOIN` 引用带别名的 SELECT。各层只暴露投影列，最多嵌套 8 层，整条来源仍限一次 JOIN。见[本地与 Doris 差分验收](../specs/021-sql-source-derived-tables/evidence.md)。
- [022 来源 CTE](../specs/022-sql-source-cte/spec.md) 允许顶层非递归 `WITH` 按声明顺序引用和复用明细。最多 8 个定义，引用和子查询合计最多 8 层，展开后仍限一次 JOIN。见[本地与 Doris 差分验收](../specs/022-sql-source-cte/evidence.md)。
- [023 来源 UNION](../specs/023-sql-source-union/spec.md) 允许顶层合并两个 SELECT，每个分支展开后各限一次 JOIN。按位置对齐同类型列，ALL 保留重复行，UNION 和 UNION DISTINCT 按整行去重。见[本地与 Doris 差分验收](../specs/023-sql-source-union/evidence.md)。
- [024 时间类型与时区](../specs/024-temporal-types/spec.md) 支持 `date` 日历日期和 `timestamp` UTC 微秒时间点，可在维度及聚合参数中按 UTC 或指定地区取日期。见[跨日和夏令时差分验收](../specs/024-temporal-types/evidence.md)。
- [025 时间分桶](../specs/025-time-grain/spec.md) 允许 `DATE_TRUNC` 按日、周、月、自然季度和年取起点。每周从周一开始，保留日期或时间点类型。见[跨年、闰日和业务时区差分验收](../specs/025-time-grain/evidence.md)。
- [026 时间过滤](../specs/026-temporal-filter/spec.md) 支持日期、UTC 微秒与带偏移时间点的同类型比较。定义 filter 与行级 CASE 条件可按业务日期或日历分桶筛选，消费查询只用公开维度。见[区间端点与夏令时差分验收](../specs/026-temporal-filter/evidence.md)。
- [027 Doris 只读执行](../specs/027-doris-readonly-execution/spec.md) 已在本机独立测试库用只读身份完成整数与 Decimal 查询，覆盖参数绑定、完整结果校验、错误、超时与预算。见[执行证据](../specs/027-doris-readonly-execution/evidence.md)。生产判断仍为 `Unverified`。
- [028 Doris 数据源绑定与执行许可](../specs/028-doris-execution-policy/spec.md) 只在 `BoundReader` 开放本机 `items` 的三个已验证计划。执行前检查部署侧保真依据、单节点构建、会话、表模型及实际列合同。通用后端评估保持 `Unverified`，详见[验证记录](../specs/028-doris-execution-policy/evidence.md)。
- [029 Doris 查询 CLI](../specs/029-doris-query-cli/spec.md) 提供 `metric query --source local`，复用编译输入和 028 许可。返回查询标识、有序 schema、数字字符串和 JSON null。见[本机验收](../specs/029-doris-query-cli/evidence.md)。时间值只验证传输编码。
- [030 Doris 查询 API](../specs/030-doris-query-api/spec.md) 通过 `metric-server --enable-query` 显式启用独立查询。单一 Bearer 身份可提交和取消 `local` 查询，工作并发上限为二。CLI 与 HTTP 均拒绝可能截断结果的会话。见[执行控制验证](../specs/030-doris-query-api/evidence.md)。
- [031 Doris 业务验收](../specs/031-doris-business-e2e/spec.md) 通过部署配置 `model` 选择单表，默认沿用 `items`。另验证订单、广告及两张时间表的 23 个固定计划，覆盖 17 个指标、日期与 UTC 微秒参数、会话复用和故障恢复。见[双入口实测](../specs/031-doris-business-e2e/evidence.md)。
- [032 同比与环比](../specs/032-period-comparison/spec.md) 支持单表 Decimal SUM 按日或月查询上期值、去年同期值及增长率。`period_sales` 四个固定计划通过[本机 Doris 与双入口验收](../specs/032-period-comparison/evidence.md)。
- [033 月初至今与年初至今](../specs/033-period-to-date/spec.md) 支持单表按业务日累计 SUM 及重算派生比例，读取历史后只展示指定区间。`activity_events` 四个固定计划通过[本机 Doris 与双入口验收](../specs/033-period-to-date/evidence.md)。
- [034 滚动窗口](../specs/034-rolling-window/spec.md) 支持近 7 和 30 个业务日的销售额与精确去重人数。`rolling_events` 四个固定计划通过[本机 Doris 与双入口验收](../specs/034-rolling-window/evidence.md)。
- [035 排名与 Top N](../specs/035-ranking-top-n/spec.md) 支持按度量分区或全局排名，保留并列名次。`store_sales` 五个固定计划通过[本机 Doris 与双入口验收](../specs/035-ranking-top-n/evidence.md)。
- [035a 架构重构](../specs/035a-architecture-refactor/plan.md) 将查询模式绑定与逻辑规划分离，统一业务日范围和滚动偏移，按窗口位置校验排名列。见[回归记录](../specs/035a-architecture-refactor/evidence.md)。
- [036 固定粒度与占比](../specs/036-fixed-grain-share/spec.md) 从同一批过滤后的明细重算区域总额、加权单价和去重买家数。`store_lines` 四个固定计划通过[本机 Doris 与双入口验收](../specs/036-fixed-grain-share/evidence.md)。
- [037 半可加指标与重聚合](../specs/037-semi-additive/spec.md) 按实体取过滤范围内的最后快照日，再汇总当天库存与余额。`inventory_snapshots` 五个固定计划通过[本机 Doris 与双入口验收](../specs/037-semi-additive/evidence.md)。
- 037a—037f 对应 [M6 架构复盘](plans/2026-12-15-m6-architecture-review/README.md)。[分析回归](../specs/037a-analysis-regression/evidence.md) 覆盖日截断、跨区快照和固定粒度溢出。[独立模型校验](../specs/037b-model-validation/evidence.md) 可复用绑定结果。[执行许可](../specs/037c-explicit-permits/evidence.md) 保留 11 个模型、52 个计划。[规划与血缘](../specs/037d-planner-lineage/evidence.md)、[查询生命周期](../specs/037e-query-lifecycle/evidence.md) 和[编译基线](../specs/037f-compile-baseline/evidence.md) 支持后续回归验证。
- `metric-server --enable-catalog` 和 `metric model` 可创建、追加、列出与读取版本。[039 血缘与变更检查](../specs/039-lineage-check/spec.md) 支持查询直接依赖、声明固定上游合同和基于最新保存版本的只读检查。目录写入只离线编译，逻辑来源及表结构由部署侧配置。
- [040 受管模式](../specs/040-managed-publications/spec.md) 另加 `--enable-managed`，在单工作区、单逻辑来源上发布、回滚并按固定发布执行已获 Doris 许可的登记查询。[041 服务治理](../specs/041-service-governance/spec.md) 提供模型授权、配额、状态、取消、撤销、脱敏审计和人工核查。[042 生命周期](../specs/042-asset-lifecycle/spec.md) 将受管库升级到格式 4，支持受限目录 DDL、依赖保护与退役留档。外部数据目录同步、其他集合操作和更多 JOIN 形式延后。
- 查询及表达式采用PG风格；001已引入固定版本DataFusion/Arrow验证计算基座，不把parser覆盖等同PG语义一致。
- 当前执行引擎仅限 Doris。M5 搁置，Druid、PrestoDB、跨引擎差分与本地补偿均无排期。待实际用户提出具体需求再评估。
- Spark metric_view是能力参照，迁移不要求Spark原SQL逐字兼容；最终能力下限仍需对照证明。
- 两类来源均输出类型化逻辑计划的调试文本和稳定的结果 schema。表名来源的 `capability_set` 为 `semantic_compile_v1`，SQL 来源为 `semantic_compile_sql_source_v1`。编译路径不扫描数据。

旧设计中的DDL/UI优先级和Presto即刻验证要求以本页为准。[验证报告](plans/2026-12-11-semantic-layer-validation.md)保存历史结果。

---

**会签。** 本页“产品边界”一节已由产品负责人与数据架构师于 2026-12-26 会签通过（ADR-007 随 PR #7 合入 `main`；ADR-008 见 [ADR-008](decisions/008-action-ownership-and-registry.md)）。
