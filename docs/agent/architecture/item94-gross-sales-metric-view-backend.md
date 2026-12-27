# 毛销售额纳入后端 metric view：只读评估报告

- 评估性质：只读。未修改仓库任何文件、未提交、未推送、未建分支、未评论 PR。
- 报告路径：`/tmp/rust2-gross-sales-metric-view.md`（仓库之外）。

## 0. 基线、偏差与取证方法

### 0.1 基线事实（已核实）

- 任务给定基线为 `origin/main = fb243e9`（含 PR #7 的 5412fa8）。执行 `git fetch origin` 后，`origin/main` **已经前进**到 `2bdd2ba`（`Merge pull request #18 from jimmylu/jimmylu/item23-ignore-registry-determinism`）。
- `git merge-base --is-ancestor fb243e9 origin/main` 成立：`fb243e9` 是 `2bdd2ba` 的祖先。
- `git diff --stat fb243e9 origin/main` 只触及 10 个文件：`.github/workflows/ignored-tests.yml`、`docs/engineering/ignored-tests.md`、`scripts/check_ignored_tests.py`、`scripts/test_check_ignored_tests.py`、`specs/ignored-tests.toml`、`web/src/features/agents/__tests__/builder.test.tsx`、`web/src/features/governance/__tests__/policy.test.tsx`、`web/src/test/api-stub.ts`、`web/src/test/setup.ts`、`web/vite.config.ts`。**`crates/` 与 `specs/<切片>` 零改动**，因此本报告所有 `crates/`、`specs/` 行号对 `fb243e9` 与 `2bdd2ba` 同时成立。
- 本地 `main` 确为陈旧检出：`git rev-parse main` = `30d3dd7`（`Merge pull request #6 from jimmylu/chore-claude-md-and-gitignore`），缺 `crates/` 与 `specs/`；本报告**未**以它为据。
- 本地工作区分支 `jimmylu/research-gross-sales` 的 HEAD = `2bdd2ba`，`git status --porcelain` 为空（0 行）。
- 取证方式：全部用 `git show origin/main:<path> | cat -n` 与 `git grep -n ... origin/main -- <路径>`，行号即 `origin/main` 树上的行号。

### 0.2 两份被引用文档不在 origin/main 上（已核实）

- **ADR-009**：`git ls-tree -r --name-only origin/main -- docs/decisions` 只有 `001`—`007`。ADR-009 存在于分支 `origin/jimmylu/docs-adr-009-conflict-detection`（HEAD `5ff4f9f`），文件 `docs/decisions/009-conflict-detection-and-version-negotiation.md`，状态自述为「草案 · 2026-12-26 · 待会签 · 会签前不作为实现或排期依据」（该文件 `:3`、`:81`、`:121`）。本报告引用它时一律标注分支与行号。
- **item 21 报告**：存在于分支 `origin/jimmylu/research-metric-view-readonly`（HEAD `a9697ad`），文件 `docs/agent/architecture/item21-multisource-and-definition-endpoint.md`（1241 行）。其 `:3-6` 自述调研基线为另一工作区（`terrapin`，HEAD `fb243e9`），并声明「所有 file:line 均在本工作区核实」。本报告引用时标注分支与行号。

### 0.3 本报告的「未核实」约定

只写 `origin/main`（或上述两分支）上能逐行核到的事实；无法核到的一律写「未核实」，不推测。

---

## 1. 度量表达式：`SUM(sales.orders.amount)` 是否有种子/示例数据支撑

### 1.1 `sales.orders` 的列与类型（平台侧 DuckDB 种子，已核实）

`src/genie/backends/seed.py`（`origin/main`）：

- `:37-41` 建表：`CREATE TABLE sales.orders (id INTEGER, customer_id INTEGER, product_id INTEGER, amount DOUBLE, discount DOUBLE, order_date DATE)`。
- `:48` 表注释：`COMMENT ON TABLE sales.orders IS '订单明细，一行一笔订单'`。
- `:49` 列注释：`sales.orders.amount` = 「订单金额（元）」。
- `:50` 列注释：`sales.orders.discount` = 「折扣金额（元）」。
- `:51` 列注释：`sales.orders.order_date` = 「下单日期」。
- `:66-73` 数据生成：800 行；`amount = round(product.unit_price * quantity, 2)`（`:70`），`discount = round(amount * rng.choice([0, 0, 0.05, 0.1]), 2)`（`:71`），`day = today - timedelta(days=rng.randint(0, 179))`（`:72`）。
- `:74-76` 三张表 `executemany` 写入。

**结论（列与口径）**：

- `amount` 是**折扣前**金额（`discount` 由 `amount` 乘折扣率派生），因此 `SUM(sales.orders.amount)` 在种子语义上就是「毛销售额（折扣前）」，有种子数据支撑。
- **不存在退款列**：`sales.orders` 只有 6 列（`id`/`customer_id`/`product_id`/`amount`/`discount`/`order_date`），全仓 `git grep -n -i refund origin/main` 的命中只在后端测试资产（`crates/metric-cli/tests/fixtures/commerce_metrics.json`、`crates/metric-doris/src/models/*`、`crates/test-support/oracle/business.rs`、`crates/metric-interop/tests/fixtures/unity/v11_measure_reference.yaml`），**没有一条落在 `sales.*` 或平台种子上**。故「毛销售额是否扣退款」在 `sales.orders` 上无退款列可扣。
- **不存在 net 相关列**：`sales.orders` 无 `net*` 列；「净」在平台侧是表达式而非列（见 1.2）。

### 1.2 平台侧现有「净销售额」定义（已核实）

`agents/sales/agent.yaml`（`origin/main`）：

- `:13` `knowledge_store.synonyms.销售额: 净销售额，即 sales.orders.amount - sales.orders.discount`（本次冻结例外要删的那一行）。
- `:18` `knowledge_store.sql_expressions.净销售额: SUM(sales.orders.amount - sales.orders.discount)`。
- `:20` `客单价: SUM(sales.orders.amount - sales.orders.discount) / COUNT(DISTINCT sales.orders.customer_id)`。
- `:27` `instructions`：「金额一律指净销售额（amount - discount），不要用 amount 直接求和。」
- `:35`、`:49`、`:62`、`:72`、`:86`、`:94`、`:106` 共 7 处 `example_sql`/可信资产用 `SUM(o.amount - o.discount) AS net_sales`；`:113` 另有 `SUM(o.discount) AS total_discount`。

`src/genie/workspace/seed.py` 的示例看板/查询（`:44`、`:52`、`:69`、`:79`、`:89`、`:108`、`:116`）用的是 `SUM(o.amount)`（未扣折扣），与 `agents/sales/agent.yaml` 的净口径**不同源**——即平台内部今天已经同时存在「`SUM(amount)`」与「`SUM(amount - discount)`」两种写法。

### 1.3 后端是否已有「净销售额」或类似度量（已核实）

- 后端**没有** `sales.orders` 的任何模型或已发布 revision：`git grep -n 'sales.orders' origin/main -- crates` 的命中只有 `crates/metric-catalog/src/tests/domain.rs:155-170`（用 `sales.orders` 作**表名解析**的单元测试字符串，与度量无关）；`crates/` 下 `sales` 的其余命中都是 `source: sales` 这类单表测试 fixture（`crates/metric-api/src/lib.rs:37-38`、`crates/metric-api/tests/compile.rs:12`、`crates/metric-catalog/src/tests.rs:96` 等）。
- 后端**测试资产**里有 `net_sales` 与 `gross`/`net` 度量，但都不是 `sales.orders`：
  - `crates/metric-cli/tests/fixtures/commerce_metrics.json:6` 与 `crates/metric-doris/src/models/commerce_metrics.json:6`（同一份定义）：`source: order_lines`、`filter: paid = 1`，`net_sales: MEASURE(gmv) - COALESCE(SUM(discount), 0) - COALESCE(SUM(refund), 0)`；同文件 `:18`/`:19` 声明 `discount decimal(12,2) nullable`、`refund decimal(12,2) nullable`。这是**测试 fixture**，不是已发布模型。
  - `crates/metric-cli/tests/fixtures/decimal_arithmetic.json:6`：`gross: SUM(amount * quantity)`、`net: SUM(quantity * amount - 0.01)`（`source: SELECT amount, quantity FROM payments`），同样是 fixture。
  - `crates/test-support/oracle/business.rs:19-44` 的 `order_lines()` 内存批次含 `discount`（`:32`）与 `refund`（`:33-37`）两列——后端示例数据里有退款列，`sales.orders` 没有。
- `git grep -n '毛销售额' origin/main` = **零命中**；`git grep -n -i 'gross_sales\|gross sales' origin/main` = **零命中**。

**结论**：

1. `SUM(sales.orders.amount)` 有平台侧种子支撑，且种子语义（`amount` 折扣前、无退款列）支持把它定义为「毛销售额」。
2. 后端今天**没有** `sales.orders` 的 metric view，也**没有**任何已发布的「净销售额」；后端的 `net_sales` 只存在于 `order_lines` 测试 fixture。两者并存**不会**在定义层冲突（后端无既有 `sales` 模型可冲突），但需要先新建模型；命名上必须用 ASCII 标识符（见 2.3）。
3. **风险（已核实）**：`amount`/`discount` 在种子里是 `DOUBLE`，而后端 catalog 列类型标签只接受 `utf8`/`int64`/`boolean`/`date`/`timestamp`/`decimal(p,s)`（`crates/metric-compiler/src/sql.rs:54-69`），`DOUBLE` 会走 `crates/metric-compiler/src/definition.rs:149-156` 的 `ErrorCode::UnsupportedType`。把 `sales.orders` 登记为后端来源前必须决定金额列的类型表达（`decimal(p,s)` 或来源侧 CAST）——**该决策未核实**（仓库内无 `sales.orders` 的后端 catalog 登记先例）。
4. **执行面前提（已核实）**：后端 Doris 许可要求 catalog **恰好一张表**（`crates/metric-doris/src/policy.rs:304-306`），消费查询拒绝 JOIN（`crates/metric-compiler/src/query.rs:273-278`）。只做「毛销售额 = SUM(sales.orders.amount)」是单源、单表，可行；`agents/sales/agent.yaml:15-16` 的 `customers`/`products` 关联在今天的后端执行面跑不通（与 ADR-009 分支文本 `:98`、item 21 分支文本 `:53-66` 的结论一致）。

---

## 2. 定义层字段落点：一个度量今天能带哪些字段

### 2.1 YAML 定义体的解析白名单（已核实）

`crates/metric-compiler/src/metric_view.rs`（`origin/main`）是定义体 YAML 的**唯一**解析器（模块私有，`parse` 为 `pub(crate)`，`:266`）：

- `:20` `const VERSION: &str = "0.1";`
- `:17` `MAX_DEFINITION_BYTES = 64 * 1024`；`:19` `MAX_ITEMS = 32`（维度、度量各自上限）。
- `:23-26` `pub(crate) struct NamedExpr { pub name: String, pub expr: String }` —— **维度与度量的全部字段就是 `name` 与 `expr`**。
- `:29-34` `pub(crate) struct MetricView { source, filter: Option<String>, dimensions: Vec<NamedExpr>, measures: Vec<NamedExpr> }` —— 视图级只有 `source`/`filter`（外加 `version` 只做校验、不入结构）。
- `:209` 根键白名单：`let fields = ["version", "source", "filter", "dimensions", "measures"];`
- `:184` 条目键白名单：`self.key(&item_path, &["name", "expr"], &mut seen)`。
- `:147-149` 未知键直接拒绝：`if !allowed.contains(&key.as_str()) { return Err(invalid(&key_path, format!("未知字段{key}"))); }`；`:150-152` 重复键同样拒绝。
- `:192-194` 缺 `name` 或 `expr` 即 `缺少name或expr`；`:185` 值必须是标量文本（`required_text`）。
- `:232-234` `measures` 至少一个。

### 2.2 逐项核实：表达式 / 显示名 / 口径说明 / 单位 / 格式

| 字段 | 度量级是否存在 | 视图级是否存在 | 依据（`origin/main`） |
|---|---|---|---|
| 表达式 `expr` | **有** | — | `metric_view.rs:23-26`、`:184-190` |
| 名称 `name`（ASCII 标识符） | **有** | `metric_view.name` 在请求体里 | `metric_view.rs:24`；`crates/metric-compiler/src/contract.rs:92-95` |
| 显示名（`display_name` / `title` / `labels`） | **无** | **无** | 键白名单 `:184`、`:209` 不含；`:147-149` 会以「未知字段」拒绝 |
| 口径说明（`description` / `comment`） | **无** | **无** | 同上；且 `crates/metric-compiler/tests/semantic_compile.rs:1548-1553` **明确断言** `comment` 被拒（路径 `/metric_view/definition/measures/1/comment`） |
| 单位（`unit`） | **无** | **无** | 全仓 `crates/` 无定义层 `unit` 字段（`crates/metric-catalog/src/store/external/work.rs` 的 `Unit` 是事务单元，无关） |
| 格式（`format`） | **无** | **无** | `crates/metric-catalog/src/snapshot.rs:73` 的 `format` 是**快照格式号**，与度量格式无关；定义层无格式字段 |
| 同义词（`synonyms`） | **无** | **无** | 见第 3 节 |

### 2.3 名称约束（影响「毛销售额」能否直接做度量名，已核实）

- `crates/metric-compiler/src/definition.rs:63-68` `is_valid_name`：首字节 `a-z`/`_`，其余 `a-z`/`0-9`/`_`，长度 ≤ 63 字节（`:31` `MAX_NAME_BYTES = 63`）。`check_name` 在 `:70-80`。
- 因此**中文「毛销售额」不能作为度量 `name`**；度量标识符必须是 ASCII（如 `gross_sales`），中文只能进显示名字段——而显示名字段今天不存在（2.2）。
- 目录层同约束：`crates/metric-catalog/registry.sql:19`、`:21`（`local_name`/`legacy_key` 的 `^[a-z_][a-z0-9_]{0,62}$` CHECK）。

### 2.4 结构体 / 列 / SQL 迁移脚本位置（已核实）

- **传输合同**：`crates/metric-compiler/src/contract.rs:92-95` `MetricViewInput { name, definition }`（`definition` 是**不透明 YAML 文本**）；`:124-129` `Column { name, type, nullable }`（`#[serde(deny_unknown_fields)]`）；`:47-57` `CompileRequest`、`:113-120` `Table`。
- **绑定层**：`crates/metric-compiler/src/definition.rs:36-48`（`BoundField { name, value }`、`BoundDefinition { name, input, filter, dimensions, measures }`）；`crates/metric-compiler/src/definition/derived.rs:33-38` `BoundMeasure { name, references, columns, value, expansion }` —— **无任何元数据字段**。
- **血缘层**：`crates/metric-compiler/src/lineage.rs:10-17` `Lineage { tables, fields: BTreeMap<String, Column>, dependencies, expressions }`；`:72-84` 把每个维度/度量写成 `Column { name, data_type, nullable }` + `expressions[path] = 原始 expr 文本`。`expressions` 带 `#[serde(skip)]`（`:15-16`）。
- **目录落库**：`crates/metric-catalog/registry.sql:50-61` `metric.object_fields(workspace, object_id, version, role CHECK IN ('COLUMN','DIMENSION','MEASURE'), ordinal, field_name, data_type, nullable)` —— **只有 6 个业务列，没有任何显示名/说明/单位/格式/同义词列**。
- **写入路径**：`crates/metric-catalog/src/store/registry.rs:15-37` `fields()` 从 `model.lineage()` 取 `role/ordinal/field`；`:39-56` `index()` 用 `INSERT INTO metric.object_fields SELECT ... item->'field'->>'name', item->'field'->>'type', (item->'field'->>'nullable')::boolean`。
- **审计**：`crates/metric-catalog/governance.sql:8-25` `metric.events` 列只有 `event_id/created_at/workspace/actor/action/outcome/duration_ms/name/revision/publication/source_id/source_version/binding_version/query_id/reason` —— **不存定义正文**；`:32-56` `metric.record_change()` 对 `revisions` 只写 `action='create'|'save'` + `name` + `revision`。
- **迁移脚本先例**：`crates/metric-catalog/upgrade-039.sql`（`metric.format` 1→2）、`crates/metric-catalog/upgrade-042.sql`（3→4，含 `CREATE TABLE metric.retirements`）、`crates/metric-catalog/registry.sql` + `registry-history.sql`（4→5，由 `crates/metric-catalog/src/store/registry.rs:109-193` `upgrade_registry()` 应用）、`crates/metric-catalog/namespaces.sql`（要求 format 5）。格式校验点：`crates/metric-catalog/src/store.rs:56-75`（`Directory::check` → `check_version(&[2])`）与 `crates/metric-catalog/src/store/managed.rs:239`（`check_version(&[4, 5]) == 5` 才启用 registry）。

### 2.5 ADR-009 决策 4 的字段范围与代码对应（分支文本，已核实）

ADR-009（分支 `origin/jimmylu/docs-adr-009-conflict-detection`，`docs/decisions/009-conflict-detection-and-version-negotiation.md`）：

- 决策 4 标题在 `:58`「名称映射与显示名」。
- `:60` 后端名称约束（小写 ASCII、1—63 字节）不变；平台中文名不得直接作为后端标识符。
- `:61` **显示名与口径说明归后端模型定义**：metric view YAML 需要显示名字段（`display_name` 或等价的 `labels`），**视图级与维度、度量级都要有**，并为维度、度量提供自然语言口径说明字段（允许为空）；**全部随 revision 一起发布**，平台按名称 + 版本引用。
- `:62` 平台侧中文指标名在迁移期以引用方式收敛，不复制定义。
- `:63` 过渡期若后端定义层短期不能扩，允许平台侧「后端限定名 → 显示名」映射表（只含显示名、不含口径结构）。
- `:9`（背景）已核实后端 YAML 顶层只有 `version`/`source`/`filter`/`dimensions`/`measures`，**没有显示名字段**。
- `:112`（影响）「需要后端新增：metric view 显示名字段（视图级与维度、度量级）及维度、度量级自然语言口径说明字段」。

**代码对应与缺口**：

| ADR-009 决策 4 要求的字段 | 代码里今天对应的字段 | 状态 |
|---|---|---|
| 视图级显示名 | 无（`MetricView` 只有 `source`/`filter`，`metric_view.rs:29-34`） | **缺失** |
| 维度级显示名 | 无（`NamedExpr` 只有 `name`/`expr`，`:23-26`） | **缺失** |
| 度量级显示名 | 无（同上） | **缺失** |
| 维度级口径说明（可空） | 无 | **缺失** |
| 度量级口径说明（可空） | 无（且被 `semantic_compile.rs:1548-1553` 断言为非法键） | **缺失** |
| 随 revision 发布 | 机制已存在：定义文本进 `Snapshot.metric_view.definition`（`crates/metric-catalog/src/snapshot.rs:79`、`:183-186`），随 `metric.revisions` 落库（`crates/metric-catalog/src/store.rs:330-339`） | **机制在、字段不在** |
| 平台按名称 + 版本引用 | 后端有 `revision`/`publication`（`crates/metric-api/src/catalog.rs:67-68`、`:72-75`）；但已发布端点只回名称数组（item 21 分支文本 `:503-511`） | **部分**（显示名/说明无载体） |

---

## 3. 同义词：后端定义层是否支持并随 revision 发布

### 3.1 结论：不支持（已核实）

- 定义层**没有** `synonyms` 键：`crates/metric-compiler/src/metric_view.rs:184`（条目白名单 `["name","expr"]`）与 `:209`（根白名单 `["version","source","filter","dimensions","measures"]`）都不含 `synonyms`；`:147-149` 会以「未知字段synonyms」拒绝（`INVALID_DEFINITION`，`Stage::Definition`）。
- 全仓 `git grep -n -i synonym origin/main` 的命中只有三类，**没有一类是后端定义层字段**：
  1. 平台侧：`agents/sales/agent.yaml:10`（`synonyms:` 键）、`src/genie/agents/definition.py:24`（`synonyms: dict[str, str] = Field(default_factory=dict)`）、`src/genie/actions/agents.py:35`（`KNOWLEDGE = ("synonyms", "joins", "sql_expressions", "column_values")`）与 `:87`、`:430`，`src/genie/semantic/context.py:22`、`:61`（渲染进提示词），`src/genie/agents/draft.py:30`。
  2. 互操作评估（只读、不落库）：`crates/metric-interop/src/unity.rs:89`、`:92`——Unity 1.1 的 `synonyms` 被记为 `rules::METADATA`；`crates/metric-interop/src/rules.rs:88-89` `METADATA = "metadata.dropped", Dropped, Both, []`「描述性元数据在本地没有对应位置」；`crates/metric-interop/src/ossie.rs:48` 同理；`docs/semantic-interop.md:77` 表格列出 `metadata.dropped`。
  3. 文档：`docs/agent/configurable-subagent.md:40`、`docs/decisions/007-process-and-mode-boundaries.md:83`、`docs/agent/plans/*`。

### 3.2 「若支持会怎样」的落点（按今天代码推演，非现状）

- **字段落点**：只能落在定义体 YAML（`crates/metric-compiler/src/metric_view.rs` 的 `NamedExpr`/根白名单），因为 `MetricViewInput.definition` 是不透明文本（`crates/metric-compiler/src/contract.rs:92-95`），JSON 传输合同没有度量级结构。
- **是否进快照**：**会**（作为定义文本的一部分）。`crates/metric-catalog/src/snapshot.rs:16-24` `Draft { name, expected_head, definition: String, sources, queries }`；`:183-186` 把它写进 `Snapshot.metric_view.definition`；`crates/metric-catalog/src/store.rs:283` 的 `request_hash = sha256(serde_json::to_vec(&draft))`、`:316` 的 `text = serde_json::to_string(&snapshot)`、`:85-91` 的 `checksum(revision, text)` 都会随之变化 → 同义词改动**会**产生新 revision 与新 checksum。
- **是否进审计**：**不会**（审计不存正文）。`crates/metric-catalog/governance.sql:8-25` 的 `metric.events` 无定义正文列；`:32-56` 的 `record_change()` 对 `revisions` 只写 `action`（`create`/`save`）、`name`、`revision`。
- **是否进目录落库**：**不会**。`crates/metric-catalog/src/store/registry.rs:15-37` 的 `fields()` 只取 `model.lineage()` 的 `role/ordinal/field`；`crates/metric-catalog/registry.sql:50-61` 的 `metric.object_fields` 没有同义词列。
- **是否参与发布范围比较**：**不会**。`crates/metric-catalog/src/change.rs:105-195` `Snapshot::compare()` 只比 `sources`、`expressions["source"]`、`expressions["model/filter"]`、每个字段的 `Column`（`name`/`type`/`nullable`）与 `expressions[key]`（原始 expr 文本）、以及 `queries` 的 sql/schema。`crates/metric-compiler/src/lineage.rs:72-84` 表明血缘字段只有 `Column` + expr 文本。**结论：只改同义词/显示名/口径说明，`compare()` 判为 `Compatible` 且 `changes` 里不产生任何条目**——发布不需要 `reviewed=true`，也不会出现在 `affected_queries`。
- **是否被 HTTP 读到**：今天读不到结构化口径。`Lineage.expressions` 带 `#[serde(skip)]`（`crates/metric-compiler/src/lineage.rs:15-16`）；`metric_view` 模块私有、`parse` 为 `pub(crate)`（`metric_view.rs:266`）。可读到的只有 `GET /v1/assets/models/{name}/revisions/{revision}` 里的原始 YAML 文本（`crates/metric-api/src/catalog.rs:44`；`crates/metric-catalog/src/store.rs:168-177` `Session::show`，需 `access.read`），且**不是发布范围**。

### 3.3 今天同义词只在平台侧的事实与影响（已核实）

- 事实：同义词只存在于 `agents/sales/agent.yaml:10-13`（`华东`/`大客户`/`销售额` 三条），由 `src/genie/agents/definition.py:24` 承载、`src/genie/semantic/context.py:22`、`:61` 渲染进提示词；平台侧无版本（ADR-009 分支文本 `:8`）。
- 影响：
  1. 「销售额 → 毛销售额」这条映射若只写在平台侧，后端就没有任何可引用的权威条目；后端已发布模型里不会体现该映射（3.1）。
  2. 平台侧 `synonyms` 是 `dict[str, str]`（`definition.py:24`），值可以是自然语言（`agent.yaml:13`）也可以是 SQL 片段（`:11`、`:12`），与 ADR-009 决策 1「按内容判定是否指标语义」（分支文本 `:15-21`）冲突的处理属平台侧自检范围。
  3. 互操作面已把 `synonyms` 定性为「本地没有对应位置」（`rules.rs:88-89`），并有 fixture 断言：`crates/metric-interop/tests/fixtures/samples.json:346-349` 期望 `["metadata.dropped", "/measures/0/synonyms"]`；`:330-345` 期望 `/comment`、`/dimensions/0/comment`、`/dimensions/0/display_name`、`/measures/0/format` 同样 `metadata.dropped`；`:351` 该样本 `draft: null`。**后端一旦支持这些字段，这些 fixture 期望必须改**（见第 6 节）。

---

## 4. YAML `version` 0.2 迁移

### 4.1 现行取值与校验位置（已核实）

- 取值：定义体 `version` **只接受 `0.1`**。`crates/metric-compiler/src/metric_view.rs:20` `const VERSION: &str = "0.1";`；`:215-218` `if required_text(...)?.to_string() != VERSION { return Err(invalid(&path, format!("只支持version {VERSION}"))); }`；`:226-228` 缺 `version` 报「缺少version」。标量按文本读，`version: 0.1` 与 `version: "0.1"` 等价（`:1-4`、`:82-89`）。
- 规格合同：`specs/001-semantic-compile/spec.md:74`「version仅接受0.1」；`:160` H111「非 0.1 版本…报 INVALID_DEFINITION」；`:125` 错误表「YAML语法或结构错误、version不支持…| 422 | INVALID_DEFINITION | definition」。
- 测试断言：`crates/metric-compiler/tests/semantic_compile.rs:1484-1490` 把 `version: "0.2"`、`version: 1`、`version:`（空）都断言为 `INVALID_DEFINITION` + 路径 `/metric_view/definition/version`（所在测试 `metric_view_yaml_and_catalog_contract`，`:1379`；对应验收 `specs/001-semantic-compile/spec.toml:54-57` 的 **H111**）。
- 互操作侧的版本概念是**另一套**：`crates/metric-interop/src/unity.rs:219-234` 只认 Unity 的 `0.1` 与 `1.1`（`1.1` 记 `VERSION_UNEXECUTED`，其他记 `VERSION_UNKNOWN`）；`crates/metric-interop/src/unity.rs:148-168` 生成的草稿**固定写 `version: 0.1`**。本地 `0.2` 与 Unity `1.1` 无任何代码关联。
- **门禁脚本不校验 YAML version**：`scripts/check.py:19-29` 的九阶段是 `scripts/test_harness.py`、`scripts/check_specs.py`、`cargo fmt --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --all-features --locked`、`cargo doc --workspace --no-deps --locked`、`scripts/check_split.py`、`scripts/check_tls.py`、`scripts/check_console.py`；`git grep -n -E '0\.1|version' origin/main -- scripts/check.py scripts/check_specs.py scripts/check_console.py` 无定义体 version 校验命中。version 的机器门禁实际落在 `cargo test`（H111 等）与 `scripts/check_specs.py`（验收 ID 与 `test_file`/`test_name` 的对应关系）。

### 4.2 升 version 的最小改法（按今天代码推演）

1. `crates/metric-compiler/src/metric_view.rs`：把 `:20` 的单值常量改成可接受集合（如 `["0.1", "0.2"]`），`:215-218` 按集合判断；把新键加进 `:209`（根）与 `:184`（条目）白名单，并让 `NamedExpr`（`:23-26`）/`MetricView`（`:29-34`）携带新字段（否则解析出的元数据无处可放）。
2. `specs/001-semantic-compile/spec.md:74`、`:160` 与 `specs/001-semantic-compile/evidence.md` 需按「修改既有验收」处理；`crates/metric-compiler/tests/semantic_compile.rs:1484-1490`、`:1548-1553`、`:1471-1474` 的断言需改。
3. 若元数据要进目录落库或 HTTP 响应，另需 `crates/metric-catalog/registry.sql`（或新 `upgrade-0XX.sql`）+ `crates/metric-catalog/src/store/registry.rs:15-56` + `crates/metric-api/src/catalog.rs`；若只要随 revision 发布（不落库、不进响应），**不需要 DDL**。
4. `crates/metric-interop/src/unity.rs`/`rules.rs` 与 `crates/metric-interop/tests/fixtures/samples.json` 需同步（否则 1.1 元数据仍被判 `metadata.dropped`，与本地新能力不一致）。

### 4.3 是否触发全量快照重写（503 级决策点，已核实）

三处硬校验决定「旧 revision 会不会变成 503」：

- `crates/metric-catalog/src/snapshot.rs:11-12` `const FORMAT: u32 = 1;` `const COMPILER: &str = concat!("metric-compiler/", env!("CARGO_PKG_VERSION"), "/038");`（当前 `metric-compiler` 版本 = workspace `0.2.0`，见 `Cargo.toml:18`、`crates/metric-compiler/Cargo.toml:3`）。
- `crates/metric-catalog/src/snapshot.rs:225-231` `check_size()`：`format != FORMAT || compiler != COMPILER || sources.len() != catalog.tables.len()` → `Error::Unavailable`。
- `crates/metric-catalog/src/store.rs:197-230` `restore()`：① `:200-202` 校验 `checksum(revision, text)`；② `:203` 反序列化；③ `:217` `snapshot.validate()`（会重新解析定义体）；④ `:218-221` 把快照**重新序列化**后再比一次 checksum。
- `crates/metric-catalog/src/store/registry.rs:233-269` `rebuild()`（格式 4→5 升级时）：`:255` `snapshot.validate()`、`:256-258` 要求 `serde_json::to_string(&snapshot) == text`，否则 `Error::Conflict`。
- `Error::Unavailable` → HTTP **503 `CATALOG_UNAVAILABLE`**（`crates/metric-api/src/catalog.rs:118`）。

**判定**：

- **只加 YAML 键 + 保持 0.1 可读 + 不改 `Snapshot` 结构 + 不动 `FORMAT`/`COMPILER`** → **不触发全量快照重写**。理由：定义体在快照里是不透明文本（`crates/metric-compiler/src/contract.rs:92-95`、`crates/metric-catalog/src/snapshot.rs:79`、`:183-186`），旧快照的 JSON 形状与序列化结果不变，`restore()` 的两次 checksum 与 `validate()` 都能通过。
- **会触发 503 / 需要重写的三种改法**（任一即成立）：
  1. 解析器**不再接受**旧 `version: 0.1` 文档 → 旧 revision 在 `restore()` 的 `snapshot.validate()`（`store.rs:217`）失败 → `Error::Unavailable` → 503。
  2. `Snapshot`（`snapshot.rs:70-83`，全部 `#[serde(deny_unknown_fields)]`）新增**必填**字段，或新增会在序列化时输出的字段（未加 `skip_serializing_if`）→ `:203` 反序列化失败或 `:218-221` 二次 checksum 不匹配 → 503；`rebuild()` 也会 `Conflict`。
  3. `FORMAT`（`snapshot.rs:11`）或 `COMPILER`（`:12`）变更——含**任何 `metric-compiler` crate 版本 bump**（`env!("CARGO_PKG_VERSION")`）或尾部 `/038` 切片号变更 → `check_size()` 直接 `Unavailable` → 全部既有 revision 503。
- 因此「升 version」本身不是 503 触发点；**「停止兼容读旧 version」与「动 `Snapshot`/`COMPILER`/`FORMAT`」才是**。这两项属需要 owner 裁决的 503 级决策点。

### 4.4 向后兼容读旧 version 的可行性（已核实）

- **可行**：`metric_view.rs:215-218` 是单点判断，改成集合即可同时接受 `0.1` 与 `0.2`；`:226-228` 的「缺少version」保持不变。旧 revision 的定义文本原样保存在 `metric.revisions.snapshot`（`crates/metric-catalog/schema.sql:14-27`），不需要改写。
- 代价：新键在 `0.1` 文档上必须**可选**（否则旧 revision 的 `validate()` 失败 → 503）；`specs/001-semantic-compile/spec.md:74`「version仅接受0.1」与 H111 的「非 0.1 版本报 INVALID_DEFINITION」需显式修订。

### 4.5 回滚路径（按今天代码推演）

- 若不改 `Snapshot`/`FORMAT`/`COMPILER`、不加 DDL：回滚 = 换回旧二进制。旧二进制对含新键的定义体会以「未知字段」拒绝（`metric_view.rs:147-149`）→ 用旧二进制**读**新 revision 会在 `restore()` 的 `validate()` 失败（`store.rs:217`）→ 503。因此「先写新 revision 再回滚二进制」不是无损路径；无 DDL 时可用的回滚是「回滚二进制 + 不发布含新键的 revision（或按 publication 回滚）」。
- 若加了 DDL（`metric.object_fields` 新列 / 新 `upgrade-0XX.sql`）：回滚需按 `crates/metric-catalog/registry.sql` / `upgrade-042.sql` 的先例反向处理，并注意 `crates/metric-catalog/src/store.rs:57` 的 `check_version(&[2])` 与 `crates/metric-catalog/src/store/managed.rs:239` 的 `check_version(&[4, 5])` 是**白名单**：新格式号若不在白名单里，旧二进制会 `Error::Unavailable`（`store.rs:66-68`）→ 503。`specs/059-catalog-provider/plan.md:26` 已给出同类回滚叙述（「保留格式 5 和附加表，验证旧路径可打开」）。
- `revisions` 是不可变追加（`crates/metric-catalog/src/store.rs:330-339` 的 `INSERT ... WHERE max(revision)=$10 ON CONFLICT DO NOTHING`），**没有**「改写历史快照」的后端接口；发布侧的回滚是 `metric.publications.rollback_to`（`crates/metric-catalog/managed.sql:21-22`、`crates/metric-catalog/src/store/managed/publish.rs:25-29`、`:383`）。

### 4.6 「不升 version 也能加字段」是否可行（已核实）

- **可行**：把新键直接加进 `metric_view.rs:184` / `:209` 的白名单，`version` 仍只接受 `0.1`（`:20`、`:215-218` 不动）。`0.1` 文档与含新键的文档都被同一套解析器接受，旧 revision 继续可读（4.4），`Snapshot` 形状不变（4.3）。
- **代价（全部已核实）**：
  1. `0.1` 不再等于「Spark metric view 0.1 的键集合」。`specs/001-semantic-compile/spec.md:23`、`:74` 与 `docs/research/2026-12-21-unity-metric-view-1-1-reference.md:12`、`:134`、`:148` 都把 `0.1`/`1.1` 的差异定义在键集合上（1.1 才引入 `display_name`/`format`/`synonyms`/`comment`）；本地 `0.1` 扩键后与外部 `0.1` 语义分叉，且**无法从文档区分**（没有版本号可判）。
  2. 互操作评估会自相矛盾：`crates/metric-interop/src/unity.rs:41-58` 对 `0.1` 文档里出现的 `comment`/`display_name`/`format`/`synonyms` 走 `rules::UNKNOWN_KEY`（`:55`）并 `broken()`（`:36-39`，`complete=false`）→ `:300-303` 不产出草稿；同时 `crates/metric-interop/src/unity.rs:148-168` 的草稿仍只写 `name`/`expr`。本地能吃、互操作判非法的分裂会长期存在。
  3. 既有断言必须改：`crates/metric-compiler/tests/semantic_compile.rs:1548-1553`（`comment` 必须被拒）、`:1471-1474`（`joins` 必须被拒）；`specs/001-semantic-compile` 的 H111 与 `evidence.md` 需修订。
  4. 没有任何版本信号可供平台侧做能力协商（ADR-009 分支文本 `:69` 已指出后端今天无版本 header，版本靠路径前缀与库内 `metric.format`）。
- **未核实**：owner 是否接受「`0.1` 扩键」这一语义分叉；仓库内无先例可参照（`git log --all` 未见定义体键集合的扩展记录——本条未逐提交核实，标为未核实）。

---

## 5. 改造面与风险

### 5.1 改动文件清单（按目录分组；「必需」= 只做「新增毛销售额度量」，「扩字段」= 再加显示名/口径说明/同义词）

**`crates/`**

| 文件 | 必需 | 扩字段 | 改什么（依据：`origin/main` 行号） |
|---|---|---|---|
| `crates/metric-compiler/src/metric_view.rs` | 否 | **是** | `:20` VERSION 常量、`:23-26` `NamedExpr`、`:29-34` `MetricView`、`:184` 条目键白名单、`:209` 根键白名单、`:215-218` version 判定、`:226-228` 缺 version |
| `crates/metric-compiler/src/definition.rs` | 否 | 可能 | `:36-48` `BoundField`/`BoundDefinition`、`:63-80` 名称约束（若新字段需要绑定期校验） |
| `crates/metric-compiler/src/definition/derived.rs` | 否 | 可能 | `:33-38` `BoundMeasure`（若元数据要随绑定结果传递） |
| `crates/metric-compiler/src/lineage.rs` | 否 | 可能 | `:10-17` `Lineage`、`:72-84` 字段/表达式落点（决定元数据是否进发布范围比较） |
| `crates/metric-compiler/src/contract.rs` | 否 | 否 | `:92-95` `MetricViewInput` 形状可不变（定义体是不透明文本）；仅当要把元数据放进 JSON 合同才改 |
| `crates/metric-catalog/src/snapshot.rs` | 否 | 谨慎 | `:11-12` `FORMAT`/`COMPILER`、`:70-83` `Snapshot`、`:225-231` `check_size` —— **不动这三处才不会触发 503**（4.3） |
| `crates/metric-catalog/src/store.rs` | 否 | 否 | `:197-230` `restore()`、`:330-339` 写入；仅在改 `Snapshot` 形状时才受影响 |
| `crates/metric-catalog/src/store/registry.rs` | 否 | 仅当落库 | `:15-37` `fields()`、`:39-56` `index()`、`:233-269` `rebuild()` |
| `crates/metric-catalog/registry.sql`（或新 `upgrade-0XX.sql`） | 否 | 仅当落库 | `:50-61` `metric.object_fields` 列定义 |
| `crates/metric-catalog/src/change.rs` | 否 | 可能 | `:105-195` `compare()`（若要「只改显示名/说明」也进 review 判定） |
| `crates/metric-api/src/catalog.rs` | 否 | 仅当对外暴露 | `:41-84` 路由集合、`:98-120` 错误码映射、`:67-68` 已发布端点 |
| `crates/metric-interop/src/unity.rs` / `rules.rs` | 否 | **是** | `unity.rs:41-58`、`:84-99`、`:148-168`；`rules.rs:84-89`（`UNKNOWN_KEY` / `METADATA`） |
| `crates/metric-interop/tests/fixtures/samples.json` | 否 | **是** | `:330-351` 期望 `metadata.dropped` 的条目与 `draft: null` |

**`specs/`**

- 必需：**新增一个切片目录**（现有最大编号 `063-catalog-acceptance`，`git ls-tree --name-only origin/main specs/` 末位为 `063-catalog-acceptance` 与 `specs/ignored-tests.toml`）。按 `AGENTS.md` 与 `scripts/check_specs.py` 的要求需含 `spec.toml`/`spec.md`/`plan.md`/`tasks.md`/`evidence.md`，且 `spec.md` 的 `H\d{3,}` 与 `spec.toml` 的 acceptance id 集合完全相等、`test_file` 存在且含 `test_name`。
- 扩字段：**必须修订 `specs/001-semantic-compile/spec.md:74`**（「version仅接受0.1」）、**`:160` H111**（「未知键…非 0.1 版本…报 INVALID_DEFINITION」）、`specs/001-semantic-compile/spec.toml:54-57`（H111 绑定 `metric_view_yaml_and_catalog_contract`），并按 `AGENTS.md` 第 2 条把实际命令与结果写进该切片 `evidence.md`。
- 若元数据要进 `metric.object_fields` 或进 `/published/{name}` 响应：还需触及 `specs/055-unified-discovery/spec.md:9`、`:19`（describe 字段清单）与 `specs/047a-sql-console/spec.md:36`（`/published/{name}` 返回字段清单）。
- 若新增 DDL：需新的 `crates/metric-catalog/upgrade-0XX.sql` 先例（`upgrade-039.sql`、`upgrade-042.sql`）与格式号白名单（`crates/metric-catalog/src/store.rs:57`、`:60-75`；`crates/metric-catalog/src/store/managed.rs:239`）。

**`docs/`**

- `docs/semantic-interop.md:77`（`metadata.dropped` 词条；若本地支持元数据需改）。
- `docs/engineering/semantic-tests.md`、`docs/engineering/sdd.md`、`docs/engineering/rust.md`（按 `AGENTS.md` 第 3、4 条的必读项；**本轮未核实这三份文件是否含与本改造直接冲突的条款**）。
- `docs/PROJECT.md`（后端当前范围；**本轮未核实**是否需同步）。
- ADR-009 目前只在分支 `origin/jimmylu/docs-adr-009-conflict-detection`，**不在 `origin/main`**；若本改造要引用决策 4，需先合入或在新切片里显式引用。

**`scripts/`**

- `scripts/check.py`：九阶段不变（`:19-29`）；无需改。
- `scripts/check_specs.py`：新切片必须满足其校验（**本轮未逐行核实其全部断言**，`AGENTS.md` 已给出要点）。
- `scripts/check_compose.py:193-212` `published_access`（H4713）：**只有在改 `/published/{name}` 响应时才可能受影响**。已核实它不断言响应键集合，但断言 `assertNotIn('dimensions', detail)`（`:210`）与 `assertIn('stock', detail['measures'])`（`:207`）——给无 `read` 的调用方新增 `dimensions` 载荷会打破 `:210`。

### 5.2 是否需要 DDL

- **只做「新增毛销售额度量」：不需要 DDL。** 度量是定义体 YAML 文本的一部分，随 `metric.revisions` 落库（`crates/metric-catalog/src/store.rs:330-339`）；`metric.object_fields` 的行由 `registry::fields()` 从血缘派生（`crates/metric-catalog/src/store/registry.rs:15-56`），新增度量只是多一行 `role='MEASURE'`，无 schema 变化。
- **显示名/口径说明/同义词：默认也不需要 DDL**——只要它们留在定义体文本里（随 revision 发布，4.3/3.2）。
- **只有当元数据必须可被目录 SQL 直接查询**（例如按显示名检索、或进 055 的 describe）才需要 DDL：`metric.object_fields` 加列（`crates/metric-catalog/registry.sql:50-61`）+ 新 `upgrade-0XX.sql` + `metric.format` 升号 + `crates/metric-catalog/src/store.rs:57` 与 `crates/metric-catalog/src/store/managed.rs:239` 的白名单 + `registry::fields()/index()` 改造。**风险（已核实）**：055 的 describe 直接读 `metric.object_fields`（item 21 分支文本 `:809-811` 警告「不要往 `metric.object_fields` 加表达式列——那会让 055 的 describe 立刻泄露定义」），且 `specs/055-unified-discovery/spec.md:9`、`:19` 把 describe 字段清单定为硬合同。

### 5.3 是否改变对外合同

- **HTTP 请求形状：不变。** `Draft`（`crates/metric-catalog/src/snapshot.rs:16-24`）与 `CompileRequest`（`crates/metric-compiler/src/contract.rs:47-57`）里定义体都是 `String`；新增 YAML 键不改 JSON 形状。
- **HTTP 响应形状：不变**（若元数据不对外暴露）。`GET /v1/assets/models/{name}/revisions/{revision}` 返回的 `Revision.snapshot.metric_view.definition` 仍是同一段文本（`crates/metric-catalog/src/store.rs:20-25`、`:168-177`）。若要让平台按名称+版本读到显示名/口径说明，则**必须新增或扩展端点**——`/published/{name}` 的返回字段由 `specs/047a-sql-console/spec.md:36` 定死（`name,publication,revision,queries`，有 `read` 才加 `dimensions`/`measures` **名称数组**与 `queries[].sql`），扩展它即改 047a 合同；新增独立路由则改 `crates/metric-api/src/catalog.rs:41-84` 的路由集合（ADR-007 决策 1 是否允许属 owner 裁决，item 21 分支文本 `:530-560`）。
- **错误码串与状态码：不变。** 定义体结构错误仍是 422 `INVALID_DEFINITION`（`crates/metric-compiler/src/metric_view.rs:36-43`；`specs/001-semantic-compile/spec.md:125`）；目录侧映射见 `crates/metric-api/src/catalog.rs:98-120`（`Error::Model` → 422 `INVALID_MODEL`、`Error::Unavailable` → 503 `CATALOG_UNAVAILABLE`）。新增键只改变「哪些输入被拒绝」，不引入新码串。
- **状态码风险点**：唯一的新增 503 风险来自 4.3 的三种改法（停止兼容旧 version / 改 `Snapshot` 形状 / 动 `FORMAT`·`COMPILER`）。

### 5.4 会受影响的既有断言与证据文件（已核实）

- `crates/metric-compiler/tests/semantic_compile.rs:1471-1474`：根级未知键 `joins` 必须被拒（路径 `/metric_view/definition/joins`）——只要不加 `joins` 就仍成立。
- `crates/metric-compiler/tests/semantic_compile.rs:1484-1490`：`version: "0.2"` / `version: 1` / 空 `version` 必须被拒——**升 version 必破**。
- `crates/metric-compiler/tests/semantic_compile.rs:1548-1553`：度量级 `comment` 必须被拒（路径 `/metric_view/definition/measures/1/comment`）——**加口径说明字段必破**。
- `crates/metric-compiler/tests/semantic_compile.rs:1539-1546`、`:1554-1565`：条目必须是含 `name`+`expr` 的 mapping、缺一即拒、名称必须小写 ASCII——加**可选**新键不破；把新键设为必填会破。
- `specs/001-semantic-compile/spec.toml:54-57`（H111 → `metric_view_yaml_and_catalog_contract`）与 `specs/001-semantic-compile/spec.md:74`、`:160`、`specs/001-semantic-compile/evidence.md`（`:70`、`:97`、`:169` 记录了未知字段/BOM 相关证据）——**必须同步修订**。
- `crates/metric-interop/tests/fixtures/samples.json:330-351`：`metadata.dropped` 期望与 `draft: null`——**后端支持元数据后必破**。
- `crates/metric-compiler/tests/contract.rs:52-74` `rejects_unknown_fields_at_every_request_level`：只覆盖 JSON 请求层级（`""`、`/metric_view`、`/catalog`、`/catalog/tables/0`、`/catalog/tables/0/columns/0`），**不覆盖定义体 YAML 键** → 加 YAML 键不破它（已逐行核实）。
- 发布范围比较：新增度量在 `crates/metric-catalog/src/change.rs:137-143` 记为 `Verdict::Compatible` / `"added"`，**不需要 `reviewed=true`**；只改显示名/口径说明/同义词则 `compare()` **不产生任何条目**（3.2），即「改了但发布报告里看不见」——这是需要 owner 明确的行为缺口。

### 5.5 与 item 21 报告（四点改造面 + 快照 503 风险）的一致性核对

**先说定位差异（重要）**：任务描述的「四点改造面与快照 503 风险」在 **item 21 报告里并不存在**。item 21（分支 `origin/jimmylu/research-metric-view-readonly`，`docs/agent/architecture/item21-multisource-and-definition-endpoint.md`，1241 行）的主题是「多源绑定 + 结构化口径端点」，其相关章节是 B.3（`:596-650` 定义体不透明文本与可复用入口）、B.5（`:757-786` 版本协商）、B.6（`:806-870` 055 冲突与会被打破的断言）、`:838-841`（不改 055 describe 与 `metric.object_fields` 则四项断言不受影响）、`:849`（`try_acquire` 失败 → 503 `CATALOG_UNAVAILABLE`，**原因是并发信号量，与快照无关**）。**「四点改造面 + 编译器 bump 致全部快照失效 → 503」这段文本实际在 ADR-009 分支文本的「影响」节 `:113`**（(1) 解析白名单、(2) 快照 JSON 形状不变、(3) `COMPILER` 常量与 503、(4) `version` 只接受 `0.1`、是否升 `0.2` 待定）。

**逐条核对（我方核实结果 vs ADR-009 分支文本 `:113`）**：

| ADR-009 `:113` 的四点 | 我方在 `origin/main` 的核实 | 是否一致 |
|---|---|---|
| (1) 后端无 display name / comment / label 概念；YAML 顶层只有 5 键；未知键直接报错（`metric_view.rs:147-149,209-233`）；加 `display_name` 必须改解析白名单 | 与 2.1/2.2 完全一致（`:147-149` 未知键、`:209` 根白名单、`:184` 条目白名单、`:213-233` 读取与收尾校验） | **一致** |
| (2) 快照里 `Snapshot.metric_view.definition` 是不透明文本（`contract.rs:92-95`），加字段不改快照 JSON 形状，`FORMAT` 与 checksum 不需要变 | 与 4.3 一致（定义体是 `String`，`Snapshot` 形状与序列化不变 → `restore()` 两次 checksum 与 `rebuild()` 的 round-trip 均通过） | **一致**，但需补一条限定：**仅当**不改 `Snapshot` 结构、且解析器继续接受旧 `0.1` 文档时才成立（4.3 的三种反例） |
| (3) `COMPILER = concat!("metric-compiler/", version, "/038")`（`snapshot.rs:11-12`）且 `check_size` 校验该常量，任何编译器版本 bump 会让全部既有快照失效 → `Error::Unavailable(503)` | 与 4.3 一致（`snapshot.rs:11-12`、`:225-231`；`crates/metric-api/src/catalog.rs:118` 映射 503 `CATALOG_UNAVAILABLE`）。补充：`env!("CARGO_PKG_VERSION")` 使**任何 crate 版本 bump** 都触发 | **一致**（补充了「crate 版本 bump 也触发」这一更细的触发条件） |
| (4) YAML `version` 只接受 `"0.1"`（`metric_view.rs:20,216-218`），是否升 `0.2` **待定**（迁移脚本先例 `upgrade-039.sql`、`upgrade-042.sql`，registry 格式已到 5） | 与 4.1 一致（`:20` 常量、`:215-218` 判定；`upgrade-039.sql`、`upgrade-042.sql` 存在；registry 格式 5 见 `crates/metric-catalog/src/store/managed.rs:239` 与 `namespaces.sql:4`） | **一致**（行号 `216-218` 与实际 `215-218` 差一行，属引用精度问题） |

**与 item 21 报告的出入（我方核实后指出的三点）**：

1. item 21 `:809-811` 明确「不要往 `metric.object_fields` 加表达式列」，并把「不改 055 describe 与 `metric.object_fields`」列为四项 055 断言不受影响的前提（`:838-841`）。**本改造若为显示名/口径说明落库，就会触碰这条**；因此建议与 item 21 同向：元数据留在快照文本、读时现算（3.2）。
2. item 21 `:757-786` 主张版本协商用「独立路径 + 响应内 `format` 字段」、不加版本 header；本报告 4.6 补充了一条它没提的代价：**若在 `0.1` 上直接扩键，互操作评估会把这些键判成 `structure.unknown_key` 并拒绝出草稿**（`crates/metric-interop/src/unity.rs:41-58`、`:300-303`），与本地能力自相矛盾。
3. item 21 `:3-6` 自述基线是另一工作区（`terrapin`，HEAD `fb243e9`）。我方把它的关键行号在 `origin/main`（`2bdd2ba`）上逐条复核：`contract.rs:89-95`、`metric_view.rs:17/19/23-34/29-34/266`、`lineage.rs:10-17/15-16/46/105`、`snapshot.rs:11/12/19/79/93/225-231/242-261/251-253`、`store.rs:168-177`、`catalog.rs:44`、`policy.rs:304-306`、`query.rs:273-278`、`store/managed.rs:239` —— **全部在 `origin/main` 上仍然成立**。

**未核实**：item 21 报告与 ADR-009 是否已合入任何 PR（`origin/pr/13|14|17|24|27` 分支存在，但本轮未逐个核对内容）；owner 对「升 0.2 vs 在 0.1 上扩键」的裁决。

---

## 6. 测试清单与门禁

### 6.1 需要新增的测试（按层）

**A. 定义体解析层（`crates/metric-compiler`）**

- 新键接受矩阵：视图级 / 维度级 / 度量级各自的显示名、口径说明、同义词；仍拒绝未知键、重复键、锚点、别名、显式 tag、多文档（`crates/metric-compiler/src/metric_view.rs:135-155`、`:199-247`）。
- **形状约束必须先定**：`optional_text`/`required_text`（`:103-113`）只接受标量，容器会以「必须是标量」拒绝。因此**同义词若是列表**，解析器必须新增序列读取分支——这是与显示名/说明（标量）不同的改动点。**同义词取标量还是列表属设计决策，本轮未核实（无先例）**。
- `version`：`0.1` 与 `0.2` 都接受、其它值与空值仍拒（`:215-218`、`:226-228`）；标量等价性（`version: 0.2` 与 `version: "0.2"`，`:1-4`、`:82-89`）。
- 预算不变：定义体 64 KiB（`:17`）、维度/度量各 32 项（`:19`、`:170-177`）；新键计入字节预算。
- 名称约束：度量 `name` 仍须小写 ASCII（`crates/metric-compiler/src/definition.rs:63-80`），显示名可含中文；两者不得互相串用。
- 落点建议：扩 `crates/metric-compiler/tests/semantic_compile.rs` 的 `metric_view_yaml_and_catalog_contract`（`:1379`，H111）或新测试函数 + 新验收 ID。

**B. 绑定与血缘层**

- 元数据不参与绑定、类型推导与 `MEASURE()` 引用（`crates/metric-compiler/src/definition.rs:36-48`、`crates/metric-compiler/src/definition/derived.rs:33-38`）。
- `ValidatedModel::lineage()`（`crates/metric-compiler/src/lineage.rs:46-103`）：断言元数据**是否**进 `fields`/`expressions`——这直接决定发布范围比较行为（3.2）。
- 若元数据要参与「口径变更需 review」，需新增 `crates/metric-catalog/src/change.rs:105-195` 的判定与测试（现状：只改元数据 → 无条目、`Compatible`）。

**C. 目录与快照层（`crates/metric-catalog`）**

- **503 回归测试（最高优先）**：旧 `0.1` revision 仍能 `restore()`（`crates/metric-catalog/src/store.rs:197-230`），且 `check_size()` 不因 `FORMAT`/`COMPILER` 不匹配而 `Unavailable`（`crates/metric-catalog/src/snapshot.rs:225-231`）。任何改动 `snapshot.rs:11-12` 的提交都必须先红后绿。
- round-trip 相等：新增字段后 `serde_json::to_string(&snapshot) == 原文本`（`crates/metric-catalog/src/store/registry.rs:256-258`）与二次 checksum（`crates/metric-catalog/src/store.rs:218-221`）。
- `registry::fields()/index()`：新增度量多一行 `role='MEASURE'`（`crates/metric-catalog/src/store/registry.rs:15-56`；`crates/metric-catalog/registry.sql:50-61`）；若元数据不落库，断言 `metric.object_fields` 无新列。
- 审计：`metric.events` 不含定义正文（`crates/metric-catalog/governance.sql:8-25`、`:32-56`）。
- 依赖 PostgreSQL 的用例需标 `#[ignore = "requires temporary PostgreSQL"]` 并登记进 `specs/ignored-tests.toml`（`scripts/check_ignored_tests.py:1-25`；先例 `crates/metric-cli/tests/catalog/governance.rs:117`、`:223`、`:272`）。

**D. 互操作层（`crates/metric-interop`）**

- Unity 1.1 的 `comment`/`display_name`/`format`/`synonyms` 评估结果（`crates/metric-interop/src/unity.rs:41-58`、`:84-99`；`crates/metric-interop/src/rules.rs:84-89`）。
- `crates/metric-interop/tests/fixtures/samples.json:330-351` 的期望（含 `draft: null`）必须同步更新。
- 0.1 文档里出现新键时的判定（4.6 代价 2）。

**E. HTTP / CLI / SDK（仅当元数据对外暴露）**

- `crates/metric-api/tests/*`、`crates/metric-cli/tests/*` 的一致性（`specs/001-semantic-compile/spec.toml:44-48` 的 H109 `api_and_cli_share_compile_contract`）。
- 若扩展 `/published/{name}`：`scripts/check_compose.py:193-212`（H4713）与 `specs/047a-sql-console/spec.md:36`；注意 `:210` 的 `assertNotIn('dimensions', detail)`。

### 6.2 需要回归的既有测试（会因新增度量/新字段失效的断言）

- **必破（扩字段）**：`crates/metric-compiler/tests/semantic_compile.rs:1548-1553`（度量级 `comment` 必须被拒）、`:1484-1490`（`version: "0.2"` 必须被拒）；对应 `specs/001-semantic-compile/spec.toml:54-57`（H111）、`specs/001-semantic-compile/spec.md:74`、`:160`。
- **必破（后端支持元数据后）**：`crates/metric-interop/tests/fixtures/samples.json:330-351`。
- **不破（已核实）**：`crates/metric-compiler/tests/contract.rs:52-74`（只覆盖 JSON 层未知字段）；`:1471-1474`（`joins` 仍拒）；`:1539-1546`、`:1554-1565`（条目形状与名称约束，新键可选即不破）；`crates/metric-cli/tests/compile.rs:894`（`commerce_metrics` 9 个度量——只要不改该 fixture）。
- **可能破（若动 055 / object_fields）**：`crates/metric-catalog/src/tests.rs` 的 `object_grants`（H5501）、`crates/metric-cli/tests/catalog/governance/objects.rs` 的 `object_pages`/`object_versions`（H5502/H5503）、`scripts/check_console.py` 的 `test_object_discovery`（H5504）——item 21 分支文本 `:838-841` 已列，本轮**未逐个核实这四个测试体**。
- **新增 `#[ignore]` 的连带约束（已核实）**：`crates/metric-cli/tests/catalog/acceptance/boundary.rs:79-101` 断言非 boundary 的验收文件「每个测试都必须有 `#[ignore` 且原因含 `PostgreSQL`」，并断言 `ignored == 5`。**在 063 验收文件里新增被忽略的测试会打破 `:101` 的固定计数**；同时 `scripts/check_ignored_tests.py` 要求每个 `#[ignore]` 都在 `specs/ignored-tests.toml` 登记（`file`/`module`/`test`/`reason`/`slice`/`last_verified`/`evidence`）。

### 6.3 门禁命令（具体）

| 用途 | 命令 | 备注 |
|---|---|---|
| Rust 后端全量门禁 | `python3 scripts/check.py` | 九阶段（`scripts/check.py:19-29`）：`test_harness.py` → `check_specs.py` → `cargo fmt --all --check` → `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` → `cargo test --workspace --all-features --locked` → `cargo doc --workspace --no-deps --locked` → `check_split.py` → `check_tls.py` → `check_console.py`；日志写 `.artifacts/check.log`（`:30-35`）。Python < 3.11 会自动 re-exec（`:8-13`） |
| 规格门禁单跑 | `python3.11 scripts/check_specs.py` | `AGENTS.md` 要求显式 3.11+（`tomllib`） |
| 解析层定向 | `cargo test --locked -p metric-compiler --test semantic_compile` | 含 H111 `metric_view_yaml_and_catalog_contract` |
| 传输合同定向 | `cargo test --locked -p metric-compiler --test contract` | 未知字段/形状断言 |
| 目录层定向 | `cargo test --locked -p metric-catalog --lib` | 快照、restore、registry、change |
| 互操作定向 | `cargo test --locked -p metric-interop` | assess 与 `samples.json` |
| CLI/API 定向 | `cargo test --locked -p metric-cli --test compile`、`cargo test --locked -p metric-api --test compile` | 合同一致性 |
| 忽略测试登记 | `python3 scripts/check_ignored_tests.py` | **不在 `scripts/check.py` 九阶段内**；由 `.github/workflows/ignored-tests.yml` 跑（`origin/main` 新增，PR #18） |
| 平台侧（本次不落地） | `uv sync --frozen`、`uv run ruff check .`、`uv run pytest` | 仅当动 `agents/sales/agent.yaml` 等平台文件；本任务为后端只读评估，不涉及 |

### 6.4 未核实项汇总

1. `docs/engineering/semantic-tests.md`、`docs/engineering/sdd.md`、`docs/engineering/rust.md`、`docs/PROJECT.md` 中是否有与「定义层扩字段 / 升 version」直接冲突的条款（`AGENTS.md` 第 3、4 条要求改动前读取，本轮未读）。
2. `scripts/check_specs.py` 的全部断言细节（仅依据 `AGENTS.md` 与 item 21 分支文本 `:820-835` 的转述）。
3. item 21 提到的 `crates/metric-catalog/src/tests.rs` H5501、`crates/metric-cli/tests/catalog/governance/objects.rs` H5502/H5503、`scripts/check_console.py` H5504 四个测试体是否对 `metric.object_fields` 的列集合做严格断言。
4. 同义词在定义层的取值形状（标量 / 列表）与是否需要进入发布范围比较——无先例，属设计决策。
5. `sales.orders.amount`（种子为 `DOUBLE`）在登记为后端来源时的类型表达（`decimal(p,s)` 或来源侧 CAST），以及是否需要把 `sales.customers`/`sales.products` 一并登记（后端执行面今天要求 catalog 恰好一张表）。
6. owner 对「升 `0.2`」与「在 `0.1` 上扩键」的裁决；ADR-009 与 item 21 是否已合入任何 PR（`origin/pr/13|14|17|24|27` 存在，本轮未核对内容）。

---

## 附：本报告核实的关键行号索引（`origin/main` = `2bdd2ba`）

- `crates/metric-compiler/src/metric_view.rs`：`:17`、`:19`、`:20`、`:23-26`、`:29-34`、`:36-43`、`:103-113`、`:135-155`、`:170-177`、`:184`、`:192-194`、`:199-247`、`:209`、`:215-218`、`:226-228`、`:251-261`、`:266`
- `crates/metric-compiler/src/contract.rs`：`:8`、`:47-57`、`:89-95`、`:113-129`
- `crates/metric-compiler/src/definition.rs`：`:29-34`、`:36-48`、`:63-80`、`:149-156`
- `crates/metric-compiler/src/definition/derived.rs`：`:33-38`
- `crates/metric-compiler/src/lineage.rs`：`:10-17`、`:46-103`、`:105-148`
- `crates/metric-compiler/src/sql.rs`：`:54-69`
- `crates/metric-compiler/src/query.rs`：`:266-281`
- `crates/metric-catalog/src/snapshot.rs`：`:11-12`、`:16-24`、`:70-83`、`:176-199`、`:225-231`、`:242-261`
- `crates/metric-catalog/src/store.rs`：`:56-75`、`:85-91`、`:168-177`、`:197-230`、`:254-357`
- `crates/metric-catalog/src/store/registry.rs`：`:15-56`、`:109-193`、`:233-269`
- `crates/metric-catalog/src/store/managed.rs`：`:239`
- `crates/metric-catalog/src/store/managed/publish.rs`：`:13-29`、`:142-178`、`:383`
- `crates/metric-catalog/src/change.rs`：`:9-15`、`:39-61`、`:105-195`
- `crates/metric-catalog/registry.sql`：`:15-29`、`:50-61`、`:78-136`
- `crates/metric-catalog/schema.sql`：`:3-29`；`governance.sql`：`:1-4`、`:8-30`、`:32-64`；`managed.sql`：`:12-34`；`upgrade-039.sql`、`upgrade-042.sql`、`namespaces.sql`：`:1-7`
- `crates/metric-api/src/catalog.rs`：`:41-84`、`:94-120`、`:145-149`、`:230-250`
- `crates/metric-interop/src/unity.rs`：`:41-58`、`:84-99`、`:148-168`、`:217-234`；`rules.rs`：`:84-89`；`tests/fixtures/samples.json`：`:330-351`
- `crates/metric-doris/src/policy.rs`：`:299-320`
- `crates/metric-compiler/tests/semantic_compile.rs`：`:1379`、`:1471-1474`、`:1484-1490`、`:1539-1565`；`tests/contract.rs`：`:52-74`
- `crates/metric-cli/tests/catalog/acceptance/boundary.rs`：`:79-101`
- `agents/sales/agent.yaml`：`:10-13`、`:17-20`、`:26-30`；`src/genie/backends/seed.py`：`:37-51`、`:66-76`；`src/genie/workspace/seed.py`：`:40-55`、`:64-83`、`:98-120`
- `specs/001-semantic-compile/spec.md`：`:23`、`:74`、`:125`、`:160`；`spec.toml`：`:54-57`
- `specs/047a-sql-console/spec.md`：`:36`、`:41`；`specs/055-unified-discovery/spec.md`：`:9`、`:19`
- `scripts/check.py`：`:8-13`、`:19-29`、`:30-35`；`scripts/check_compose.py`：`:193-212`；`scripts/check_ignored_tests.py`：`:1-25`
- 分支文本：ADR-009（`origin/jimmylu/docs-adr-009-conflict-detection` @ `5ff4f9f`）`docs/decisions/009-conflict-detection-and-version-negotiation.md`：`:3`、`:9`、`:15-21`、`:58-63`、`:69`、`:81`、`:112`、`:113`；item 21（`origin/jimmylu/research-metric-view-readonly` @ `a9697ad`）`docs/agent/architecture/item21-multisource-and-definition-endpoint.md`：`:3-6`、`:503-511`、`:596-650`、`:757-786`、`:806-870`
