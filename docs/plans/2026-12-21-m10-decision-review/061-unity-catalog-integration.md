# 061 Unity Catalog 只读接入：U1—U8

M10 决策评审包（[索引](README.md)）。061 状态为 `draft`，U1—U8"按推荐项实现、待 owner 确认"（`specs/061-unity-catalog-integration/spec.md:50`）。字段含义见 [058 文件](058-schema-evolution.md)开头。

## U1 锁定的目标版本

- **决策**：适配器锁定哪个 Unity Catalog 版本，托管版如何处理。
- **当前推荐**：开源 0.8.0 的 `/api/2.1/unity-catalog`；托管版以 2026-12-18 的公开文档为准，只记录差异（`specs/061-unity-catalog-integration/spec.md:54`）。
- **影响**：服务没有版本接口，无法在线拒绝其他版本；升级远端后须重跑真实核对。
- **反对意见**：
  - "无法在线拒绝"意味着任何版本的 Unity Catalog 都会被当作 0.8.0 同步。
  - 托管版与开源 0.8.0 的差异是实质性的：分页上限、排序不保证、不返回 `view_dependencies`、多出五类 `table_type`（`specs/061-unity-catalog-integration/evidence.md:64`）。适配器按"空页带令牌继续、令牌缺失才结束、依赖缺失记为未知、未列出的类型跳过"处理，这些分支只在脚本化远端上核对过。
  - M10 若要导入 Databricks 的 Metric View，恰好需要托管版，而 U1 把它排除在实测之外。
- **不改会怎样**：只对开源 0.8.0 有实测保证；其他版本可能同步出错误结果而不报错。
- **影响 M10 导入范围**：是（直接：决定哪些 Unity Catalog 版本的目录能成为导入来源）。**待 A2**：托管版是否在目标范围内、取得参考的成本。
- **难以回退**：否。
- **若改推荐会触及**：现有代码没有版本检查。要新增版本探测需改 `crates/metric-providers/src/unity.rs:73`（`negotiate`）；服务没有版本接口，探测方式未确认。测试 `crates/metric-providers/tests/unity.rs`、`crates/metric-cli/tests/catalog/governance/external/unity.rs`。
- **依据**：`specs/061-unity-catalog-integration/spec.md:23,32,54,196`；`specs/061-unity-catalog-integration/evidence.md:43,64,179`。

## U2 实例绑定什么

- **决策**：实例配置绑定端点之外，是否绑定元存储 ID。
- **当前推荐**：端点与 `metastore_id`，协商时核对，不符即 `unsupported`（`specs/061-unity-catalog-integration/spec.md:55`）。
- **影响**：端点被指到另一个元存储时不会把两边的对象混在一起；运维需先查出元存储 ID。
- **反对意见**：
  - 查出元存储 ID 是额外一步。
  - 开发与测试环境重建元存储后 ID 变化，配置要跟着改，否则同步以 `unsupported` 失败。
  - 备选：只绑定端点。
- **不改会怎样**：元存储 ID 不符时同步以 `unsupported` 失败，实例被阻断。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/unity.rs:93-98`、`crates/metric-providers/src/config.rs:139,181-190`；测试 `crates/metric-providers/tests/unity.rs`、`crates/metric-providers/src/config.rs`。
- **依据**：`specs/061-unity-catalog-integration/spec.md:55,92`；`specs/061-unity-catalog-integration/evidence.md:95`。

## U3 身份方案

- **决策**：外部对象按稳定 ID 还是按名称识别。
- **当前推荐**：只接受 `stable_id`，稳定 ID 为 `table_id`（`specs/061-unity-catalog-integration/spec.md:56`）。
- **影响**：删表重建表现为旧身份缺席、新身份出现，不会被当成同一对象；远端没有按 ID 读取的接口，探测仍按名称读取再核对 ID。
- **反对意见**：
  - `table_id` 在删表重建后改变（`specs/061-unity-catalog-integration/evidence.md:50`）。对 M10 导入，"删表重建"表现为"旧对象缺席、新对象出现"，导入方要决定已导入的本地模型是否跟随新身份。
  - 远端没有按 ID 读取的接口，探测要按名称读取再核对 ID；对象被改名且同名位置出现另一个对象时，旧身份的探测得到 `not_found`（`specs/061-unity-catalog-integration/spec.md:198`）。
  - 备选：`name` 模式（060 的做法），改名与重建都靠内容摘要发现。
- **不改会怎样**：身份按 `table_id`；M10 的导入映射以 `table_id` 为外部键。
- **影响 M10 导入范围**：是（间接：决定导入映射的外部键与重建对象的处理，不改变导入覆盖的对象）。
- **难以回退**：是。M10 的导入映射一旦按 `table_id` 建立，改身份方案要重建映射。
- **若改推荐会触及**：`crates/metric-providers/src/config.rs:139`、`crates/metric-providers/src/unity.rs:115`、`crates/metric-providers/src/unity/record.rs:110`、`crates/metric-catalog/src/provider.rs:26-40`、`crates/metric-catalog/src/sync/transition.rs`；测试 `crates/metric-providers/tests/unity.rs`、`crates/metric-cli/tests/catalog/governance/external/unity.rs`、`crates/metric-catalog/src/tests/provider.rs`。
- **依据**：`specs/061-unity-catalog-integration/spec.md:37,56,129,198`；`specs/061-unity-catalog-integration/evidence.md:50,153`。

## U4 同步哪些表类型

- **决策**：哪些 `table_type` 同步到本地索引。
- **当前推荐**：`MANAGED`、`EXTERNAL` 记为 `table`，`VIEW` 记为 `view`，`METRIC_VIEW` 记为 `metric_view`；其余类型跳过（`specs/061-unity-catalog-integration/spec.md:57`）。
- **影响**：未实测的类型不猜测；物化视图、流表与托管版专有类型在本地不可见，也没有计数。
- **反对意见**：
  - 托管版的 `MATERIALIZED_VIEW`、`STREAMING_TABLE`、`FOREIGN` 与两种 `SHALLOW_CLONE` 被静默跳过（`specs/061-unity-catalog-integration/evidence.md:64,73`）。用户看到"目录里少了几张表"而无从知道原因。
  - 物化视图在业务上常被当作表使用。
  - 备选：同步为 `unsupported` 类型并计数，在入口可见。
- **不改会怎样**：三类对象可见，其余类型不可见且无计数。
- **影响 M10 导入范围**：是（直接：决定导入能覆盖哪些对象类型）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/unity/record.rs:28-33`；测试 `crates/metric-providers/src/unity/record.rs`（`unity_records`）、`crates/metric-cli/tests/catalog/governance/external/unity.rs`。
- **依据**：`specs/061-unity-catalog-integration/spec.md:38,57,79-84,197`；`specs/061-unity-catalog-integration/evidence.md:51,73`。

## U5 是否请求仅浏览对象

- **决策**：同步请求是否带 `include_browse=true`。
- **当前推荐**：是（`specs/061-unity-catalog-integration/spec.md:58`）。
- **影响**：仅有 `BROWSE` 的同步账号能发现对象但读不到定义；部分可见的对象每次同步多一次详情读取。
- **反对意见**：
  - 用 `BROWSE` 账号同步会得到"全部对象、全部没有定义"的索引。M10 导入时这些对象没有定义可导入，调用者可能以为同步配置错了。
  - 061 实测给出的推荐最小授权是 Schema 上的 `READ METADATA`（`specs/061-unity-catalog-integration/evidence.md:55`），按推荐授权的账号用不到 `include_browse`。
  - 备选：同步账号不带 `include_browse`，要求 `READ METADATA`。
- **不改会怎样**：仅浏览对象以 `partial` 出现，定义与依赖未知。
- **影响 M10 导入范围**：是（间接：仅浏览对象没有定义，不能作为 Metric View 导入）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/unity.rs:26,124-142,162`、`crates/metric-providers/src/unity/record.rs:148`；测试 `crates/metric-providers/tests/unity.rs`、`crates/metric-providers/src/unity/record.rs`、`crates/metric-cli/tests/catalog/governance/external/unity.rs`。
- **依据**：`specs/061-unity-catalog-integration/spec.md:42-43,58,101,117,123`；`specs/061-unity-catalog-integration/evidence.md:56,152`。

## U6 外部 Metric View 的处理

- **决策**：外部 Metric View 同步到本地后如何处理。
- **当前推荐**：只保存定义原文并经外部描述入口读取；不进入本地模型列表，不发布（`specs/061-unity-catalog-integration/spec.md:59`）。
- **影响**：与 ADR-005 一致；导入与语义校验留给 062 之后。
- **反对意见**：
  - 这正是 M10 要做的"导入"。按推荐实现意味着 M10 必须在 U6 之外新增导入入口，并决定：导入是否要求先经 062 评估、草稿是否必须 `equivalent`、导入后的本地模型与外部对象的关联怎么存。
  - U6 本身不阻碍 M10，但它确立了"外部 Metric View 不是本地模型"的现状；`metric catalog list`、`SHOW METRIC VIEWS`、`DESCRIBE` 与查询准入都不读外部索引（`specs/061-unity-catalog-integration/spec.md:179`）。
  - 备选：现在就改为"外部 Metric View 可导入为本地草稿模型"（未保存、不可发布），让 M10 只做绑定与发布。
- **不改会怎样**：外部 Metric View 只在 `metric catalog external` 可见。
- **影响 M10 导入范围**：是（直接）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/unity/record.rs`（`METRIC_VIEW` 映射与定义原文）、`crates/metric-api/src/catalog/external.rs:50-81`、`crates/metric-catalog/src/sync.rs:376`；测试 `crates/metric-cli/tests/catalog/governance/external/unity.rs`（H6105 断言本地列表在同步前后相同）。
- **依据**：`specs/061-unity-catalog-integration/spec.md:5,18,59,167-179`；`specs/061-unity-catalog-integration/evidence.md:75,137`。

## U7 定义的大小上限

- **决策**：视图与 Metric View 的定义原文允许多大。
- **当前推荐**：128 KiB，超出则只隔离该对象（`specs/061-unity-catalog-integration/spec.md:60`）。
- **影响**：保证任何可见对象都能放进一页外部描述；超大的视图定义读不到。
- **反对意见**：
  - 128 KiB 是为"一页外部描述 192 KiB 预算"服务的（`specs/060-gravitino-integration/spec.md:176`）。本地模型定义没有这个限制，M10 导入时这个上限与本地无关。
  - 大型视图定义（长 SQL）被静默隔离。
  - 备选：导入时放宽，外部描述入口继续按预算截断。
- **不改会怎样**：定义超过 128 KiB 的视图被隔离，读不到描述。
- **影响 M10 导入范围**：是（间接：超限对象不能导入）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/unity/record.rs:12,76`；测试 `crates/metric-providers/src/unity/record.rs`、`crates/metric-providers/tests/unity.rs`。
- **依据**：`specs/061-unity-catalog-integration/spec.md:60,113,201`；`specs/061-unity-catalog-integration/evidence.md:113`。

## U8 托管版端点

- **决策**：是否放开公网地址策略以接入 Databricks 托管版。
- **当前推荐**：不放开（060 G6），托管版只能经私网端点访问且未实测（`specs/061-unity-catalog-integration/spec.md:61`）。
- **影响**：公网上的 Databricks 工作区连不上；放开需要单独的出站策略决定。
- **反对意见**：
  - Databricks 工作区通常只有公网端点，私有链路不是所有客户都有。
  - 如果 M10 要覆盖 Databricks 托管版的 Metric View，U8 与 G6 必须先放开，并补实测。
- **不改会怎样**：托管版不可达。
- **影响 M10 导入范围**：是（直接：决定托管版的 Metric View 能否成为导入来源）。**待 A2**：Databricks 托管版是否在目标范围内。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-providers/src/transport.rs:111,137`、`crates/metric-db-host/src/lib.rs`；测试 `crates/metric-providers/src/config.rs`。
- **依据**：`specs/061-unity-catalog-integration/spec.md:23,61,202`；`specs/061-unity-catalog-integration/evidence.md:64,179`。
