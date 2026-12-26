# 059 外部目录适配接口与同步引擎：D1—D6

M10 决策评审包（[索引](README.md)）。059 状态为 `draft`，D1—D6"按推荐项实现、待 owner 确认"（`specs/059-catalog-provider/spec.md:53`）。字段含义见 [058 文件](058-schema-evolution.md)开头。

实现阶段的 E1—E24 由协调者按项目规范代批，不在本次评审包内；其中不建议代批的项见本文末尾的[附录](#附录e1e24-中不建议代批的项)。

## D1 交付边界

- **决策**：059 是否交付产品入口（HTTP、SDK、CLI、配置解析、外部对象读取）。
- **当前推荐**：只到目录层，启动返回作业，等待与取消分离（`specs/059-catalog-provider/spec.md:57`）。
- **影响**：规格的影响栏写"当前无产品入口。060/061 需异步调度并轮询"。这条已过时：060 G2 已交付 HTTP、SDK、CLI 入口（`specs/060-gravitino-integration/spec.md:50,178-207`）。按现状批准 D1 不需要回退任何代码。
- **反对意见**：
  - 若把 D1 重新理解为"外部同步不应有产品入口"，则要移除 060 的入口，与 G2 冲突。
  - "等待与取消分离"在 HTTP 层表现为 202 加轮询，调用方要自己轮询；M10 的导入流程要再写一遍轮询。
  - 备选：HTTP 长轮询或流式通知。当前没有这种机制，是否在路线图上未确认。
- **不改会怎样**：入口保持 060 的形态，六个路由与四个 CLI 子命令不变。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-catalog/src/sync.rs:308-365`、`crates/metric-api/src/catalog/external.rs`、`crates/metric-client/src/model.rs:80`、`crates/metric-cli/src/model.rs:41-56`、`crates/metric-server/src/providers.rs`；测试 `crates/metric-catalog/tests/provider_sync.rs`、`crates/metric-cli/tests/catalog/governance/external.rs`。
- **依据**：`specs/059-catalog-provider/spec.md:19,57`；`specs/060-gravitino-integration/spec.md:50`。

## D2 存储方式

- **决策**：同步数据放在格式 5 内的可选附加表，还是升到格式 6。
- **当前推荐**：格式 5 内的可选附加表，由 `crates/metric-catalog/external.sql` 幂等安装，独立版本标记（`specs/059-catalog-provider/spec.md:58,248`）。
- **影响**：`metric.format` 与 053 工具不变；旧程序可打开库；回退要删新配置字段。选格式 6 需离线升级并修订全仓格式校验，扩大 057 与 058 的回归面。
- **反对意见**：
  - 附加表与本地对象表不建外键（`specs/059-catalog-provider/spec.md:248`）。M10 导入要建立"外部引用↔本地对象"的映射，附加表方案下这个映射只能由应用层维护；格式 6 可以用外键与迁移工具统一管理。
  - 附加安装是 059 的新约定，运维要单独安装、单独授权（`docs/operations.md:241-260`）。
  - 063 已确认服务包不含这些可选 SQL（`specs/063-catalog-acceptance/spec.md:23`），独立部署要用外部目录仍需源码。
- **不改会怎样**：同步数据留在格式 5 的附加表里；M10 导入的映射存储要么继续放进附加表，要么另设位置。
- **影响 M10 导入范围**：是（间接：决定导入映射的存储基础与迁移方式，不改变导入覆盖的对象）。
- **难以回退**：是。格式一旦升到 6，旧程序拒绝打开，053 的升级工具与全仓格式校验都要改。
- **若改推荐会触及**：`crates/metric-catalog/external.sql`、`crates/metric-catalog/external-cleanup.sql`、`crates/metric-catalog/src/store/external.rs:410`、`crates/metric-catalog/src/store.rs:60`、`crates/metric-catalog/src/store/managed.rs:213,239`、`crates/metric-catalog/src/store/registry.rs`、`crates/metric-catalog/examples/catalog_upgrade.rs`；测试 `crates/metric-catalog/tests/provider_sync/commit.rs`、`crates/metric-cli/tests/catalog/acceptance/upgrade.rs`。
- **依据**：`specs/059-catalog-provider/spec.md:48,58,246-260`；`specs/059-catalog-provider/evidence.md:71-72`（安装检查）；`specs/063-catalog-acceptance/evidence.md:39-41`。

## D3 054 的 Doris 采集是否实现同一接口

- **决策**：054 的 Doris 元数据采集是否改为实现 `CatalogProvider`，与外部目录同步合成一套。
- **当前推荐**：否，保持两套（`specs/059-catalog-provider/spec.md:59,22`）。
- **影响**：058 的连接、路径、库表 ID、表模型、列合同与差异规则完全不动。
- **反对意见**：
  - M10 的链路是"外部目录同步→导入→绑定"。现在"表描述"有两个来源、两条路径：054 从 Doris 采集，身份含库表 ID、表模型与键；059 从外部目录同步，身份是远端 ID 或名称，没有表模型（`specs/059-catalog-provider/spec.md:160`）。
  - 导入要判断"外部表是否已登记为本地表"，必须跨两套身份比对；ADR-005 把这称为"不同来源的同名资产只有经过管理员明确映射才能关联"（`docs/decisions/005-catalog-providers.md:11`）。
  - 统一接口会让 058 的身份与差异规则重新评审。
- **不改会怎样**：两套并存；M10 导入要自己定义外部引用与 054 登记表的关系。
- **影响 M10 导入范围**：是（间接：决定导入是否要把两条采集路径并成一条）。
- **难以回退**：是。M10 一旦按两套身份建立映射，再统一要迁移映射并重审 058。
- **若改推荐会触及**：`crates/metric-catalog/src/store/registration.rs`、`crates/metric-catalog/src/store/managed/discovery.rs`、`crates/metric-doris/src/metadata.rs`、`crates/metric-catalog/src/provider.rs`、`crates/metric-catalog/src/sync/transition.rs`、`crates/metric-catalog/src/store/managed/evolution.rs`；测试 `crates/metric-cli/tests/catalog/governance/registration.rs`、`crates/metric-cli/tests/catalog/governance/evolution.rs`、`crates/metric-catalog/src/tests/evolution.rs`、`crates/metric-catalog/tests/provider_sync/` 下五个文件。
- **依据**：`specs/059-catalog-provider/spec.md:22,59,160`；`docs/decisions/005-catalog-providers.md:11`。

## D4 缺席对象的删除确认

- **决策**：外部对象在本地多久没出现才算删除。
- **当前推荐**：同一代次连续 2 次成功全量均在可列举的命名空间内探测确认 `not_found` 才记 `deleted`，此前为 `absent`（`specs/059-catalog-provider/spec.md:60,243`）。
- **影响**：降低误删风险，确认有延迟；一次即确认与 ADR-005 的分页限制相悖；增量删除只隔离。
- **反对意见**：
  - 059 不自行周期调度（`specs/059-catalog-provider/spec.md:189`），所以"确认延迟"实际是"下一次成功全量"，间隔由运维的同步频率决定，可能很长。
  - 对导入来说，`absent` 与 `deleted` 的区别是"还能不能导入"。这个区分由 M10 决定，不由 D4 决定。
  - 备选：一次确认即删除。ADR-005 第 3 条说"分页源不保证快照一致时，完成一轮也不证明删除"（`docs/decisions/005-catalog-providers.md:31`）。
- **不改会怎样**：外部对象删除后要两轮成功全量才在本地标为 `deleted`，期间状态为 `absent`。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-catalog/src/provider.rs:99,166`、`crates/metric-catalog/src/sync/transition.rs:160,298`、`crates/metric-catalog/src/sync/executor.rs`、`crates/metric-catalog/src/store/external.rs`；测试 `crates/metric-catalog/tests/provider_sync/permission.rs`、`crates/metric-catalog/src/tests/provider.rs:45,92`。
- **依据**：`specs/059-catalog-provider/spec.md:60,187,236-243`；`specs/059-catalog-provider/evidence.md:32,58`。

## D5 凭据失效或根范围被拒

- **决策**：凭据失效或授权根被拒时，是否继续展示上一次的外部描述。
- **当前推荐**：实例全部引用立即隔离，保留历史；直到成功全量重新验证才恢复（`specs/059-catalog-provider/spec.md:61`）。
- **影响**：本地模型、发布与执行不受影响。备选"沿用旧索引"与 ADR-005"不能证明权限有效时拒绝展示"相悖。
- **反对意见**：
  - 一次凭据过期就让全部外部描述不可见，运维体验差，要重新全量才恢复。
  - 060 G8 的凭据是静态的 `Authorization` 值，令牌到期靠运维轮换（`specs/060-gravitino-integration/spec.md:56`），到期是常态。
  - 对 M10 来说，已导入的本地对象不受影响，落点只在"还能不能继续导入"。
  - 备选：`auth` 失败时保留旧索引但标 `unverified`，与 ADR-005 的措辞冲突。
- **不改会怎样**：凭据失效后外部描述全部不可见，导入无法继续；已导入的本地模型照常查询。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-catalog/src/sync/executor.rs:335,440,626,708`、`crates/metric-catalog/src/provider.rs:650`、`crates/metric-catalog/src/store/external.rs`；测试 `crates/metric-catalog/tests/provider_sync/permission.rs`、`crates/metric-catalog/tests/provider_sync/failure.rs`、`crates/metric-cli/tests/catalog/governance/external.rs`、`crates/metric-cli/tests/catalog/governance/external/unity.rs`。
- **依据**：`specs/059-catalog-provider/spec.md:61,210,217`；`specs/059-catalog-provider/evidence.md:59`；`specs/060-gravitino-integration/evidence.md:153,163`。

## D6 测试服务形态

- **决策**：059 的验收用进程内脚本服务，还是回环 HTTP。
- **当前推荐**：进程内脚本化实现，不启动回环 HTTP（`specs/059-catalog-provider/spec.md:62`）。
- **影响**：分页、去重、失败、权限与恢复可确定性验证；HTTP、TLS、超时与凭据装载留给 060/061 用真实协议夹具验证。
- **反对意见**：
  - 进程内脚本服务与真实传输的差别在 060/061 暴露过：H6005 的第一次有效失败来自服务端尚未读取 `METRIC_PROVIDERS_CONFIG`（`specs/060-gravitino-integration/evidence.md:97`），这类装配问题进程内夹具看不到。
  - 备选：059 用回环 HTTP，060/061 复用现成的 `crates/test-support/http.rs`。
- **不改会怎样**：059 的验收保持进程内；060/061 用 `crates/test-support/http.rs`、`gravitino.rs`、`unity.rs` 做回环脚本服务。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/test-support/provider.rs`、`crates/metric-catalog/src/tests/provider.rs`、`crates/metric-catalog/tests/provider_sync.rs` 及 `crates/metric-catalog/tests/provider_sync/` 下五个文件；备选实现可参考 `crates/test-support/http.rs`。
- **依据**：`specs/059-catalog-provider/spec.md:62`；`specs/059-catalog-provider/plan.md:18`。

## 附录：E1—E24 中不建议代批的项

E1—E24 是实现阶段的选择，规格写明"与正文冲突处以本表为准"（`specs/059-catalog-provider/spec.md:66`）。以下三项与正文直接冲突或新增了公开读取面，建议由 owner 决定；其余 21 项可由协调者代批。

| 编号 | 选择 | 不建议代批的理由 |
|---|---|---|
| E1 | 列表省略详情时不先遮挡；取到详情或被明确拒绝后才判定收缩（`specs/059-catalog-provider/spec.md:70`） | 与正文"列表省略详情时先遮挡待查"（`specs/059-catalog-provider/spec.md:242`）直接冲突。差别在于：远端列表不再给出定义或依赖、而详情尚未读到（或作业在两步之间失败）时，旧描述是否继续可见。Gravitino 的列表项只有名称（`specs/060-gravitino-integration/spec.md:32`），每个对象都走这条路径。这是可见性语义，不是实现细节。 |
| E2 | 增加 `Directory::external_refs(workspace, instance, after, limit)`，服务端只读投影，不经 `Session`（`specs/059-catalog-provider/spec.md:71`） | 正文非目标写"不提供…外部对象的身份级读取入口"（`specs/059-catalog-provider/spec.md:19`）。实现是 crate 的公开 API（`crates/metric-catalog/src/lib.rs:262`），按工作区直接读取，调用方可以绕过 `Session` 的授权。060 的对象读取走 `Session::external_objects` 并检查 `managed.external`（`crates/metric-catalog/src/sync.rs:376`）。新增绕过 `Session` 的公开读取面应由 owner 决定。 |
| E8 | 页、详情、探测尝试按阶段汇总成一条审计事件，计数放在 `amount`（`specs/059-catalog-provider/spec.md:77`） | 正文写"每次尝试按操作记脱敏计数"、审计"记开始、接管、页/详情/探测尝试、重试…"（`specs/059-catalog-provider/spec.md:266`）。汇总后无法从审计回答"第几页第几次尝试失败"。理由是 50000 个对象的作业会产生同量级事件。063 H6305 核对过审计不含敏感内容，没有核对粒度（`specs/063-catalog-acceptance/evidence.md:81-86`）。审计粒度属于合规问题。 |

以下几项可代批，但建议在代批记录里注明：

- **E3**：生产代码里的 `#[doc(hidden)] SyncHook`（`crates/metric-catalog/src/lib.rs:283`），只为测试暂停执行者。
- **E11**：同键重放遇到活租约返回 `Conflict`（`specs/059-catalog-provider/spec.md:80`）。已随 060 的 HTTP 409 上线（`specs/060-gravitino-integration/spec.md:191`），代批即追认一个已发布的 API 行为。
- **E15、E16、E21**：增量路径的三项。060 与 061 都没有增量接口（`specs/060-gravitino-integration/spec.md:22`、`specs/061-unity-catalog-integration/spec.md:22`），这三项目前不会被真实适配器触发。
- **E17**：重试等待是真实的 1、2、4、8、16 秒，没有可注入的时钟（`specs/059-catalog-provider/spec.md:86`）。它决定 M10 导入相关测试的耗时。
