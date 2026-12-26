# 060 Gravitino 只读接入：G1—G11

M10 决策评审包（[索引](README.md)）。060 状态为 `draft`，G1—G11"按推荐项实现、待 owner 确认"（`specs/060-gravitino-integration/spec.md:45`）。字段含义见 [058 文件](058-schema-evolution.md)开头。

## G1 适配器放在哪里

- **决策**：Gravitino 适配器与 HTTP 传输层放在新 crate，还是放进 `metric-catalog`。
- **当前推荐**：新 crate `metric-providers`，依赖 `metric-catalog` 的接口与 `reqwest`（`specs/060-gravitino-integration/spec.md:49`）。
- **影响**：`metric-catalog` 不引入 HTTP；061 在同一 crate 加模块，共用传输规则。
- **反对意见**：
  - 新 crate 多一个依赖层与构建单元。
  - M10 的导入逻辑要决定放在哪：评估在 `metric-interop`，适配在 `metric-providers`，目录在 `metric-catalog`。把导入放进 `metric-providers` 会让它依赖 `metric-compiler`；放进 `metric-catalog` 则要依赖 `metric-interop` 或复制规则。
  - 备选：把适配器放进 `metric-catalog` 并引入 `reqwest`。
- **不改会怎样**：现有 crate 边界不变；M10 的导入要自己选位置。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/`（`Cargo.toml`、`src/lib.rs`、`src/transport.rs`、`src/config.rs`、`src/gravitino.rs`、`src/unity.rs`）、`crates/metric-server/src/providers.rs`、`Cargo.toml`、`Cargo.lock`；测试 `crates/metric-providers/tests/` 下三个文件、`crates/metric-providers/src/config.rs`、`crates/metric-providers/src/gravitino/types.rs`、`crates/metric-providers/src/unity/record.rs`。
- **依据**：`specs/060-gravitino-integration/spec.md:9,49`；`specs/060-gravitino-integration/plan.md:7-18`。

## G2 入口是否随 060 交付

- **决策**：同步控制与外部描述读取的 HTTP、SDK、CLI 入口是否随 060 交付。
- **当前推荐**：是（`specs/060-gravitino-integration/spec.md:50`）。
- **影响**：没有入口就无法在部署中使用，也无法做 063 的端到端验收。059 D1 把入口留给 060/061。
- **反对意见**：
  - 入口一旦发布就是 API 合同（路由、授权、错误码、CLI 语法）。M10 的导入入口要在这个基础上加，060 的 `external` 只读入口在导入落地后会被"导入后的本地对象"取代一部分用途。
  - 备选：入口留到 M10 与导入一起设计，导入后统一用 `metric catalog list` 浏览。
- **不改会怎样**：六个路由与四个 CLI 子命令保持现状；M10 在其上新增导入入口。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-api/src/catalog/external.rs`、`crates/metric-client/src/model.rs:80`、`crates/metric-cli/src/model.rs:41-56`、`crates/metric-catalog/src/sync.rs:366,376`；测试 `crates/metric-cli/tests/catalog/governance/external.rs`、`crates/metric-cli/tests/catalog/governance/external/unity.rs`。
- **依据**：`specs/060-gravitino-integration/spec.md:50,174-207`。

## G3 外部描述的读取授权

- **决策**：读取外部描述用什么授权。
- **当前推荐**：新增 `managed.external`，默认关，与同步、审计分开（`specs/060-gravitino-integration/spec.md:51`）。
- **影响**：未授权身份看不到任何外部名称；旧版本拒绝未知字段，回退要删该字段。
- **反对意见**：
  - 三个新授权（`sync`、`audit`、`external`）各自默认关，部署要配三项。
  - M10 导入要读外部描述。导入权限与浏览权限是否分开没有定；沿用 `managed.external` 意味着"能浏览外部描述"就能"导入"。
  - 备选：导入用独立授权（如 `managed.import`），`external` 保持只读浏览。
- **不改会怎样**：读外部描述要 `managed.external`；M10 导入要么复用它，要么新增授权。
- **影响 M10 导入范围**：是（间接：决定导入的授权边界，不改变导入覆盖的对象）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-catalog/src/lib.rs:167-182`、`crates/metric-catalog/src/sync.rs:376`、`crates/metric-api/src/catalog/external.rs:135`；测试 `crates/metric-cli/tests/catalog/governance/external.rs`、`crates/metric-cli/tests/catalog/governance/external/unity.rs`；文档 `docs/operations.md:300`。
- **依据**：`specs/060-gravitino-integration/spec.md:51,175,189`；`specs/060-gravitino-integration/evidence.md:115`。

## G4 接受的 Gravitino 版本

- **决策**：同步时接受哪些 Gravitino 版本。
- **当前推荐**：只接受 `2.0.x`，其余 `unsupported` 并阻断实例（`specs/060-gravitino-integration/spec.md:52`）。
- **影响**：未实测的版本不猜测兼容；升级 Gravitino 小版本需先补实测并放开。
- **反对意见**：
  - 版本号不是兼容性的可靠指标。`2.0.x` 的补丁版本按规格放行但未实测（`specs/060-gravitino-integration/evidence.md:185`），而 2.1 可能完全兼容却被拒。
  - 真正决定兼容的是接口形状：列表无分页、表无稳定 ID、详情 501（`specs/060-gravitino-integration/spec.md:31-37`）。版本号挡不住这些变化。
  - 备选：按能力协商结果放行，版本只作记录。
- **不改会怎样**：非 `2.0.x` 的 Gravitino 实例同步时 `unsupported` 并阻断。
- **影响 M10 导入范围**：是（直接：决定哪些 Gravitino 版本的目录能成为导入来源）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/gravitino.rs:79-84`；测试 `crates/metric-providers/tests/gravitino.rs`、`crates/metric-cli/tests/catalog/governance/external.rs`。
- **依据**：`specs/060-gravitino-integration/spec.md:31,52,81`；`specs/060-gravitino-integration/evidence.md:135`。

## G5 接受的目录类型

- **决策**：同步时接受哪些 Gravitino 目录类型。
- **当前推荐**：只接受 `relational` 且 `provider` 为 `jdbc-doris`（`specs/060-gravitino-integration/spec.md:53`）。
- **影响**：其他类型的类型映射未核对；范围根指向其他目录时实例被阻断。
- **反对意见**：
  - Gravitino 的目录类型很多，只接一种等于把"外部目录"限定为"Doris 的另一个视图"。
  - 本项目的执行引擎只有 Doris（`docs/PROJECT.md:65`），非 Doris 目录的表本来就不能绑定执行；但"不能执行"与"不能浏览、不能导入为草稿"是两回事。
  - 备选：同步阶段接受所有 `relational` 目录并标注不可绑定，导入时再拒绝。
- **不改会怎样**：只有 `jdbc-doris` 目录的表可同步，因而可导入。
- **影响 M10 导入范围**：是（直接）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/gravitino.rs:109-110`；测试 `crates/metric-providers/tests/gravitino.rs`、`crates/metric-cli/tests/catalog/governance/external.rs`（`gravitino_live`）。
- **依据**：`specs/060-gravitino-integration/spec.md:19,53,83`；`docs/operations.md:273`。

## G6 网络地址策略

- **决策**：外部目录端点允许哪些网络地址。
- **当前推荐**：沿用数据库地址策略：默认只允许回环，`--allow-private-databases` 时允许私网 IPv4 与解析到单一私网地址的名称，公网地址拒绝；启动时解析并固定地址（`specs/060-gravitino-integration/spec.md:54`）。
- **影响**：防止把服务当作任意请求代理；该开关的含义扩大到外部目录；公网托管目录不可达。
- **反对意见**：
  - 企业目录常以 SaaS 形式提供，Databricks 工作区只有公网端点。
  - 把数据库开关的含义扩大到外部目录，让一个开关同时放开两类出站。
  - 实例已有精确的主机白名单 `allowed_hosts`（`specs/059-catalog-provider/spec.md:118`），再叠一层地址策略是重复约束。
  - 备选：为外部目录单设开关，只依赖 `allowed_hosts` 与信任根。
- **不改会怎样**：公网托管目录连不上，与 061 U8 是同一决定。
- **影响 M10 导入范围**：是（直接：决定公网托管目录能否成为导入来源）。**待 A2**：Databricks 托管版是否在目标范围内。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/transport.rs:111,137`、`crates/metric-db-host/src/lib.rs`、`crates/metric-server/src/providers.rs:27`、`crates/metric-server/src/main.rs:51`；测试 `crates/metric-providers/src/config.rs`（`provider_config`、`unity_config` 的默认策略与私网策略两组）。
- **依据**：`specs/060-gravitino-integration/spec.md:54,128`；`specs/060-gravitino-integration/evidence.md:140`；`specs/061-unity-catalog-integration/spec.md:61`。

## G7 明文 HTTP

- **决策**：是否允许明文 HTTP，以及 TLS 版本下限。
- **当前推荐**：只允许回环地址字面量用明文；其余必须 HTTPS、TLS 1.3、只信任配置的根（`specs/060-gravitino-integration/spec.md:55`）。
- **影响**：本机测试与边车代理可用明文；TLS 1.2 的服务端连不上。
- **反对意见**：
  - TLS 1.3-only 对企业内网的旧网关过严。
  - 边车代理在非回环地址上以明文转发是常见部署方式，当前不允许。
  - 备选：允许私网地址上的明文（与 G6 的私网开关绑定），或允许 TLS 1.2。
- **不改会怎样**：非回环地址必须 HTTPS 加 TLS 1.3。
- **影响 M10 导入范围**：是（间接：决定哪些部署形态的目录能同步，因而能导入）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/transport.rs:111,196-207`、`crates/metric-tls/src/lib.rs`；测试 `crates/metric-providers/tests/transport.rs`。
- **依据**：`specs/060-gravitino-integration/spec.md:55,128,133`；`specs/060-gravitino-integration/evidence.md:130`。

## G8 凭据形式

- **决策**：适配器接受什么形式的凭据。
- **当前推荐**：部署环境变量或文件给出完整的 `Authorization` 值，只接受 `Basic` 与 `Bearer` 方案（`specs/060-gravitino-integration/spec.md:56`）。
- **影响**：不实现令牌获取；令牌到期由运维轮换并递增 `revision`，重启生效。
- **反对意见**：
  - Bearer 令牌会过期，静态配置意味着定期人工轮换加重启。
  - OAuth 客户端凭据流是企业目录的常见方式，当前不支持。
  - 备选：支持客户端凭据自动换取令牌。这需要出站到身份提供方，与 G6 的地址策略相关。
- **不改会怎样**：令牌到期后同步以 `auth` 失败、实例 `untrusted`（059 D5），直到运维更换凭据并重启。
- **影响 M10 导入范围**：是（间接：决定需要动态令牌的目录能否同步，因而能导入）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/transport.rs:158-175`、`crates/metric-providers/src/config.rs:40`、`crates/metric-server/src/secret.rs`、`crates/metric-catalog/src/provider.rs:104`；测试 `crates/metric-providers/tests/transport.rs`、`crates/metric-providers/src/config.rs`。
- **依据**：`specs/060-gravitino-integration/spec.md:56,132,165`；`specs/060-gravitino-integration/evidence.md:153`。

## G9 端点与 Metalake 变化

- **决策**：端点或 Metalake 变化时如何让旧描述失效。
- **当前推荐**：服务端把端点与 Metalake 的摘要写入实例配置的 `binding`，变化即升代（`specs/060-gravitino-integration/spec.md:57`）。
- **影响**：换远端后旧描述立即阻断，须给出当前代次并重新全量；059 的配置摘要对未设置 `binding` 的实例不变。
- **反对意见**：
  - 升代使全部旧描述不可见，直到重新全量。
  - 一个实例只绑定一个 Metalake（`specs/060-gravitino-integration/spec.md:63`），所以不存在"改一个 Metalake 影响其他 Metalake"的问题；代价是换 Metalake 时全部对象都要重新同步。
  - 备选：按对象粒度阻断。
- **不改会怎样**：换端点或 Metalake 后旧描述立即不可见，重新全量后恢复。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/config.rs:177-190`、`crates/metric-catalog/src/provider.rs:106-109`、`crates/metric-catalog/src/sync.rs:221`；测试 `crates/metric-providers/src/config.rs`、`crates/metric-cli/tests/catalog/governance/external.rs`（重启与换 Metalake）。
- **依据**：`specs/060-gravitino-integration/spec.md:57,167`；`specs/060-gravitino-integration/evidence.md:113,154`。

## G10 对象详情返回 501 或 400

- **决策**：对象详情返回 501 或 400 时，隔离该对象还是阻断实例。
- **当前推荐**：按对象畸形隔离（`specs/060-gravitino-integration/spec.md:58`）。
- **影响**：一张不可表达的表不拖垮整个实例；其余位置的 501 仍阻断实例。
- **反对意见**：
  - 501 在 HTTP 语义里是"未实现"，可能是远端整体不支持某功能，而不是单表问题。
  - 按对象隔离会让"远端升级后全面 501"表现为"表一张张消失"，而不是"实例不可用"。
  - 实测带 NGRAM_BF 索引的表详情返回 501（`specs/060-gravitino-integration/evidence.md:39`），这是单表问题。
  - 备选：连续若干个对象 501 时升级为实例阻断。
- **不改会怎样**：不可表达的表留在索引里但对任何入口不可见（`specs/060-gravitino-integration/evidence.md:91`）。
- **影响 M10 导入范围**：是（间接：被隔离的表不能导入）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/transport.rs`（状态码映射）、`crates/metric-providers/src/gravitino.rs:174`；测试 `crates/metric-providers/tests/gravitino.rs`、`crates/metric-cli/tests/catalog/governance/external.rs`。
- **依据**：`specs/060-gravitino-integration/spec.md:36,58,142-143`；`specs/060-gravitino-integration/evidence.md:111`。

## G11 配置代次的来源

- **决策**：部署配置如何给出实例代次。
- **当前推荐**：部署配置的 `generation` 填当前代次，首次为 0；配置未变时忽略（`specs/060-gravitino-integration/spec.md:59`）。
- **影响**：改配置必须显式给出当前代次，防止旧配置文件回滚覆盖。
- **反对意见**：
  - 运维要手工维护代次；配置管理系统回滚旧文件时服务会拒绝启动，这是设计意图。
  - 对 M10：导入产生的本地状态变化是否也该升代没有定。
  - 备选：由服务端记录配置指纹，配置变化自动升代。
- **不改会怎样**：保持现状；代次不符时服务不启动。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/config.rs:35,151,196`、`crates/metric-server/src/providers.rs:41-50`、`crates/metric-catalog/src/sync.rs:221`；测试 `crates/metric-providers/src/config.rs`、`crates/metric-cli/tests/catalog/governance/external.rs`。
- **依据**：`specs/060-gravitino-integration/spec.md:59,168`；`specs/060-gravitino-integration/evidence.md:147,154`。
