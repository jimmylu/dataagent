# ADR-009 口径冲突检测、提示方式、名称映射与版本协商

草案 · 2026-12-26 · 数据架构师主笔 · 待产品负责人、安全与治理工程师、评测与质量工程师、Rust 平台后端工程师会签 · 背景：ADR-007 决策 5 把「冲突检测、提示方式与版本协商」另立 ADR（[007-process-and-mode-boundaries.md](007-process-and-mode-boundaries.md):86）；本 ADR 同时修订 ADR-007 决策 5 的 `:82`—`:86`

## 背景

1. **平台侧存在第二套口径表达。** `agents/sales/agent.yaml` 的 `knowledge_store.sql_expressions`（`:18`—`:20`，三条聚合/派生口径）、`instructions`（金额口径在 `:27`，时间口径在 `:28`）、`synonyms`（`:13`，与 `:18` 重复定义同一指标）、`example_sql`、`benchmarks[].expected_sql`、`trusted_assets`。这些文本直接进提示词（`src/genie/semantic/context.py:65-68`）或被评测执行（`src/genie/evals/runner.py:74,91`）；`sql_expressions` 从不被解析或校验（`src/genie/agents/definition.py:106-131` 只校验 `example_sql`、`benchmarks[].expected_sql`、`trusted_assets[].sql`）。
2. **两侧生命周期不同。** 后端口径有不可变 revision、publication 与撤销/回滚（038/040/041）；平台侧无版本，随 agent 草稿保存（`src/genie/agents/store.py:96-104`）。
3. **命名空间不兼容。** 后端视图、表、列、维度、度量名必须是小写 ASCII 标识符、1—63 字节（`crates/metric-compiler/src/definition.rs:63-68`）；平台用中文名（`净销售额`、`订单数`、`客单价`）。后端 metric view YAML 顶层只有 `version`、`source`、`filter`、`dimensions`、`measures`（`crates/metric-compiler/src/metric_view.rs:209-233`），没有显示名字段。
4. **跨层今天没有可比对的对象。** 后端已有已发布模型的列举、版本、发布与血缘端点（038 的 `GET /v1/assets/models/{name}/revisions/{revision}`、`GET /v1/assets/models?after={name}`；040 的 `GET /v1/assets/models/{name}/publications`），但跨层合同需要的「读已发布模型口径结构（维度、度量、时间口径、过滤口径）」是否可由这些端点满足，尚未核实；本 ADR 不假定其存在。平台对后端零 HTTP 调用（`src/genie` 下无 `METRIC_`、`metric-server` 引用）。
5. **口径可解释性三件套（`metric_source` + `asset`（含版本）+ `sql_ref`）由事件 schema 草案定义**（平台工程 draft PR #14，未合入 main，仓库内零命中）；本 ADR 引用其判据：口径解释只认 `metric_source=backend_published_model` 且 `asset.version` 齐备。

## 决策

### 1. 判据：是否构成指标语义按内容判定，不按字段名判定

- 凡是决定「一个数字怎么算出来」的内容——度量、聚合、派生口径、时间口径、来源与过滤口径——是指标语义，权威在后端已发布模型。
- 其余（术语同义词、关联提示、取值提示、示例写法、纯参数化过滤与排序）属说明性上下文。
- 同一字段可以同时含两类内容；字段级清单只用于冻结（可机器判定），不用于口径归属。
- 本判据修订 ADR-007 决策 5 的 `:82`—`:85`：原 `:83` 把 `sql_expressions` 归入「示例写法」，与仓库事实相反，已删除。

### 2. 权威与冲突检测的对象

- **唯一权威**：后端已发布 metric view（`revision` + `publication`）。平台侧任何条目与它冲突时一律以后端为准。
- **检测对象**（平台侧条目 × 后端模型）：`knowledge_store.sql_expressions`；`knowledge_store.synonyms` 中携带口径表达式的条目；`knowledge_store.joins`（来源与连接口径）；`knowledge_store.column_values`（取值与过滤口径）；`instructions` 中的口径规则；`trusted_assets` 中含度量、聚合、派生口径或时间口径的部分；`example_sql`；`benchmarks[].expected_sql`。
- **检测输入**：读 git 内 `agents/*/agent.yaml` 的明文；冻结门禁草案拟定的基线路径 `config/freeze/metric-definitions.json`（尚未实现，仓库内不存在）只用于冻结判定，不作为检测输入（安全侧要求基线只存哈希）。
- **两级检测**：
  - **平台侧自检**（今天即可做，不依赖后端）：同一 agent 内部条目之间的重复与矛盾。已存在的第一类冲突：`synonyms.销售额`（`agents/sales/agent.yaml:13`）与 `sql_expressions.净销售额`（`:18`）定义同一指标。
  - **跨层检测**（前置见决策 7）：平台条目与后端已发布模型的度量、维度、时间口径比对。

检测分级不使用 L 编号；`L0`/`L1`/`L2` 只指事件 schema 的留存层级。

### 3. 提示方式：不得静默降级

- 已确认的语义差异必须在产品里可见（[PROJECT.md](../PROJECT.md)）；不得静默降级，不得用自由 SQL 兜底。
- Genie One 视图：冲突或口径缺失时明确拒答，并说明缺哪个口径；不返回自由 SQL 结果。
- Analytics and AI 视图：显示冲突条目与权威来源（模型名 + `revision` + `publication`）。
- 事件层：冲突相关事件带 `metric_source` 与 `asset.version`；版本不齐备的事件不得声明为权威口径解释。
- **平台侧自检的提示方式：重复与矛盾分开处理。**
- **重复定义**（两条条目表达同一口径，例如 `knowledge_store.synonyms` 的 `销售额` 与 `knowledge_store.sql_expressions` 的 `净销售额`）：不阻断查询，但不得静默。Agent 构建器与定义编辑页在保存时列出冲突条目对（字段 + 条目）并要求选择以哪一条为准或标记为待迁 metric view；运行时在口径说明里显示「该口径在平台侧存在重复定义，权威待迁 metric view」；事件带 `metric_source=platform_metric_expression` 且不得声明 `authoritative`。
- **矛盾定义**（两条条目对同一指标给出不同算法）：Genie One 必须拒答并说明口径不可确定；Analytics and AI 视图显示两条条目与差异。平台侧自检发现的冲突不等于口径缺失，因此不因重复定义拒答；拒答只用于矛盾或权威缺失。
- **明细的权限门槛**：冲突条目对明细（字段 + 条目 + 差异）只在调用者已通过 agent 定义读权限校验时展示；未通过者只看到不含条目内容的提示（例如「该口径在平台侧存在重复定义，权威待迁 metric view」）。事件里带条目文本时适用同一门槛。本条约束本节上述各条中的明细展示。
- **拒答顺序：先判权限、后给原因**：先做权限判定；无权时统一返回无权限，不区分口径缺失、冲突还是不存在；有权才说明缺哪个口径或哪两条矛盾。理由：调用者对相关资产本无权限时，「缺口径 X」与「无权」的差别本身是存在性泄露（与 item 30 的 404 选择、INV-11 同一口径）。

### 4. 名称映射与显示名

- 后端名称约束（小写 ASCII、1—63 字节）不变；平台侧中文名不得直接作为后端标识符。
- **显示名归后端模型定义**：metric view YAML 需要一个显示名字段（`display_name` 或等价的 `labels`），随 revision 一起发布；平台按名称 + 版本引用显示名。理由：显示名若放平台，平台就成为第二份口径命名权威，与「后端 YAML 唯一权威」冲突。
- 平台侧既有中文指标名在迁移期内以引用方式收敛（引用 metric view 的度量标识 + 显示名），不复制定义。

### 5. 版本协商

- 平台按 `revision` + `publication` 引用口径，不复制定义；平台条目不得覆盖已发布模型。
- 破坏性口径变更沿用后端既有 `BREAKING_CHANGE` 判定；平台引用到不兼容 revision 时必须拒答，不得降级。
- 跨层合同层面：口径只读端点返回模型名、`revision`、`publication`、维度、度量、时间口径与过滤口径；版本协商沿用合同 v0.1 的显式版本 header，不做静默兼容。

### 6. 明确不做

- 不代替冻结门禁（草案，尚未实现）：冻结按字段执行，本 ADR 只裁口径归属与冲突处理。
- 不代替授权：行级过滤与列掩码在逻辑计划层注入，归身份透传切片。
- 不做跨层 SQL 执行，也不判断两条 SQL 是否等价；等价性判断需要编译或执行，后端定义层已有保存时的全量编译校验可复用（038）。
- 不对 `instructions` 的自由文本做语义推断，只做条目级定位。

### 7. 前置与生效

- **跨层检测的前置**：跨层合同 v0.1 定稿（含口径只读端点）+ metric_view 作为一类资产进目录。在此之前只做平台侧自检。
- 本 ADR 为草案；会签前不作为实现或排期依据。
- 与冻结门禁（草案，尚未实现）的接口：冻结门禁不触碰语义判断；本 ADR 不改冻结范围与强度。

### 8. 冻结例外与解冻顺序

- **不整体解冻 B 档。** P0 草案的基准题改造走例外登记，不走解冻：冻结门禁草案拟定的 `config/freeze/exceptions.json`（尚未实现），`approval_ref` 用 P0 草案的 change 目录 `openspec/changes/catalog-metric-view-assets`（尚未创建；例外登记生效前该目录必须先创建，否则门禁「引用必须可解析」的断言会失败），范围限定为 `benchmarks` 字段且仅限该 change 目录内的题，带到期时间。例外不得覆盖「冻结期不得新增含 A 档字段的 agent」。
- **顺序**（任一步未完成不得进入下一步）：1) metric_view 作为一类资产进目录；2) A 档口径条目逐条迁为 metric view；3) 基准题 `expected_sql` 改为引用 metric view（`revision` + `publication`）；4) A/B 档整体解冻（退役判据）。
- **过渡期约束**：改造后的基准题必须标注「期望口径来源：平台侧（过渡期）」；评测不得以平台侧 `sql_expressions` 作为口径依据。
- **仓库外的评测集**：冻结门禁只覆盖仓库内 `agents/*/agent.yaml`。60 题评测集当前不在仓库内，既不受门禁约束也不受基线保护；入库时每题必须带口径来源标注（metric view 名 + `revision`，或「过渡期平台侧口径」），否则入库即成为第二份无版本口径权威。
- **解冻判据补一条**：不得早于「评测集每题口径来源均指向已发布 metric view」。
- **档位术语（与冻结门禁草案一致，权威在门禁草案的术语表）**：A＝指标语义；B＝示例与评测资产；C＝只记录不阻断；D＝按字段冻结、迁移义务待定。
- **D 档（`knowledge_store.joins`、`knowledge_store.column_values` 默认 D）**：阻断强度与 A、B 档同批——增删改一律阻断；tier 只决定迁移义务与审批路径，不决定是否阻断。tier 变更需产品负责人与数据架构师双签，且必须在冻结基线 diff 中可见。
- **D 档的迁移义务**：默认不要求在过渡期内迁入 metric view；但任一条目一旦按决策 1 的内容判据被判定为携带口径（来源与连接口径、取值与过滤口径），即按 A 档承担迁移义务，裁决记录进本 ADR 的后续修订或对应 openspec change。`joins` 例外：它属于已发生的口径双写而非预防性冻结，迁移义务立即生效（与 A 档同）。
- **`column_values` 是预防性冻结**：该字段现状类型只接受字面值列表，表达式形态的过滤口径实际落在 `synonyms`；冻结它是为防止将来类型放宽后成为口径写入通道，不是已发生的风险。字段类型放宽（例如允许表达式）必须先按决策 1 的内容判据复核并双签，否则不得放宽。
- **`joins` 不是预防性冻结**：它已携带来源与连接口径（`agents/sales/agent.yaml:14-16`），且描述的关系后端执行面做不到（catalog 恰好一张表，`crates/metric-doris/src/policy.rs:299-312`；消费查询拒 JOIN，`crates/metric-compiler/src/query.rs:273-278`）。
- **D 档退役判据（与 60 题集同一机制）**：D 档字段在仓库内零条目、或其全部条目已按名称+版本引用 metric view 之前不得解冻；解冻需双签，tier 变更记录在基线 diff 中。
- **例外条目必须机器可判定**：每条例外含 gate、字段/路径范围、`approval_ref`、绝对到期 `expires_at`（ISO 8601）或机器可判定的 `expires_when`；不接受「条件满足时」这类自由文本。
- **不可例外清单**：口径门禁两条——不得新增含 A 档字段的 agent；不得减少口径相关校验覆盖。授权门禁四条不变——平台新增授权执行点、放宽 fail-closed、新增直连数据库、平台新增策略语义或口径定义。
- **例外的增删改必须写审计事件**并在治理页可见，事件词表用 `product.freeze.exception_changed`。

## 影响

- **ADR-007 决策 5 `:82`—`:86` 由本 ADR 修订**：删除原 `:83`；`:82` 与 `:85` 替换为四条（不得覆盖、按内容判定是否指标语义、冻结按字段执行而口径归属按内容判定、冲突以后端为准且不得静默降级）；`:86` 改为指向本 ADR。该修订按双签口径（产品负责人 + 数据架构师）会签，并记入 ADR-007 的修订记录。
- 平台侧自检可在过渡期内独立落地，不依赖后端。
- 需要后端新增两件：metric view 显示名字段；口径只读端点（属跨层合同 v0.1）。

## 范围声明

本 ADR 不含：冻结范围与强度（口径冻结门禁，草案，尚未实现）、行列级授权与注入点（身份透传切片）、DuckDB 语义规则集（另立 ADR，数据架构师主笔）、跨层 HTTP 合同细节（数据架构师，合同 v0.1）。

## 会签

草案 · 2026-12-26 · 数据架构师主笔 · 待产品负责人、安全与治理工程师、评测与质量工程师、Rust 平台后端工程师会签。会签前不作为实现或排期依据。决策 8 中 `joins` 迁移义务立即生效为项目经理裁定的偏离（D 档默认值为迁移义务待定）；依据：`joins` 是已发生的口径双写（`agents/sales/agent.yaml:14-16` 决定来源与连接口径），且其描述的关系后端执行面做不到（catalog 恰好一张表、消费查询拒 JOIN）。`column_values` 保持迁移义务待定（预防性冻结）。
