# ADR-010 DuckDB 语义规则集（先行裁定）

草案 · 2026-12-27 · 数据架构师主笔 · 待产品负责人、Rust 平台后端工程师、评测与质量工程师会签

## 背景

平台今天在 DuckDB 上直接执行评测与资产的 SQL，不调用 Rust 后端（`src/genie/evals/runner.py:91` 直接执行期望 SQL，`src/genie/backends/duckdb_backend.py:29-58` 为平台执行器）。后端没有 DuckDB emitter：`crates/metric-compiler/src/backend/mod.rs:16-21` 的 `Engine` 只有 Doris、Druid、PrestoDb，唯一 SQL emitter 是 `DorisCandidate`（`crates/metric-compiler/src/backend/emitter.rs:14-21`，表达式在 `crates/metric-compiler/src/backend/emitter/expression.rs`）。metric-duckdb（item 21）尚未开工。

语义规则必须先于实现定下来：执行面一旦从平台 DuckDB 切到后端，同一题的行为可能改变，而评测基线与资产期望值都建立在当前行为上。相对时间与缺失月份两件事在评测侧已经构成阻塞（可验 A 级题为 0），因此本 ADR 只对这两件先行裁定；其余语义规则待跨层合同 v0.1 定稿后补全。

## 决策

### 1. 缺月不补行（与引擎无关的语义规则）

时间分桶聚合中，区间内完全无数据的桶**不出现**在结果里：不补 0、不补 NULL。

- 该规则与后端既有规格同向：`specs/033-period-to-date/spec.md:7`「缺日不补零」、`specs/034-rolling-window/spec.md:7`「缺日不补行」。本条把同一语义从日粒度扩到月粒度。
- 依据：B6（`agents/sales/agent.yaml:104-110`）的 `expected_sql` 只有 `date_trunc` + `GROUP BY 1`，没有任何补行构造；平台全仓零补行逻辑；后端定义层与消费层没有 spine/fill 算子（`crates/metric-compiler/src/planner/` 仅 `calendar/closing/fixed/period/rolling/to_date`）。
- 本条是**语义规则**，不是「当前 SQL 恰好如此」：任何执行面都必须产出同一结果。

### 2. 相对时间必须钉 as_of

评测与资产条目里使用相对时间（`current_date`、相对区间、自然月/自然年边界）的题，必须显式绑定数据锚点 `as_of`；未钉 `as_of` 的题不得作为可复现基线。

- 依据：4 条相对时间条目——example_sql#1 `agents/sales/agent.yaml:33-40`、B1 `agents/sales/agent.yaml:70-77`、B4 `agents/sales/agent.yaml:92-98`、B6 `agents/sales/agent.yaml:104-110`。
- B4 的期望值随运行日每天变化；B1、B4、B6 在数据过期后变空或 NULL。
- 平台运行时（`src/`、`crates/`）除 seed 锚点（`src/genie/backends/seed.py`、`src/genie/cli.py`、`src/genie/backends/digest.py`）外 `as_of` 零命中，评测侧 `src/genie/evals/` 仍零命中，评测只记 `started_at` / `finished_at`（`src/genie/evals/service.py:57,98,160`）。
- 后端没有表达式级当前日期（`crates/` 内 `current_date` / `now()` 只命中计时用的 `Instant::now()`）。**as_of 必须由平台或合同侧传入，不指望后端计算。**
- **适用范围不止评测与资产条目**：工作台样例与演示路径同样不得保留「钉死数据锚点 + 查询内 `CURRENT_DATE`」的组合——要么相对数据末端（如 `MAX(order_date)`），要么钉 `as_of`。依据：seed 锚点显式化（PR #22，合并提交 `dcda29e`）把测试与 e2e 钉在 `DEMO_AS_OF = 2026-12-24` 后，`src/genie/workspace/seed.py:104-112` 的样例 `sample-recent-orders` 在 PR #22 合入前为 `WHERE order_date >= CURRENT_DATE - INTERVAL 30 DAY`，自 2027-01-24 起返回 0 行，断言 `row_count > 0` 的用例确定性失败；PR #22 合入时已改为相对数据末端 `(SELECT MAX(order_date) FROM sales.orders) - INTERVAL 30 DAY`。PR #22 已消除该组合（改为相对数据末端）；本条保留为约束：新增样例与演示路径不得再引入该组合。
- **验收要求**：钉 `as_of` 的实现若只覆盖提示词与期望 SQL、不改写模型提交的 SQL，则必须能**检出模型提交 SQL 中的当前日期函数**——静态检测（用 sqlglot 解析执行前最后一版 SQL，即 guard 重写之后、交给 backend 的那一版；覆盖 `CURRENT_DATE`、`now()`、`today()`、`CURRENT_TIMESTAMP` 及与相对区间组合的写法；命中即标记并单列，该题本轮视为未钉住；解析失败按未钉住处理并单列，不静默通过；期望 SQL 同样扫描）或等效手段，不改写 SQL、不改判分。依据：漂移探针两遍在同一运行日执行时，引擎侧当前日期两遍相同，探针比不出模型 SQL 里的当前日期函数——它只覆盖注入的「今天」这条路径。不在权限边界（SQL guard）内做日期改写：guard 承担表级重写与行数上限，是授权路径，语义改写混入后「谁改写了 SQL」不可审计。执行级的证明（探针专用的第二条执行路径）属可选后续，不作为本 ADR 的验收要求。本 ADR 不指定实现方式。

### 3. 分环境钉 as_of

评测与 e2e 钉 `as_of`（可复现是试点门槛的硬要求）；`genie seed` 默认仍用今天，演示数据保持新鲜。

已落地部分（item 64，已合入 `origin/main`，PR #22，合并提交 `dcda29e`）：

- 环境变量 `GENIE_SEED_AS_OF`：`src/genie/backends/seed.py:14` 定义，`:42` 读取，`:45-48` 解析与非法值拒绝；只在 `resolve_as_of`（`:33-48`）内读取，无其他读取点。解析统一走 `parse_as_of`（`src/genie/backends/seed.py:20`，用 `strptime` 严格解析 `YYYY-MM-DD`，因为 `date.fromisoformat` 在 Python 3.11+ 接受 `20261224`、`2026-W52-4` 这类写法，与错误消息矛盾），调用点为 `src/genie/backends/seed.py:46`（环境变量路径）与 `src/genie/cli.py:198`（`--as-of` 路径）。
- `genie seed --as-of`：`src/genie/cli.py:189-193` 定义参数，`:198` 消费，`:202-203` 落库并回显锚点。
- 测试与 e2e 钉 `2026-12-24`：常量 `DEMO_AS_OF`（`src/genie/backends/seed.py:17`）钉住该日期，钉点为 `tests/conftest.py:20`、`tests/e2e/serve.py:51`、`tests/test_backend.py:11`、`tests/test_semantic.py:14`、`tests/test_session_startup.py:34` 与 `tests/test_snapshot_digest.py`；字面量 `2026-12-24` 出现在 `tests/test_cli.py:54,56`，`:61` 为 `date(2026, 12, 24)` 构造。
- CLI 不传时回退今天：`src/genie/backends/seed.py:40-44`（优先级为显式参数 > 环境变量 > `date.today()`），`seed_demo_db` 在 `:58` 统一走该解析。

尚未落地部分：评测（`src/genie/evals/`）未钉也未记录 `as_of`，属决策 2 的评测侧要求，见「影响」。

### 4. 引擎无关性与 metric-duckdb 的验收要求

- 跨引擎一致性把 `DATE_TRUNC` 标为 Divergent（`crates/metric-interop/src/rules.rs:72-74`，理由是「结果类型与时区不同」）。
- Doris emitter 的参数顺序是（值, 粒度）（`crates/metric-compiler/src/backend/emitter/expression.rs:156-163`），与 DuckDB 的（粒度, 值）相反。

因此：

- 决策 1 与决策 2 必须以**与引擎无关的语义**表述，不得写成某个引擎的 SQL 形态或参数顺序。
- metric-duckdb 落地时**月边界与时区必须显式钉**，并纳入验收清单；否则同一题在两个执行面的期望不可移植。
- 本 ADR 不指定实现方式。

### 5. 金额列精度与舍入（与引擎无关的语义规则）

- 金额列（源列）用 `decimal(18,2)`；**不做来源侧 CAST**。理由：金额的求和与比较必须精确到分；浮点求和的结果依赖求和顺序（实测 B1 的期望值为 `16379.149999999998`），把精度交给源列类型而不是运行时转换，才能让不同执行面给出同一结果。
- 本条是**与引擎无关的语义规则**：任何执行面（平台 DuckDB、Doris、DataFusion）都必须按 `decimal(18,2)` 语义处理金额列，不得用浮点近似替代。
- 与评测的关系：判分容差仍保留（用于吸收跨执行面的表示差异），但「求和顺序导致末位差异」在 decimal 下不再出现；容差不得用于掩盖精度语义差异。
- 与目录字段位的关系：metric view 详情里的「格式」字段位只承载呈现格式（千分位、百分比显示），**不含精度与舍入**；精度与舍入以本条为准。
- **平台侧过渡期偏离**：平台演示数据与评测快照的金额列**暂为 DOUBLE**（`src/genie/backends/seed.py:78`：`amount DOUBLE, discount DOUBLE`）。
- 这属**过渡期偏离**：平台演示数据是 ADR-007 决策 4 的过渡期冻结路径；**平台侧 seed DDL 暂不改**。
- **后端 metric view 侧按 `decimal(18,2)` 落地**，决策 5 的要求不变。
- 平台侧若将来改 seed DDL，必须按 PR #26 评测集规格（`docs/agent/evals/eval-set-spec.md`）的规则处理：逻辑摘要变化 → `digest_algo` 升版 + 全部题重算并 diff，**不得静默更新**（§4.2 数据快照钉住；`digest_algo` 升版见 §2 的 `data_snapshot` 字段说明；§7 记录 `digest_algo` 定义以 main 的 `src/genie/backends/digest.py` 为准）。
- DOUBLE 求和的末位差异属表示差异（判分容差可吸收）；decimal 与 double 之间的语义差异不可用容差掩盖。
- **后端无法表示平台侧类型**（本条要写的不是「同一列在两处类型不同」）：平台 `amount` / `discount` 是 DOUBLE（`src/genie/backends/seed.py:78`），后端类型标签白名单只接受 `utf8` / `int64` / `boolean` / `date` / `timestamp` / `decimal(p,s)`（`crates/metric-compiler/src/sql.rs:54-70`），`DOUBLE` / `FLOAT` / `REAL` / `DOUBLE PRECISION` 一律 422 `UNSUPPORTED_TYPE`（`crates/metric-compiler/src/definition.rs:149-156`、`crates/metric-compiler/src/lib.rs:66`、`crates/metric-api/src/lib.rs:153-157`）。
- **不对称**：决策 5 只记录了平台侧的过渡期偏离（DOUBLE、seed DDL 暂不改）；后端**没有**「过渡期接受 DOUBLE」的机制——平台侧是偏离，后端侧是硬拒绝。
- **链路现状**：后端今天**没有** `sales.orders` 源（`crates/` 下命中全在测试与夹具），且后端源表物理位置被策略写死为 `internal.readonly_lab.<table>`（`crates/metric-doris/src/registered.rs:76-79`）、与平台 DuckDB 不是同一个库；因此这条链路今天尚未发生，一旦平台把该表交给后端，编译期即 422。
- **交接前置条件（数据架构师裁定）**：① 平台把该表交给后端之前，其源列类型必须已是 `decimal(18,2)`，否则该表不得交给后端；平台侧偏离期间该表**不交给后端**，真正交接前必须先改源列类型，并按 PR #26 评测集规格处理——逻辑摘要变化 → `digest_algo` 升版 + 全部题重算并 diff，**不得静默更新**（§4.2「数据快照钉住」`:181`，`:189` 写「快照或数据变更 → 全部题重算并 diff，diff 非空须逐题裁决，不静默更新」；「摘要算法变更 → `digest_algo` 升版，全部题重算并 diff」在 §2 `:94`；§7 `:277` 写 `digest_algo` 定义以 main 的 `src/genie/backends/digest.py` 为准）。② **不得把平台 DOUBLE 列直接登记为后端源**（那会在编译期 422）。
- **路径结论**：后端侧取得 decimal 的路径 = **源列类型本身，不新增 CAST 语法**。source SQL 侧 CAST（`crates/metric-compiler/src/sql_source.rs:443-450` 只接受输入列投影；`crates/metric-compiler/src/sql.rs:697-709` 只认标识符）与度量表达式内 CAST（`crates/metric-compiler/src/definition/scalar.rs:66-148`，`:147` 兜底拒绝）今天都被语法层拒绝，且会把精度语义写进口径文本/血缘文本、机器判不出「精度语义变了」；因此推荐改源 DDL 列类型。本条**取代**「按优先级 (a) 源 DDL > (b) source SQL CAST > (c) 度量表达式 CAST」的写法——(b)(c) 已被语法层排除，不再是可选项。

## 影响

- **评测侧（item 35）**：相对时间题钉 `as_of`、评测记录 `as_of`。判分 `sorted(map(repr, rows))` 全等且无浮点容差（`src/genie/evals/runner.py:55-59`），需加浮点容差与归一规则，否则求和顺序不同即假失败。
- **B6 处置**：口径待裁决已解除（期望即「缺失月份不出现」），但在评测钉住并记录 `as_of` 之前**基线不可复现**，不进 A∪B 45 题分母。
- **后端侧（item 21）**：metric-duckdb 验收清单增加「月边界与时区显式钉」。
- **后端侧（毛销售额切片）**：金额列须为 `decimal(18,2)`；现有度量语法 `sum`／`avg`／`min`／`max` 只接受 int64 或 Decimal（`crates/metric-compiler/src/definition.rs:219-249`），与本条同向，聚合是否接受 DOUBLE 列属该切片范围。
- **后端侧（decimal 落地附加条件 1）**：source version 加一，否则同 version 换合同 409 `CONFLICT`（`crates/metric-catalog/src/store.rs:108-131`）。
- **后端侧（decimal 落地附加条件 2）**：新增接受 decimal 的登记许可策略；现行 `bigint_v1` 要求每列 `native_type=bigint` 且 `mapped=int64` 且无 `precision`/`scale`，否则受管服务启动失败（`crates/metric-doris/src/registered.rs:11,73,91-94`，绑定入口 `crates/metric-doris/src/policy.rs:122-123`，启动路径 `crates/metric-server/src/binding.rs:208-215`）。
- **后端侧（decimal 落地附加条件 3）**：同名模型发布若合同变更（列类型变化属 `contract_changed`）会被 422 `BREAKING_CHANGE` 硬挡，approve 不接受 reviewed 放行（`crates/metric-catalog/src/change.rs:52,63-66,127-129` → `crates/metric-api/src/catalog.rs:114`）；需新模型名，或接受旧 revision 停在旧类型。
- **后端侧（decimal 落地附加条件 4）**：重绑加重发布，且已发布 revision 在重绑前执行期会持续 422 `POLICY_BLOCKED`（`crates/metric-doris/src/policy.rs:262-263,364`、`crates/metric-doris/src/registered.rs:133-138` → `crates/metric-api/src/catalog/managed.rs:154` → `crates/metric-api/src/catalog.rs:112`）。
- **源表 DDL 的执行责任人待 owner 指定（生产动作）**。

## 范围声明

本 ADR 含先行裁定的三项（缺月不补行、相对时间钉 as_of、金额列精度与舍入）与其引擎无关性要求。金额列精度与舍入已由决策 5 裁定；度量聚合、NULL 语义、时区基准等其余语义规则**待跨层合同 v0.1 定稿后补全**，不在本 ADR 范围。

本文引用的 item 编号属仓库外工作项，仓库内无对应文件。

## 会签

会签人待补。本 ADR 未会签前不作为实现或排期依据。
