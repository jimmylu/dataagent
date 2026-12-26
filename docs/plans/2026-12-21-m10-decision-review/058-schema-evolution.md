# 058 表结构演化：E1—E6

M10 决策评审包（[索引](README.md)）。058 状态为 `draft`，六项"按推荐项实现、待 owner 确认"（`specs/058-schema-evolution/spec.md:50`）。本文件只做评审准备，不改规格。

每项的字段：

- **影响 M10 导入范围**：改推荐后，M10 导入要覆盖的对象、格式、来源、判定档位或授权边界是否随之变化。`是`（直接）、`是`（间接：改变导入链路的绑定、发布、查询或运维条件，不改变导入覆盖的对象）、`否`。
- **难以回退**：按推荐项继续并在其上建设 M10 之后，再改要付出迁移或回溯成本。
- **若改推荐会触及**：crate 与测试的文件路径，按现有代码与验收映射整理；查不到的写"未确认"。

058 的六项都不改变 M10 导入覆盖的对象，但都落在导入之后的绑定、发布与运维环节。

## E1 入口

- **决策**：差异与影响放在 054 的登记/刷新响应里，还是独立只读接口。
- **当前推荐**：独立只读接口 `GET /v1/catalog/objects/{target}/dependents` 和 `metric catalog dependents`；登记响应保持 054 的精确回放，不附带差异（`specs/058-schema-evolution/spec.md:54`）。
- **影响**：054 的登记响应逐字不变，差异只在显式查询时计算；调用方要多发一次请求。
- **反对意见**：导入与绑定流程在表版本变化时需要"登记即知差异"；独立接口要求调用方记住再查一次，遗漏时表现为"刷新成功但不知道有 breaking"，而 058 的目的正是让变更可见。把差异并入登记响应会与 054 的幂等重放合同冲突：同一幂等键重放必须返回相同响应，而差异随之后的版本变化。
- **不改会怎样**：054 合同不变；M10 的导入与绑定步骤要显式调用 `dependents` 才能拿到差异。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-catalog/src/store/registration.rs`（`register_table`，第 155 行）、`crates/metric-catalog/src/store/managed/evolution.rs`、`crates/metric-api/src/catalog.rs:52,57`（登记与 `dependents` 路由）、`crates/metric-api/src/catalog/managed.rs:199`、`crates/metric-client/src/model.rs`、`crates/metric-cli/src/model.rs`；测试 `crates/metric-cli/tests/catalog/governance/registration.rs`、`crates/metric-cli/tests/catalog/governance/evolution.rs`、`crates/metric-catalog/src/tests/evolution.rs`。
- **依据**：`specs/058-schema-evolution/spec.md:9-17,54`；`specs/058-schema-evolution/evidence.md:42`（并发刷新与幂等回放）。

## E2 隐藏依赖

- **决策**：调用者看不到某些依赖模型时，是否提示"存在不可见的依赖"。
- **当前推荐**：不提示，与 055 一致；代价是低权限身份可能误判无影响（`specs/058-schema-evolution/spec.md:55`）。
- **影响**：空列表不代表没有依赖；需要完整影响时使用覆盖全部模型的身份（`specs/058-schema-evolution/spec.md:37`）。
- **反对意见**：导入方在绑定前做影响分析时，"空列表"与"没有依赖"不可区分；M10 的导入会往依赖图里加新模型，导入者看不到既有依赖时可能重复或误判。ADR-003 禁止的是"未授权的总数、隐藏依赖名称"（`docs/decisions/003-catalog-access.md:29`），"存在隐藏依赖"这一布尔提示不泄露名称。055 的列表是否也遵循同样规则，本次未核对（未确认）。
- **不改会怎样**：低权限身份的影响分析可能给出假阴性。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-catalog/src/store/managed/evolution.rs`（`visible_definition`，第 309 行）、`crates/metric-api/src/catalog.rs`（`dependents` 应答，第 286 行）、`crates/metric-client/src/model.rs`；测试 `crates/metric-cli/tests/catalog/governance/evolution.rs`（`dependents_visibility`）、`crates/metric-catalog/src/tests/evolution.rs`。
- **依据**：`specs/058-schema-evolution/spec.md:37,55`；`specs/058-schema-evolution/evidence.md:25,66`。

## E3 发布信息

- **决策**：发布号、绑定号与发布状态是否要求 `publish` 或 `rollback` 权限才能看到。
- **当前推荐**：能读取模型定义的身份即可见，不另要求 `publish` 或 `rollback`（`specs/058-schema-evolution/spec.md:56`）。
- **影响**：读定义的身份能看到发布号、绑定号和状态（`current`、`superseded`、`revoked`），每模型最多 100 条（`specs/058-schema-evolution/spec.md:31`）。
- **反对意见**：ADR-003 把 `PUBLISH`、`MANAGE_BINDING` 与 `READ_DEFINITION` 分成不同动作（`docs/decisions/003-catalog-access.md:18-20`）。绑定号与发布号属于发布治理信息，对只读身份没有业务必要，却能帮助推断部署结构。备选：只给 `state` 不给绑定号，或要求 `managed.audit`。
- **不改会怎样**：任何能读模型定义的身份都能看到发布与绑定号；M10 的导入方在导入前能看到目标模型是否已发布。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-catalog/src/store/managed/evolution.rs`（发布查询，第 292-304 行）、`crates/metric-api/src/catalog.rs`；测试 `crates/metric-cli/tests/catalog/governance/evolution.rs`、`crates/metric-catalog/src/tests/evolution.rs`。
- **依据**：`specs/058-schema-evolution/spec.md:31,56`；`specs/058-schema-evolution/evidence.md:29`。

## E4 判定

- **决策**：表版本变化后的影响判定是否新增 `compatible` 档位。
- **当前推荐**：复用 039，不新增 `compatible`；新增列也要复核（`specs/058-schema-evolution/spec.md:57`）。
- **影响**：`verdict` 只有 `review` 与 `breaking`；表版本变化至少需要复核（`specs/058-schema-evolution/spec.md:32`）。
- **反对意见**：新增列不改变已有列的合同，对只投影旧列的模型没有影响，却一律要求复核。M10 的链路是"导入→绑定→发布→查询"，每加一列就让所有导入模型重新走人工复核，成本随列数增长。057 的执行许可按完整合同核对，新增列也算不匹配（`specs/059-catalog-provider/spec.md:31`），所以执行层本来就会拦；`compatible` 省掉的只是人工复核。备选：新增列且模型未到达新列时判 `compatible`。
- **不改会怎样**：任何表版本变化都产生 `review`；导入的模型与既有模型一样，在表变化后要复核、重新绑定、重新发布，旧发布在换绑定前一律被拒（`specs/058-schema-evolution/evidence.md:41-46`）。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-catalog/src/store/managed/evolution.rs`（`Snapshot::impact`，第 181 行）、`crates/metric-catalog/src/change.rs`（`compare`，第 105 行）、`crates/metric-compiler/src/lineage.rs`；测试 `crates/metric-catalog/src/tests/evolution.rs`（`table_evolution`）、`crates/metric-cli/tests/catalog/governance/evolution.rs`（`evolution_lifecycle`）。
- **依据**：`specs/058-schema-evolution/spec.md:32-33,57`；`specs/058-schema-evolution/evidence.md:15,43-46`。

## E5 物理属性

- **决策**：原生类型、键和附加属性变化时，是否回显取值。
- **当前推荐**：只标 `physical`，不回显原生类型、键和附加属性（`specs/058-schema-evolution/spec.md:58`）。
- **影响**：差异里有 `physical` 标记但没有取值，运维要自己去 Doris 看。
- **反对意见**：差异报告不含取值时，"改了什么"仍要人工补一步。ADR-003 禁止泄露的是物理路径与连接信息；列的原生类型在目录字段里本就可见。备选：对有 `describe` 的身份回显原生类型。
- **不改会怎样**：物理属性变化只能看到标记。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-catalog/src/store/managed/evolution.rs:113-155`；测试 `crates/metric-catalog/src/tests/evolution.rs`（H5801 断言输出不含原生类型文本，`specs/058-schema-evolution/evidence.md:14`）。
- **依据**：`specs/058-schema-evolution/spec.md:30,58`。

## E6 上限

- **决策**：单次返回的依赖版本上限，以及超限后分页还是报错。
- **当前推荐**：单次 32 个依赖版本，超出返回 413，不做分页（`specs/058-schema-evolution/spec.md:59`）。
- **影响**：依赖多的表无法一次拿到完整影响，要用 `model` 参数逐个收窄。
- **反对意见**：063 实测的规模是 1 万张表、1 千个模型（`specs/063-catalog-acceptance/evidence.md:45`）；M10 导入后，被 33 个以上模型引用的表会更常见。逐个 `--model` 查询是线性次数的调用，每次重编译占用一个规划并发名额（`specs/058-schema-evolution/evidence.md:67`）。备选：分页，或提高上限。
- **不改会怎样**：超过 32 个依赖版本的表返回 413 `RESOURCE_LIMIT`。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-catalog/src/store/managed/evolution.rs:12,408-412`、`crates/metric-api/src/catalog.rs`（413 映射）；测试 `crates/metric-cli/tests/catalog/governance/evolution.rs`（`dependents_visibility` 用 33 个 `bulk_NN` 模型）。
- **依据**：`specs/058-schema-evolution/spec.md:43,59`；`specs/058-schema-evolution/evidence.md:30,67`。
