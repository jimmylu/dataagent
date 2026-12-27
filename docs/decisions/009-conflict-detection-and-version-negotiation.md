# ADR-009 口径冲突检测、提示方式、名称映射与版本协商

草案 · 2026-12-26 · 数据架构师主笔 · 待产品负责人、安全与治理工程师、评测与质量工程师、Rust 平台后端工程师会签 · 背景：ADR-007 决策 5 把「冲突检测、提示方式与版本协商」另立 ADR（[007-process-and-mode-boundaries.md](007-process-and-mode-boundaries.md) 决策 5『口径权威来源与合并规则』末条；修订前文本（PR #13 合入前的 main 文本）原句为「冲突检测、提示方式与版本协商的具体裁定**另立 ADR**」，PR #13 文本为「冲突检测、提示方式、名称映射与版本协商的具体裁定见 ADR-009」）；本 ADR 同时修订 ADR-007 决策 5『口径权威来源与合并规则』整节（修订前文本（PR #13 合入前的 main 文本）「平台 knowledge store 只能补充**说明性上下文**，不得覆盖上述权威定义」一条及其三条子条目与末条）

## 背景

1. **平台侧存在第二套口径表达。** `agents/sales/agent.yaml` 的 `knowledge_store.sql_expressions`（`:18`—`:20`，三条聚合/派生口径）、`instructions`（金额口径在 `:27`，时间口径在 `:28`；按 owner 裁定，`金额` 不隐式等同 `净销售额`，`agents/sales/agent.yaml:27` 的写法属待修正的隐式等同）、`synonyms`（`:13`；曾被当作重复定义的示例，owner 裁定为不同口径（见决策 2 已裁决示例））、`example_sql`、`benchmarks[].expected_sql`、`trusted_assets`。这些文本直接进提示词（`src/genie/semantic/context.py:65-68`）或被评测执行（`src/genie/evals/runner.py:74,91`）；`sql_expressions` 从不被解析或校验（`src/genie/agents/definition.py` 只校验 `knowledge_store.joins`（`:101-114`，PR #33 合入后新增）、`example_sql`（`:128-129`）、`benchmarks[].expected_sql`（`:130-132`）与 `trusted_assets[].sql`（`:133-150`））。
2. **两侧生命周期不同。** 后端口径有不可变 revision、publication 与撤销/回滚（038/040/041）；平台侧无版本，随 agent 草稿保存（`src/genie/agents/store.py:96-104`）。
3. **命名空间不兼容。** 后端视图、表、列、维度、度量名必须是小写 ASCII 标识符、1—63 字节（`crates/metric-compiler/src/definition.rs:63-68`）；平台用中文名（`净销售额`、`订单数`、`客单价`）。后端 metric view YAML 顶层只有 `version`、`source`、`filter`、`dimensions`、`measures`（`crates/metric-compiler/src/metric_view.rs:209-233`），没有显示名字段。
4. **跨层今天没有可比对的对象。** 后端已有已发布模型的列举、版本、发布与血缘端点（038 的 `GET /v1/assets/models/{name}/revisions/{revision}`、`GET /v1/assets/models?after={name}`；040 的 `GET /v1/assets/models/{name}/publications`），但跨层合同需要的「读已发布模型口径结构（维度、度量、时间口径、过滤口径）」是否可由这些端点满足，已由决策 7 核实为今天不可得（见决策 7「跨层检测的口径输入今天不可得（后端核实）」）；本 ADR 不假定其存在。平台对后端零 HTTP 调用（`src/genie` 下无 `METRIC_`、`metric-server` 引用）。
5. **口径可解释性三件套（`metric_source` + `asset`（含版本）+ `sql_ref`）由事件 schema 草案定义**（平台工程 draft PR #14，未合入 main，仓库内零命中）；本 ADR 引用其判据：口径解释只认 `metric_source=backend_published_model` 且 `asset.version` 齐备。

## 决策

### 1. 判据：是否构成指标语义按内容判定，不按字段名判定

- 凡是决定「一个数字怎么算出来」的内容——度量、聚合、派生口径、时间口径、来源与过滤口径——是指标语义，权威在后端已发布模型。
- 其余（术语同义词、关联提示、取值提示、示例写法、纯参数化过滤与排序）属说明性上下文。
- 同一字段可以同时含两类内容；字段级清单只用于冻结（可机器判定），不用于口径归属。
- 本判据修订 ADR-007 决策 5『口径权威来源与合并规则』中把 `sql_expressions` 归入「示例写法」的表述（修订前文本（PR #13 合入前的 main 文本）「`src/genie/agents/definition.py` 的 `KnowledgeStore`（`synonyms`、`joins`、`sql_expressions`、`column_values`）只提供术语同义词、关联提示、示例写法与取值提示」一条），与仓库事实相反，已删除；PR #13 该节第 3 条「是否构成指标语义**按内容判定，不按字段名判定**」即本判据。
- **不同指标名默认不同口径、不做隐式等同**（owner 裁定 2026-12-26）：`销售额`（毛销售额）与 `净销售额` 是两个不同口径、两者并存；`金额` 也不隐式等同到 `净销售额`。

### 2. 权威与冲突检测的对象

- **唯一权威**：后端已发布 metric view（`revision` + `publication`）。平台侧任何条目与它冲突时一律以后端为准。
- **检测对象**（平台侧条目 × 后端模型）：`knowledge_store.sql_expressions`；`knowledge_store.synonyms` 中携带口径表达式的条目；`knowledge_store.joins`（来源与连接口径）；`knowledge_store.column_values`（取值与过滤口径）；`instructions` 中的口径规则；`trusted_assets` 中含度量、聚合、派生口径或时间口径的部分；`example_sql`；`benchmarks[].expected_sql`。
- **检测输入**：读 git 内 `agents/*/agent.yaml` 的明文；冻结门禁草案拟定的基线路径 `config/freeze/metric-definitions.json`（尚未实现，仓库内不存在）只用于冻结判定，不作为检测输入（安全侧要求基线只存哈希）。
- **两级检测**：
  - **平台侧自检**（今天即可做，不依赖后端）：同一 agent 内部条目之间的重复、矛盾与术语映射待确认。**已裁决示例：不同指标名默认不同口径**（不阻断、不进待裁决集 P、不进矛盾判定）：`synonyms.销售额`（`agents/sales/agent.yaml:13`）与 `sql_expressions.净销售额`（`:18`）已按 owner 裁定判为**两个不同口径**、不再是待裁决示例。显式登记的已知错误映射优先于『不同指标名默认不同口径』的不阻断默认；登记存在期间该条目对按 `metric_wrong_mapping` 拒答，条目删除或登记撤销后回到默认。
  - **跨层检测**（前置见决策 7）：平台条目与后端已发布模型的度量、维度、时间口径比对。

检测分级不使用 L 编号；`L0`/`L1`/`L2` 只指事件 schema 的留存层级。

### 3. 提示方式：不得静默降级

- 已确认的语义差异必须在产品里可见（[PROJECT.md](../PROJECT.md)）；不得静默降级，不得用自由 SQL 兜底。
- Genie One 视图：冲突或口径缺失时明确拒答，并说明缺哪个口径；不返回自由 SQL 结果。
- Analytics and AI 视图：显示冲突条目与权威来源（模型名 + `revision` + `publication`）。
- 事件层：冲突相关事件带 `metric_source` 与 `asset.version`；版本不齐备的事件不得声明为权威口径解释。
- **平台侧自检的提示方式：重复与矛盾分开处理。**
- **重复定义**（同一字段内两条条目表达同一口径；曾被当作重复定义的示例，owner 裁定为不同口径（见决策 2 已裁决示例））：不阻断查询，但不得静默。Agent 构建器与定义编辑页在查看与保存时列出冲突条目对（字段 + 条目）。冻结期内这些字段只读，不提供「选择以哪一条为准」的写入，只标记为待迁 metric view；解冻后保存时要求选择以哪一条为准或标记为待迁；运行时在口径说明里显示「该口径在平台侧存在重复定义，权威待迁 metric view」；事件带 `metric_source=platform_metric_expression` 且不得声明 `authoritative`。跨角色条目对按本节「字段角色与跨角色条目对」一条**优先**处理（先按术语规则判名：指标名不同 → 不同口径；同名或显式映射声明 → 术语映射待确认），均不进入矛盾判定；本条的运行时提示与事件标记同样适用。
- **矛盾定义**（两条条目对同一指标给出不同算法）：Genie One 必须拒答并说明口径不可确定；Analytics and AI 视图显示两条条目与差异。平台侧自检发现的冲突不等于口径缺失，因此不因重复定义拒答；拒答只用于矛盾或权威缺失；**过渡期内权威缺失不拒答**（见本节「过渡期拒答范围」），权威缺失拒答自跨层检测生效起适用。
- **平台侧自检不做语义等价性判断**（语义等价性需要编译或执行，见决策 6）；只做**文本规范化后的结构比较**：同一指标名下两条条目的口径表达式规范化后不同即按矛盾处理（Genie One 拒答，宁拒勿错），规范化后相同即按重复处理；规范化后仍无法比较的按「等价性未判定（`equivalence_undetermined`）」处理（见下条）。
- **明细的权限门槛**：冲突条目对明细（字段 + 条目 + 差异）只在调用者已通过 agent 定义读权限校验时展示；未通过者只看到不含条目内容的提示（例如「该口径在平台侧存在重复定义，权威待迁 metric view」）。事件里带条目文本时适用同一门槛。本条约束本节上述各条中的明细展示。本条适用范围覆盖本节全部提示方式：保存时的冲突条目对、运行时口径说明、Analytics and AI 视图的冲突条目与差异、Genie One 的拒答说明，以及事件里携带的条目文本。
- **拒答顺序：先判权限、后给原因**：先做权限判定；无权时统一返回无权限，不区分口径缺失、冲突还是不存在；有权才说明缺哪个口径或哪两条矛盾。理由：调用者对相关资产本无权限时，「缺口径 X」与「无权」的差别本身是存在性泄露（与 item 30 的 404 选择、INV-11 同一口径）。本条与本节原有条目冲突时以本条为准；「矛盾定义必须拒答并说明口径不可确定」的说明只在调用者已通过权限判定后给出，未通过者统一返回无权限，不进入本节任何提示。
- **过渡期全部平台侧口径条目都非权威**：`src/genie/semantic/context.py:65-68` 今天把 `sql_expressions` 渲染成「指标定义」给模型看；过渡期内所有平台侧口径条目在提示词与口径说明中必须标注非权威，不只针对重复定义。否则题面、提示词、期望三者都是平台口径，考的是模型是否复述平台口径，不是问数准确率。
- **过渡期拒答范围**：过渡期内只有平台侧自检确认的**算法矛盾**、`metric_wrong_mapping` 与 `term_unmapped` 才拒答；「权威缺失」拒答自跨层检测生效起适用。后端今天没有 `sales.*` 的已发布模型，若把「后端无对应已发布模型」判为权威缺失，评测与资产条目 12 条（`agents/sales/agent.yaml`：8 条 benchmark + 3 条 example_sql + 1 条 trusted_asset）与 60 题会全部变拒答，阶段 1 无法启动。（数据种子为 `src/genie/workspace/seed.py` 的 11 条 `SELECT`，与评测与资产条目不是同一集合，本 ADR 不混用「种子」一词。）过渡期拒答集由「只拒答算法矛盾」扩为「算法矛盾 + `metric_wrong_mapping` + `term_unmapped`」。
- **「同一指标」的判定键与等价性**：分三步——(a) 无法确定两条条目指同一指标（`metric_identity_undetermined`）（判定键缺失或不确定）→ 不拒答，按重复处理并标记待人工裁决；(b) 判定为同一指标后，口径表达式规范化后不同 → 矛盾，Genie One 拒答（宁拒勿错），规范化后相同 → 重复，不阻断；(c) 判定为同一指标但规范化后仍无法比较 → 不拒答，按「等价性未判定（`equivalence_undetermined`）」处理：Analytics and AI 视图标注「等价性未判定（`equivalence_undetermined`）」并列出条目对，标记待人工裁决；引用该指标的评测题按「口径待裁决」处理，既不计入正确也不计入拒答。理由：过渡期平台侧口径本就非权威，对「无法比较」拒答与允许用非权威口径作答自相矛盾；且现成第一类冲突（`agents/sales/agent.yaml:13` 的自然语言 `synonyms.销售额` 与 `:18` 的 SQL `sql_expressions.净销售额`）机械规范化大概率无法比较，而两者语义相同。矛盾判定的适用范围受「字段角色与跨角色条目对」一条约束：只在同一字段角色、同一指标名的条目之间做。
- **字段角色与跨角色条目对**：条目按字段角色分类——`knowledge_store.sql_expressions` 与 `trusted_assets` 中的口径部分为「口径表达式」角色；`knowledge_store.synonyms` 与 `knowledge_store.column_values` 为「术语/取值」角色；`instructions` 中的口径规则为「自然语言口径」角色；`example_sql` 与 `benchmarks[].expected_sql` 为「示例/评测」角色。矛盾判定只在**同一字段角色、同一指标名**的条目之间做；跨角色条目对**先按术语规则判名**——指标名不同 → **不同口径**（默认，不阻断、不进 P）；指标名相同或存在显式映射声明 → 「术语映射待确认（`term_mapping_unconfirmed`）」（进 P 披露、不得静默）。**已裁决示例：不同指标名默认不同口径**（不阻断、不进待裁决集 P、不进矛盾判定）：`agents/sales/agent.yaml:13` 的 `synonyms.销售额` ↔ `:18` 的 `sql_expressions.净销售额`。同角色内的「无法比较」仍按本节三分支条目不拒答、标记「等价性未判定（`equivalence_undetermined`）」。跨角色「术语映射待确认（`term_mapping_unconfirmed`）」的裁决期限为**不晚于 60 题入库**（入库题面要写明口径名，不能带着待裁决入库）；本 ADR 中的 `synonyms.销售额` ↔ `sql_expressions.净销售额` 示例已裁决为不同口径，不再受该期限约束。显式登记的已知错误映射优先于『不同指标名默认不同口径』的不阻断默认；登记存在期间该条目对按 `metric_wrong_mapping` 拒答，条目删除或登记撤销后回到默认。
- **不拒答不得变成静默作答**：Genie One 对「等价性未判定（`equivalence_undetermined`）」、「同一指标未定（`metric_identity_undetermined`）」与「术语映射待确认（`term_mapping_unconfirmed`）」三类仍要作答时，答案里必须带「该口径存在未裁决的重复定义」标注并引用条目对，位置与本节重复定义的运行时提示相同；答案层结构用产品侧已定的 **`pending_conflicts`**（必填字段 `conflict_id` / `pair` / `reason` / `used`），三类固定文案由平台固定注入、模型不得改写、判分只读结构化字段，本 ADR 不另立字段名。事件仍带 `metric_source=platform_metric_expression`，不得声明 `authoritative`。
- **待裁决集 P 必须显式披露**：P 的清单与条数必须在验收报告中披露，每条有裁决人与期限，不得静默。P 非空时的门槛后果、P 的字段结构与分母属评测体系落地项，不在本 ADR 范围。
- **拒答原因分类与盖章**：结构化拒答的 `reason` 分两层判定，顶层枚举七类——不可执行（执行面不支持，如跨表 JOIN）／口径缺失／`revision_incompatible`（引用的 metric view revision 与已发布版本不兼容；它不是缺口径，不塞进 `metric_missing` 的 `sub_reason`）／无权限／预算耗尽／用户停止／后端故障；`metric_missing`（口径缺失）类的 `sub_reason` 枚举为六项——`metric_contradiction`（算法矛盾）／`equivalence_undetermined`（等价性未判定）／`metric_identity_undetermined`（同一指标未定）／`authority_missing`（权威缺失：后端无对应已发布模型）／`metric_wrong_mapping`（平台映射指向错误口径，例如 `synonyms.销售额` 指向净销售额）／`term_unmapped`（术语在平台侧无映射）；不得并入自由文本。`metric_missing` 类下：`sub_reason=metric_contradiction` 触发拒答；`sub_reason=equivalence_undetermined` 或 `metric_identity_undetermined` **不触发拒答**（按本节三分支处理），只作标注与待裁决集 P 披露；`sub_reason=authority_missing` 在过渡期不拒答、自跨层检测生效起拒答；`sub_reason=metric_wrong_mapping` 与 `sub_reason=term_unmapped` **过渡期即拒答**。顶层 `revision_incompatible` 触发拒答且**不得降级**（与决策 5「平台引用到不兼容 revision 时必须拒答」一致）。`term_mapping_unconfirmed` 是待裁决来源、不是拒答 reason。运行时 `reason`（+ `sub_reason`）的枚举必须稳定，评测按「运行时 reason（+ sub_reason）与题目 `refuse_reason` 的映射匹配」判分：给了答案记漏拒答，拒答但原因码不匹配单列「原因错」计数。题目层 `refuse_reason` 至少含五码——`metric_contradiction` / `authority_missing` / `revision_incompatible` / `metric_wrong_mapping` / `term_unmapped`（PR #34 已按五码落地）；完整清单与 R 集分母属评测体系落地项（item 35），本 ADR 只要求至少含这五码。
  - **平台侧确定性层**：`src/genie/tools/sql_tools.py:43-44` 今天丢弃 `SqlGuardError.reason`，事件层只有自由文本 `error`，口径缺失与矛盾在代码里不存在；平台侧必须新增结构化 `reason`，不得从自由文本推断。
  - **后端错误码层**：`crates/metric-doris/src/policy.rs` 约 313 行把 `UNSUPPORTED_SYNTAX` 折叠成 `INVALID_REQUEST`，约 304-309 行把「多表 catalog」与「策略读阻断」都映射为 `READ_BLOCKED`——因此「不可执行」与「无权限」在后端码串上今天不可区分。
  - **判定依据**：以后端 **reason 变体**为准（item 54 正在补 reason 列），不以折叠后的码串为准；折叠未拆开前，「不可执行」与「无权限」两类在事件里必须标 `lossy`（安全侧词表的 `lossy_code` 概念）。仍不得依赖 message 文本（422 的 body 只有 `code` 与 `stage`）。
  - 本条仍受「先判权限、后给原因」约束：未通过权限判定时统一返回无权限，不进入任何其它原因分类。
- **`term_unmapped` 与既有 `term_mapping_unconfirmed`（术语映射待确认）的边界**：前者＝平台侧**不存在**该术语的任何映射条目；后者＝平台侧**存在**条目对、但跨角色或跨指标名的映射关系未经裁决。两者不得互串。并注明：在 sales agent 上 `term_mapping_unconfirmed` 已无实例（owner 裁定「不同指标名默认不同口径」，且 `synonyms.销售额` 走删除例外），该枚举值保留给其它 agent。
- **`metric_wrong_mapping` 过渡期的判定来源**必须是**显式登记的已知错误映射**（本次为 `openspec/changes/remove-sales-synonym-mapping/owner-decision.md` 登记的那一条），**不得启发式推断、也不得由模型判定**——决策 3 要求拒答原因由确定性层盖章；自动判定要等后端 metric view YAML 的同义词字段位落地后才有来源。该路径随 `remove-sales-synonym-mapping` 分支合入 main 后才可解析；在该分支合入前、以及该 change 归档（目录移入 `openspec/changes/archive/`）后，本引用只是示例，不得作为门禁「引用可解析」断言的对象；归档时必须同步更新本行。

### 4. 名称映射与显示名

- 后端名称约束（小写 ASCII、1—63 字节）不变；平台侧中文名不得直接作为后端标识符。
- **显示名与口径说明归后端模型定义**：metric view YAML 需要显示名字段（`display_name` 或等价的 `labels`），视图级与维度、度量级都要有，并为维度、度量提供自然语言口径说明字段（允许为空）；全部随 revision 一起发布，平台按名称 + 版本引用显示名与口径说明。理由：显示名或口径说明若放平台，平台就成为第二份口径命名与口径说明权威，与「后端 YAML 唯一权威」冲突。
- 平台侧既有中文指标名在迁移期内以引用方式收敛（引用 metric view 的度量标识 + 显示名），不复制定义。
- 过渡期若后端定义层短期不能扩，允许平台侧「后端限定名 → 显示名」映射表——只含显示名、不含口径结构，后端限定名或 `revision` 变化即失效；口径结构与口径说明不得放平台（与 P0 草案 O2 一致）。
- **YAML 版本与扩键顺序**：在 `0.1` 上扩键，**不升 `0.2`**——**前提是 `COMPILER` 常量与 `metric-compiler` crate 版本解耦（item 95）**；未解耦时任何解析器改动都会 bump 版本并触发全量快照 503。事实：扩键必须改 `metric-compiler` 的解析器（今天 `crates/metric-compiler/src/metric_view.rs:147-149` 对未知键直接报错），改解析器就会 bump crate 版本 → `COMPILER = concat!("metric-compiler/", version, "/038")` 变化 → `check_size` 精确匹配失败（`crates/metric-catalog/src/snapshot.rs:11-12,225-231`）→ 全部既有 revision `restore` 失败 → 503。约束三条：①新键属 `0.1` 的已知扩展，跨引擎互操作评估须**显式登记**，**不得静默以 `unknown_key` 拒绝整份文档**；②发布顺序：先发新二进制，再发含新键的 revision；③回滚顺序：先回滚 revision，再回滚二进制。解耦不可行时才考虑全量快照迁移（先例 `upgrade-039.sql`、`upgrade-042.sql`），该路径不可逆且需停机窗口，须 owner 批准。

### 5. 版本协商

- 平台按 `revision` + `publication` 引用口径，不复制定义；平台条目不得覆盖已发布模型。
- 破坏性变更沿用后端 review/breaking 两级判定（039：表达式、过滤、来源或 SQL 文本变化 = `REVIEW_REQUIRED`；字段删除、字段合同（类型/可空）变化、登记查询输出合同变化、旧/候选 SQL 编译失败 = breaking）。口径（度量表达式）变更今天不是 `BREAKING_CHANGE`；口径级破坏性判定作为新切片列入待办，本 ADR 不承诺后端已有该能力。平台引用到不兼容 revision 时必须拒答，不得降级。
- 跨层合同层面：口径只读端点返回模型名、`revision`、`publication`、维度、度量、时间口径（定义为「表达式中出现的时间函数 + 模型 filter 的时间条件」；定义层今天没有「时间口径」这一结构，时间分桶在维度/度量表达式内或消费查询里，如 `DATE_TRUNC`，见 025/026/032/033/034；可从定义文本解析；若要模型级时间口径字段，承认需要新字段与新切片）与过滤口径；版本协商需要新增显式版本 header（后端今天只有 `Authorization`、`Content-Type`、`Idempotency-Key` 三个头，版本靠路径前缀与库内 `metric.format`），属跨层合同 v0.1 的新增项。不做静默兼容。
- **发布范围比较**：同义词与口径说明的变更**必须产生比较条目并要求 `reviewed`**；显示名的变更可保持 `Compatible`、不要求 `reviewed`。理由：口径说明与术语决定口径怎么被理解与引用，绕过评审等于允许静默改口径；显示名只是呈现。后端现状的 `compare()` 对显示名／口径说明／同义词变更不产生条目、判 `Compatible`、不要求 `reviewed`（后端评估结论），本条要求改变该行为，属后端合同变更，需另立后端 specs 切片并单独验收。

### 6. 明确不做

- 不代替冻结门禁（草案，尚未实现）：冻结按字段执行，本 ADR 只裁口径归属与冲突处理。
- 不代替授权：行级过滤与列掩码在逻辑计划层注入，归身份透传切片。
- 不做跨层 SQL 执行，也不判断两条 SQL 是否等价（决策 3 的规范化比较是文本结构比较，不是语义等价性判断）；等价性判断需要编译或执行，后端定义层已有保存时的全量编译校验可复用（038）。
- 不对 `instructions` 的自由文本做语义推断，只做条目级定位。

### 7. 前置与生效

- **跨层检测的前置**：平台侧目录产品面落地 + 发布范围、只读、结构化的口径端点（维度/度量表达式 + 时间口径 + 模型 filter）。后端侧「metric_view 作为一类资产进目录」大体已满足（055 已实现，`GET /v1/catalog/objects?kind=METRIC_VIEW` 存在），真正缺的是平台侧目录产品面与口径只读端点。在此之前只做平台侧自检。
- 本 ADR 为草案；会签前不作为实现或排期依据。
- **合入顺序**：本 ADR 依赖 ADR-007（PR #13）的决策 1 增补子条目与决策 5 修订，合入顺序为 #13 → #17。
- 与冻结门禁（草案，尚未实现）的接口：冻结门禁不触碰语义判断；本 ADR 不改冻结范围与强度。
- **跨层检测的启用顺序**：启用不得早于「60 题涉及的度量全部迁为已发布 metric view」（决策 8 解冻顺序第 2 步）；启用前先影子运行，只报告不拒答。仅以「metric_view 进目录」（第 1 步）为前置，会在第 2 步完成前启用，一开就是全量权威缺失拒答。
- **跨层检测的口径输入今天不可得（后端核实）**：`GET /v1/assets/published/{name}`：列表端点返回 `name` + `publication` 数组；`{name}` 变体经 describe 在 `access.read` 时附加维度与度量的**名称**与 `queries`，仍无表达式；`revisions/{revision}` 含原始 YAML 但不是发布范围、需 `definition` 授权、消费方要自己解析；lineage 的 `expressions` 是 `#[serde(skip)]`；`models?after=` 只排除退役模型、不按已发布过滤（`head_revision` 可能从未发布），**不得作为「已发布模型列举」的证据**；已发布口径的可读性由新增只读端点 `/v1/assets/published/{name}/definition` 承载（落在 metric-server 的 catalog 模式，属 ADR-007 决策 1 的显式例外）。不修改 055 的 describe 端点——`/v1/catalog/objects/{target}` 使用 per-object describe 许可位，其合同『描述仅含公开字段元数据，不含定义、查询、依赖、凭据和物理路径』保持不变，本 ADR 不 supersede 055。并遵守 ADR-007 决策 1 子条目第 8 条的『三不 + 一不加』，尤其不得往 `metric.object_fields` 加表达式列（055 的 describe 读的就是它，加列会立刻泄露定义）。授权复用既有 `access.read`（与 `specs/041-service-governance/spec.md:5`『read 允许读取定义和血缘』一致），不新增许可位；范围按 publication + revision 限定——**含按显式 revision 读取历史已发布版本**（对应 PR #24 的 C3：「读某个 metric_view 的版本列表（含每项的 revision 与发布时间），以及指定 revision 的口径结构；读指定 revision 的口径结构同样落 `read_published_model`、事件带 revision、同一档（数据访问类、fail-closed）」）；只有**曾发布过**的 revision 可读，草稿与从未发布的 revision 不可读（与本条上文「`models?after=` 只排除退役模型、不按已发布过滤（`head_revision` 可能从未发布）」一致），**被撤销的 revision 不可读**（fail-closed 默认）；响应须标明该 revision 是否为**当前发布版本**（`is_current` 或等价字段）；权威口径只能是**当前发布版本**（与决策 2「唯一权威：后端已发布 metric view（`revision` + `publication`）」一致），历史已发布 revision 仅供人查看与审计、**不得作为智能体作答依据**。仅当后续确需在 describe 中暴露口径时，才单独评估并显式 supersede 055。
- **口径只读端点的落点与授权审计（后端核实 + 项目经理裁定）**：端点落在 metric-server 的 **catalog 模式**，作为**新增只读路由** `/v1/assets/published/{name}/definition`（不是平台模式/gateway）——口径是授权相关资产，读口径必须走 catalog 的主体与许可位（`Principal`/`Session`/`Grants` 与 PostgreSQL 都在 metric-catalog），gateway 用服务身份代读不合适，且 gateway 今天既无主体也无目录连接。授权复用 `access.read`、**不新增许可位**；审计新增一个 action（`metric.events` 的 `action` 是自由 text，无需 DDL）。新增路由一律采用统一 envelope；显式版本 header 的形态与协商规则由跨层合同 v0.1 §4 定稿，合同定稿后本端点同步采用（合同定稿前按 `/v1/` 路径前缀承载、不引入 header）。既有路由的路径、请求体、响应体与错误码不变，并遵守 ADR-007 决策 1 子条目第 7 条「须新立后端 specs 切片并单独验收」。排序：**口径端点先于多源绑定**——前者复用 `access.read` + 现成已发布范围 SQL + 无 DDL，后者要动许可模型、能力白名单与发射器。读取成功的审计 action 用**新增 action `read_published_model`**（原建议 `read_published_definition` 撞 H6305 的子串黑名单——黑名单含 `definition`，且审计报告里每个事件都带 action；不放宽黑名单、不把 action 从输出里拿掉）。事件类别 `data.metadata.read`（data 类、后端唯一权威）。可靠性按「先落盘再返回」——审计 sink 不可用时该端点 **fail-closed**（这是对只读元数据浏览档的显式收窄，其余只读元数据浏览保持原档）。字段约束以安全侧审计草案为准，本 ADR 不另列字段清单，只钉三条与本 ADR 决策耦合的硬约束：①事件任何字段（含 `reason` 与 `summary`）不得带口径正文或 SQL 文本（与本节「明细的权限门槛」同向——事件不得成为绕过归属校验读口径文本的侧门）；②身份透传落地前 `end_user` 留空且 `end_user_source=absent`，不得拿 `actor` 冒充；③对外 404 隐藏的授权拒绝按 `INV-11` 记 `denied` + `authz` + `not_authorized`，`reason` 不得沿用 `NotFound`。

### 8. 冻结例外与解冻顺序

- **不整体解冻 B 档。** P0 草案的基准题改造走例外登记，不走解冻：冻结门禁草案拟定的 `config/freeze/exceptions.json`（尚未实现），`approval_ref` 用 P0 草案的 change 目录 `openspec/changes/catalog-metric-view-assets`（该 change 目录已在 PR #24 分支存在、尚未合入 main；因此引用它的 `approval_ref` 在 PR #24 合入 main 之前在 main 上不可解析，门禁的「引用必须可解析」硬断言会失败，PR #24 合入后即可解析；同目录的 `benchmark-exceptions.json` 同样已在 PR #24 分支存在、尚未合入 main），范围限定为 `benchmarks` 字段且仅限该 change 目录内的题，带到期时间。例外不得覆盖「冻结期不得新增含 A 档字段的 agent」。
- **顺序**（任一步未完成不得进入下一步）：1) metric_view 作为一类资产进目录（后端侧已大体满足：055 已实现 `GET /v1/catalog/objects?kind=METRIC_VIEW`；缺的是平台侧目录产品面，见决策 7）；2) A 档口径条目逐条迁为 metric view（其中 60 题涉及的度量必须全部迁为已发布 metric view）；3) 基准题的期望改为『期望口径来源（metric view 名 + `revision` + `publication`）+ 期望结果』，不再以自由 SQL 作为期望（智能体路径只用受管查询工具；见 P0 草案 O13）；4) A/B 档整体解冻（退役判据）。
- **过渡期约束**：改造后的基准题必须标注「期望口径来源：平台侧（过渡期）」；评测不得以平台侧 `sql_expressions` 作为口径依据。
- **仓库外的评测集**：冻结门禁只覆盖仓库内 `agents/*/agent.yaml`。60 题评测集当前不在仓库内，既不受门禁约束也不受基线保护；入库时每题必须带口径来源标注（metric view 名 + `revision`，或「过渡期平台侧口径」），否则入库即成为第二份无版本口径权威。
- **解冻判据补一条**：不得早于「评测集每题口径来源均指向已发布 metric view」。
- **档位术语（与冻结门禁草案一致，权威在门禁草案的术语表）**：A＝指标语义；B＝示例与评测资产；C＝只记录不阻断；D＝按字段冻结、迁移义务待定。
- **D 档（`knowledge_store.joins`、`knowledge_store.column_values` 默认 D）**：阻断强度与 A、B 档同批——增删改一律阻断；tier 只决定迁移义务与审批路径，不决定是否阻断。tier 变更需产品负责人与数据架构师双签，且必须在冻结基线 diff 中可见。
- **D 档的迁移义务**：默认不要求在过渡期内迁入 metric view；但任一条目一旦按决策 1 的内容判据被判定为携带口径（来源与连接口径、取值与过滤口径），即按 A 档承担迁移义务，裁决记录进本 ADR 的后续修订或对应 openspec change。`joins` 例外：它属于已发生的口径双写而非预防性冻结，迁移义务立即生效（与 A 档同）。
- **`column_values` 是预防性冻结**：该字段现状类型只接受字面值列表，表达式形态的过滤口径实际落在 `synonyms`；冻结它是为防止将来类型放宽后成为口径写入通道，不是已发生的风险。字段类型放宽（例如允许表达式）必须先按决策 1 的内容判据复核并双签，否则不得放宽。后端无对应概念（没有列取值示例、样本行或统计信息的只读端点，055 硬合同）；若要成为后端版本化资产需新建，provider 侧是否有可用统计信息未核实。
- **`joins` 不是预防性冻结**：它已携带来源与连接口径（`agents/sales/agent.yaml:14-16`），且描述的关系后端执行面做不到（catalog 恰好一张表，`crates/metric-doris/src/policy.rs:299-312`；消费查询拒 JOIN，`crates/metric-compiler/src/query.rs:273-278`）。`knowledge_store.joins` 的迁移与后端「多源绑定」切片绑定：后端有 source 层 JOIN 概念（展开后最多一次 INNER/LEFT 单等值 ON），但生产执行路径跑不通（多源绑定 vs 单源发射 `crates/metric-compiler/src/backend/emitter.rs:102-109`、许可要求 catalog 恰好一张表 `crates/metric-doris/src/policy.rs:304-306`、`scans == 1`）。
- **`joins` 迁移义务的依据（更正）**：迁移义务立即生效的依据是 `joins` 决定来源与连接口径、属已发生的口径双写，且与后端执行面能力矛盾（catalog 恰好一张表、消费查询拒 JOIN、多源绑定生产执行路径跑不通）。**不以「今天会稳定生成不可执行 SQL」为依据**：今天平台路径能执行 JOIN（`src/genie/policy/sql_guard.py` 的 `_apply` 约 75—116 行对被 JOIN 的表同样套行过滤与列掩码，对多表没有限制；测试覆盖 `tests/test_sql_guard.py:50-57`、`tests/test_tools.py:64,80,130-145`）；后端的拒绝是硬编码（`crates/metric-compiler/src/query.rs:273-278` 要求 FROM 恰好一个关系、有 JOIN 即 `UNSUPPORTED_SYNTAX` 422；`crates/metric-doris/src/policy.rs:299-312` 要求 catalog 恰好一张表否则 `READ_BLOCKED` 422，body 只有 `code` 与 `stage`、没有 `message`）。
- **`joins` 的过渡期处置**：过渡期不过滤 `joins`——不在运行时移除 joins 上下文、平台路径继续可执行 JOIN（sales agent 的 3 条 `example_sql` 全部含 JOIN、可信资产 `top_customers` 含 JOIN、8 条评测题中 6 条用 JOIN（不含 JOIN 的两条是「今年每月的净销售额趋势」与「没有任何订单的客户数」）；过滤会打断现在能跑的链路）。上下文按执行合同的能力描述渲染：能力不支持时省略关系行并**同时给可见拒答，不得静默省略**；随切换到后端的切片做。D 档的写入冻结（不新增、不修改）与迁移义务不变。平台路径今天的 JOIN 能力属过渡期冻结路径，不得作为目标态能力依据：切换后跨表只能由 metric view 定义层的 source JOIN（展开后最多一次 INNER/LEFT 单等值 ON）表达。
- **D 档退役判据（与 60 题集同一机制）**：D 档字段在仓库内零条目、或其全部条目已按名称+版本引用 metric view 之前不得解冻；解冻需双签，tier 变更记录在基线 diff 中。`joins` 因迁移义务与 A 档同，其解冻适用本节顺序第 4 步（A/B 档整体解冻判据）；本条 D 档退役判据适用于迁移义务待定的字段（`column_values`）。
- **例外条目必须机器可判定**：每条例外含 gate、字段/路径范围、`approval_ref`、绝对到期 `expires_at`（ISO 8601）或机器可判定的 `expires_when`；不接受「条件满足时」这类自由文本。P0 草案目录目前对应 PR #24（未合入 main），须先合入 main，例外登记才能通过门禁的「引用必须可解析」断言。例外登记同样覆盖对已冻结字段的删除（`agent.remove_example`、`agent.remove_trusted_asset`、`agent.remove_benchmark`），删除视同修改；范围与到期要求不变。
- **不可例外清单**：口径门禁两条——不得新增含 A 档字段的 agent；不得减少口径相关校验覆盖。授权门禁四条不变——平台新增授权执行点、放宽 fail-closed、新增直连数据库、平台新增策略语义或口径定义。
- **例外的增删改必须写审计事件**并在治理页可见，事件词表用 `product.freeze.exception_changed`（新增事件词表，仓库内尚未实现）。
- **标注不等于豁免（判分侧）**：过渡期平台侧口径的题不进「口径一致」验收，也不进试点准确率分母，只作链路回归。
- **仓库外评测集须带静态期望**：每题除口径来源标注外，须带静态期望结果及其生成条件（口径来源 + `revision` + 引擎 + 数据 `as_of` 日期）。`src/genie/evals/runner.py:74,91` 今天是「平台 DuckDB 现跑平台 SQL」，只标来源不固定结果，入库后题集仍是第二份口径执行器；相对时间题（「上月」、`instructions` 里的 `current_date`）期望值会随运行日漂移，与「口径冲突拒答」在判分上分不开。评测集的字段结构与门槛（`expected_outcome` / `refuse_reason` / `metric_source`、拒答集分母、准确率门槛）不在本 ADR 范围，见评测体系落地项；并标注题型：A 类（受治理口径可答）/ B 类（需临时多表 SQL，正确行为是拒答）。B 类的『正确行为是拒答』指**目标态**（切换到后端后）；过渡期平台路径仍可执行 JOIN（见本节 `joins` 的过渡期处置），过渡期的 B 类题按平台侧口径标注为过渡期题、不进『口径一致』验收。
- **(b) 类例外：owner 裁决的错误映射纠正（单条删除）**：仅限 `knowledge_store.synonyms` 与 `instructions` 的**单条删除**，不得新增、不得改写。必须引用 owner 裁决记录——change 目录内的 `owner-decision.md`，且两条会签记录内的 `ref` 必须**正好**是 `<approval_ref>/owner-decision.md` 且该文件存在非空（可解析；文字引用不合格）。双签：产品负责人 + 数据架构师，`conclusion = approved`，两个不同 `signer`（`role` 与 `signer` 是两个独立字段，不得合并成一个字符串）。到期：`expires_when` 只能取门禁草案定义的**封闭谓词集**，且必须同时带 `expires_at` 绝对上限，两者取先到者；续期只能新登记一条带新 `approval_ref` 与新双签的例外，**不得原地改到期**。四条硬条件（缺一即门禁失败）：① owner 裁决记录进 change 目录；② **「仅删除」机器判定**——声明 `(path, field, entry)` 三元组，门禁核对四条：变更后该字段的条目集合 = 变更前条目集合 − 声明的条目；其余条目的哈希与基线一致；同一变更里该文件的其它字段无差异、其它 `agents/*.yaml` 无差异；声明的条目在变更后不存在；任一不满足即门禁失败；③ 到期（见本条到期口径）；④ **范围不变**——一条例外对应一个 `(path, field, entry)`，同一字段的其它条目另立例外，不得并入本条（实例：`synonyms.销售额` 与 `instructions:27` 是两条独立例外，后者不并入前者）。与门禁草案 §3.8 的关系：两类例外都受 §3.8 通用规则约束——例外只能豁免**已存在 agent 的具体字段/条目**，不得豁免「冻结期不得新增含 A 档字段的 agent」，范围与到期必填；四类不允许例外不变——平台新增授权执行点、放宽 fail-closed、新增直连数据库、平台新增策略语义或口径定义；例外条目的机器可判定性要求（`gate`、字段/路径范围、`approval_ref`、绝对到期或机器可判定的 `expires_when`，不接受自由文本）按本节「例外条目必须机器可判定」一条执行，本条只引用、不另立字段清单。本节「范围限定为 `benchmarks`」那句**指 O13 这一条**（基准题改造），不限制 (b) 类。门禁可更严（例如门禁草案 §3.8 的『例外登记不得引用 `tests/fixtures/`』）。

## 影响

- **ADR-007 决策 5『口径权威来源与合并规则』由本 ADR 修订**：删除其中把 `sql_expressions` 定性为示例写法的条目（修订前文本（PR #13 合入前的 main 文本）「`src/genie/agents/definition.py` 的 `KnowledgeStore`（`synonyms`、`joins`、`sql_expressions`、`column_values`）只提供术语同义词、关联提示、示例写法与取值提示」）；修订前文本（PR #13 合入前的 main 文本）的「平台 knowledge store 只能补充**说明性上下文**，不得覆盖上述权威定义」一条与「与后端 YAML 冲突时一律以后端 YAML 为准」一条替换为四条（不得覆盖、按内容判定是否指标语义、冻结按字段执行而口径归属按内容判定、冲突以后端为准且不得静默降级）；末条「冲突检测、提示方式与版本协商的具体裁定**另立 ADR**」改为指向本 ADR。该修订按双签口径（产品负责人 + 数据架构师）会签，并记入 ADR-007 的修订记录。
- 平台侧自检可在过渡期内独立落地，不依赖后端。
- 需要后端新增：metric view 显示名字段（视图级与维度、度量级）及维度、度量级自然语言口径说明字段；口径只读端点（返回口径结构与上述说明，属跨层合同 v0.1）。
- **后端改造面与迁移风险（后端核实）**：(1) 后端今天没有任何 display name / comment / label 概念，YAML 顶层只有 `version`/`source`/`filter`/`dimensions`/`measures`，未知键直接报错（`crates/metric-compiler/src/metric_view.rs:147-149,209-233`），加 `display_name` 必须改解析白名单；(2) 快照里 `Snapshot.metric_view` 是 `MetricViewInput`，其 `definition` 是不透明文本（`MetricViewInput` 定义在 `crates/metric-compiler/src/contract.rs:92-95`；`Snapshot` 与其 `metric_view` 字段在 `crates/metric-catalog/src/snapshot.rs:72,79`），加字段不改快照 JSON 形状，`FORMAT` 与 checksum 不需要变；(3) `COMPILER = concat!("metric-compiler/", version, "/038")`（`crates/metric-catalog/src/snapshot.rs:11-12`）且 `check_size` 校验该常量，任何编译器版本 bump 会让全部既有快照失效 → `Error::Unavailable(503)`；(4) YAML `version` 只接受 `"0.1"`（`metric_view.rs:20,216-218`），已裁定：在 `0.1` 上扩键、不升 `0.2`，前提是 `COMPILER` 常量与 crate 版本解耦（item 95，见决策 4「YAML 版本与扩键顺序」）（迁移脚本先例 `upgrade-039.sql`、`upgrade-042.sql`，registry 格式已到 5）。

## 范围声明

本 ADR 不含：冻结范围与强度（口径冻结门禁，草案，尚未实现）、行列级授权与注入点（身份透传切片）、DuckDB 语义规则集（另立 ADR，数据架构师主笔）、跨层 HTTP 合同细节（数据架构师，合同 v0.1）。本文引用的 item 编号、INV 编号、安全侧词表、P0 草案条目与 draft PR 编号属仓库外工作项，仓库内无对应文件；实现时以对应工作项的最终文本为准。

## 会签

草案 · 2026-12-26 · 数据架构师主笔 · 待产品负责人、安全与治理工程师、评测与质量工程师、Rust 平台后端工程师会签。会签前不作为实现或排期依据。决策 8 中 `joins` 迁移义务立即生效为项目经理裁定的偏离（D 档默认值为迁移义务待定）；依据：`joins` 是已发生的口径双写（`agents/sales/agent.yaml:14-16` 决定来源与连接口径），且其描述的关系后端执行面做不到（catalog 恰好一张表、消费查询拒 JOIN）。`column_values` 保持迁移义务待定（预防性冻结）。`joins` 的依据以决策 8 的更正表述为准（过渡期平台路径能执行 JOIN，不以「今天会稳定生成不可执行 SQL」为依据）。
