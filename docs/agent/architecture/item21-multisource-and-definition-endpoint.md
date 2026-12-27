# item 21 改造面评估：多源绑定 + 结构化口径端点

调研范围：只读。仓库 `/Users/jimmylu/orca/workspaces/data_agent/terrapin`，工作区分支
`jimmylu/item21-change-impact-assessment`（HEAD `fb243e9`，比 `main` 超前 147 个提交，`main` 是 HEAD 的祖先）。
**所有 file:line 均在本工作区核实**；若 PM 要求「基于 main」，行号需按 `main`（`30d3dd7`）复核，
本报告一律以工作区为准。

## 0. 摘要与建议的 item 21 顺序

### 0.1 一句话结论

- **多源绑定**：编译层与发射层**已经基本具备多源能力**（`SourceBindings::Sql`、requirements 的
  `InnerJoin/LeftJoin`、emitter 的多表 JOIN 渲染、多源血缘），真正卡住的是**执行许可层**
  （`metric-doris` 的四处「恰好一张表 / scans == 1」）与**查询语法层**（`check_shape` 拒绝 JOIN）。
  因此多源不是「重写编译器」，而是「重写许可模型 + 放宽两处白名单」。
- **结构化口径端点**：结构化数据**今天已经在内存里算出来了**（`Lineage.expressions`、
  `metric_view::MetricView`），只是被 `#[serde(skip)]` 和 `pub(crate)` 挡住。缺口是**授权位语义 +
  端点形态（ADR-007 裁决）**，不是数据能力。

### 0.2 建议顺序（先谁后谁）

| 序 | item | 为什么排在这里 | 关键前置 |
|---|---|---|---|
| 1 | **口径端点（任务 B）** | 纯读、零执行风险、不碰许可模型；且它是平台侧「口径权威」的唯一数据来源，ADR-007:81 已把后端 YAML 定为唯一权威。平台今天完全没有后端 HTTP 客户端，先开这个口是所有平台接入的第一步 | ADR-007 修订/会签（见 B.2）；决定落 catalog 模式还是平台模式 |
| 2 | **许可判定与策略注入解耦（pre-policy 规范计划指纹）** | 多源 + 行过滤在现行「全等比较」下**必然崩**（见 A.3）。这是多源的前置，不是并行项 | 需要 owner 对「已批准计划」的新表达方式拍板 |
| 3 | **多源绑定（任务 A）路线一：受管查询（编译后的受管查询）** | 只放宽 `scans == 1` 与单表绑定，编译/发射/血缘已有基础；不需要放开用户 SQL 语法 | 第 2 项完成；028/057 的单表断言需 supersede |
| 4 | **多源绑定路线二：受管临时 SQL（多表只读）** | 要放开 `check_shape` 的 FROM/JOIN 白名单 + 动态许可白名单，风险面最大（用户可控 SQL 直接决定 JOIN 基数） | 第 3 项完成 + 行过滤/限额/取消的额外评审 |

### 0.3 为什么不是「先多源」

1. 多源的**收益**只服务查询；口径端点的收益服务整个平台接入（问数、目录、治理页面），且不改动任何已验收的执行许可断言。
2. 多源**必然**要动 047b 的「仍拒绝动态多源」（`specs/047b-dynamic-sql-policy/spec.md:11`）与 028 的「唯一逻辑表」
   （`specs/028-doris-execution-policy/spec.md:13`）、057 的「单次发布和查询仍只允许一个来源」
   （`specs/057-dynamic-source-binding/spec.md:3`）——三个已 implemented/draft 的硬合同，属于破坏性变更，需要 owner 评审。
3. 口径端点是**只读**，可以在不触碰 `python3 scripts/check.py` 九阶段中任何执行门禁的前提下落地。

### 0.4 两条路线的最大不确定性（PM 需要先拍板的）

- **A**：多源下「已批准计划」怎么表达。现状是「编译产物全等」（`policy.rs:314-320`），多源 + 行过滤组合爆炸，
  全等比较不可行（详见 A.3）。
- **B**：ADR-007 是**草案**（`docs/decisions/007-process-and-mode-boundaries.md:3`、`:116`
  「会签前不作为实现或排期依据」），其决策 1 字面禁止改动现有路由集合（`:20`）。新增只读路由是否需要
  显式 supersede，必须由 owner 裁定（详见 B.2）。

---

## A. 多源绑定（multi-source binding）改造面

### A.1 今天拒绝多源的位置（逐点核实）

| # | 位置 | 现状（原文） | 多源下需要怎么改 |
|---|---|---|---|
| 1 | `crates/metric-compiler/src/query.rs:273-275` | `let [from] = select.from.as_slice() else { return Err(unsupported("FROM必须恰好是一个关系")); };` | **放宽**：消费语法的 FROM 必须从「恰好一个关系」改为「恰好一个模型关系 + 零个显式 JOIN」（多表由定义层 source 表达）。**不建议**放开用户侧 JOIN，那属于路线二 |
| 2 | `crates/metric-compiler/src/query.rs:276-278` | `if !from.joins.is_empty() { return Err(unsupported("JOIN")); }` | **放宽**（路线二）或**保持**（路线一）。注意 `crates/metric-compiler/tests/console.rs:11` 把 `"SELECT region FROM stock JOIN other ON true"` 固定为非法输入，H4714 直接断言（`specs/047a-sql-console/spec.md:48`） |
| 3 | `crates/metric-compiler/src/query.rs:279-281` | `if sql::plain_table(&from.relation).is_none_or(\|(name, _)\| single_ident(name).is_none())` → `unsupported("FROM关系")` | 保持（FROM 仍须是单段模型名）。多表不来自查询 FROM |
| 4 | `crates/metric-doris/src/policy.rs:304-306` | `let [table] = request.catalog.tables.as_slice() else { return Err(DENIED); };`（`prepare_with`，Fixed 与 Dynamic 共用） | **需要新机制**：单表解构改为「按 `CompiledQuery.sources` 顺序逐表核对」，并把 `self.logical` / `self.columns` / `physical` 从单值改为按 `catalog_index` 索引的映射 |
| 5 | `crates/metric-doris/src/policy.rs:265-267` | 同样的 `let [table] = ...`（`prepare_registered`，登记来源路径） | **需要新机制**：同上，且 `Registered` 只有一个 `Contract`（`registered.rs:50-54`），要改成 `Vec<Contract>` |
| 6 | `crates/metric-doris/src/policy.rs:58` | `supports_dynamic` 末尾 `scans == 1 && aggregate` | **放宽**为 `scans >= 1 && scans <= N && aggregate`，并把 `(Phase::Source, Scan(0))` 之外的操作加入白名单。注意白名单当前**完全没有** `InnerJoin/LeftJoin`（`policy.rs:39-56`），JOIN 会落到 `_ => return false` |
| 7 | `crates/metric-doris/src/registered.rs:169` | `supports()` 末尾 `scans == 1` | **放宽**（同上）。同时 `registered.rs:159-167` 的白名单要求 `(Phase::Aggregate, Group) if detail.sources.len() == 1`、`Sum/Count/CountDistinct if detail.sources.len() == 1`，且**不含** `Filter`；多源下这些 `sources.len() == 1` 条件需要重新定义（是「单列来源」还是「单表来源」） |
| 8 | `crates/metric-compiler/src/backend/emitter.rs:102-109` | `emit_doris_for_table`：`if !matches!(self.sources.as_slice(), [source] if source.logical_name == logical) \|\| physical.split('.').any(str::is_empty) { return Err(DorisError { reason: Reason::ReadBlocked, .. }) }` | **需要新机制**：单源前提要换成「每个 `SourceBinding` 都有对应的物理名映射」，签名从 `(logical, physical)` 变为映射（如 `&[(logical, physical)]` 或 `&BTreeMap<usize, String>`） |
| 9 | `crates/metric-doris/src/policy.rs:307-312` | `table.name != self.logical` / `table.columns != self.columns` 单表列合同 | **需要新机制**：跨表列合同核验（见 A.2.2） |
| 10 | `crates/metric-doris/src/registered.rs:133-139` | `check_identity(database_id, table_id)` 单表身份漂移 | **需要新机制**：多表身份（见 A.2.3） |
| 11 | `crates/metric-doris/src/policy.rs:352-365` | `verify()` 用 `self.table` 查 `information_schema.metadata_name_ids` 的单表 `(database_id, table_id)` | **需要新机制**：循环多表；`policy.rs:366-382` 的 `TABLE_MODEL` 与 `DESC` 同理 |
| 12 | `crates/metric-doris/src/policy.rs:282` / `:321` | `let physical = format!("internal.readonly_lab.{}", self.table);` | **需要新机制**：物理名拼装从单值改为按表映射 |
| 13 | `crates/metric-compiler/src/backend/emitter.rs:208` | `aggregate_source` 的 period-comparison 分支要求 `tables.len() == 1` | **放宽**或为多表另写分支；该分支已经会渲染 `INNER JOIN`（`emitter.rs:220-223`），多表下需重新推导别名 |
| 14 | `crates/metric-compiler/src/backend/emitter.rs:230-232` | `if context.tables.next().is_some() { return Err(Reason::UnknownLineage); }` | **保持**（这是正确的「表名未消费完」保护），但要确认多表 JOIN 路径确实消费完所有表名 |

**关键发现（对 PM 排期有利）**：编译层与发射层**不是**主要障碍。

- `SourceBindings::Sql(Vec<SourceBinding>)` 已存在（`crates/metric-compiler/src/lib.rs:157-170`），
  `as_slice()` 已能返回多源。
- 能力模型已是多源形状：`SourceColumn = (usize, usize)`、
  `grain: BTreeMap<usize, bool>`、`readable: BTreeMap<usize, bool>`
  （`crates/metric-compiler/src/backend/mod.rs:29-41`），且 `Operation` 已含
  `InnerJoin` / `LeftJoin` / `UnionAll` / `UnionDistinct`（`mod.rs:71-74`）。
- requirements 遍历器已完整处理 `LogicalPlan::Join`（`crates/metric-compiler/src/backend/requirements.rs:210-249`），
  并按 `(table, column)` 追踪来源；`TableScan` 在 `SourceBindings::Sql` 下按 `logical_name` 匹配
  （`requirements.rs:174-188`）。
- emitter 的 `source()` **已经能渲染多表 JOIN**：`LogicalPlan::Join` 分支生成
  `"{left} {kind} JOIN {right} ON {first} = {second}"`（`emitter.rs:337-364`），
  表名按位置消费并起别名 `t{position}`（`emitter.rs:284-298`）。
  也就是说 `emit_doris()`（未绑定路径，`emitter.rs:86-94`）今天就能出多表 SQL；
  **卡住的只有 `emit_doris_for_table`（生产绑定路径）**。
- 多源血缘**已有结构**：`Lineage.tables: BTreeMap<String, String>`（`crates/metric-compiler/src/lineage.rs:12`），
  且 `BoundSource::trace` 已追踪 JOIN 右支（`crates/metric-compiler/src/sql_source/lineage.rs:48-55`）。
- 定义层 source 已支持最多一次 INNER/LEFT 单等值 JOIN：
  `crates/metric-compiler/src/sql_source.rs:126-141`（`check_expansion` 限制展开后最多一次 JOIN）、
  `:335-362`（`JoinSpec::parse` 只接受 INNER/LEFT + 单个等值 ON + 两端不同表）。
  测试覆盖充分（`crates/metric-compiler/tests/sql_source.rs:66`、`:275-300`、`:483`）。
- 快照层已允许多来源：draft 的 `sources` 长度限制是 `1..=16`（`crates/metric-catalog/src/snapshot.rs:93`），
  且 `Snapshot::model()` 只要求 `model.referenced_tables().len() == self.sources.len()`
  （`snapshot.rs:251-253`）——即「引用的表数必须等于声明的来源数」，多源已是被允许的形状。

### A.2 需要新建/改造的组件

#### A.2.1 SourceBindings 多源映射（物理表名映射）

现状：`SourceBinding { catalog_index, logical_name, source }`（`crates/metric-compiler/src/lib.rs:172-177`），
`SourceBindings::as_slice()` 返回 `&[SourceBinding]`（`lib.rs:163-170`）。
`emit_doris` 按 `sources` 顺序取 `logical_name` 作为表名（`emitter.rs:86-94`），
`emit_doris_for_table` 只接受「唯一源 + 一个物理名」（`emitter.rs:96-111`）。

需要新建：

1. **物理表名映射**：从「一个 `(logical, physical)` 对」改为「`catalog_index → physical` 的映射」。
   建议签名 `emit_doris_for_tables(&self, target, &BTreeMap<usize, String>)`（键为 `catalog_index`），
   保留 `emit_doris_for_table` 作为单源特化（避免破坏 028/057 的既有断言），
   或新增 `emit_doris_for_bindings(&self, target, bindings: &[(String /*logical*/, String /*physical*/)])`。
2. **绑定顺序问题**：emitter 的 `SourceContext.tables` 是 `Enumerate<Iter<&str>>`，
   按**计划遍历顺序**（不是 `catalog_index` 顺序）消费表名（`emitter.rs:174-177`、`:285`）。
   多源下必须保证「计划遍历顺序」与「传入表名顺序」一致，否则会张冠李戴。
   今天单源下这个顺序问题被「恰好一张表」掩盖了。**这是最容易出错的隐藏坑，建议在多源切片里先加一个
   「遍历顺序 == catalog_index 顺序」的断言测试。**
3. `policy.rs:282` / `:321` 的 `format!("internal.readonly_lab.{}", self.table)` 要改为按映射取名，
   且物理名仍需 `physical.split('.').any(str::is_empty)` 校验（`emitter.rs:103`）。

#### A.2.2 跨表列合同核验

现状单表核验（`crates/metric-doris/src/policy.rs:307-312`）：

```
if table.name != self.logical { return Err(DENIED); }
if table.columns != self.columns { return Err(Error::Schema); }
```

配套的运行期核验（`policy.rs:366-382`）：查 `information_schema.table_options` 的 `TABLE_MODEL`，
再 `DESC internal.readonly_lab.{table}` 逐列 `describe()` 成 `Column`，
最后 `check_table(model, &columns, &self.columns)`（`policy.rs:432-443`）：
`"DUP"` 且列完全相等才通过，`UNI`/`AGG` 报 `DataLoss`，其它报 `MissingSourceFact`。
`describe()` 只接受 `bigint` / `datetime(6)` / `date` / `decimal(...)`（`policy.rs:390-407`）。

多源推广需要：

- `self.columns: Vec<Column>` → `Vec<Vec<Column>>` 或 `BTreeMap<usize, Vec<Column>>`；
  `target.columns: BTreeMap<SourceColumn, bool>` 已经是 `(源序号, 列序号)` 键（`backend/mod.rs:39`），
  `bind()` 当前只写 `(0, index)`（`policy.rs:99-103`、`:130-137`），多源下要按源序号写。
- **每张表独立要求 `TABLE_MODEL == "DUP"`**。这一点对多源尤其关键：JOIN 的语义正确性依赖两侧都是明细表；
  若任一侧是 `UNI`/`AGG`，JOIN 会放大或丢失行，现有 `DataLoss` 判定需要从「单表」升级为「任一表失真即拒」。
- 跨表**列名冲突**：JOIN 后同名列在 DataFusion schema 里会带 qualifier；
  emitter 用 `t{position}.{列}` 起别名（`emitter.rs:291`）能规避 SQL 层冲突，
  但 `requirements.rs:174-188` 的 `SourceBindings::Sql` 匹配依赖 `scan.table_name.to_string() == source.logical_name`，
  **同名表（同一张表 JOIN 自己）会匹配错**。定义层已禁止「ON 的两端必须来自不同的表」（`sql_source.rs:358-360`，
  指 qualifier 不同），但**没有禁止两张同名物理表**。建议在多源切片里显式拒绝「同一 `catalog_index` 被两个
  `SourceBinding` 引用」或「两个 binding 的 `logical_name` 相同」。
- `target.grain: BTreeMap<usize, bool>` 已是多源形状，但 `bind()` 只写 `0`
  （`policy.rs:96-98`、`:127-129`）。多源下**每张表都要有 grain 声明**，
  且「JOIN 后粒度」需要新语义（是左表粒度？笛卡尔放大后的粒度？）。**这是多源里最难定义的一条**，
  现有 `ItemsBinding.grain: Option<bool>` 的三态（`Some(true)` 保真 / `Some(false)` 已损失 / `None` 未知）
  在多表 JOIN 下无法表达「JOIN 引入的重复行」。

#### A.2.3 跨表保真 / 来源身份核验

现状单表身份核验：`Registered::check_identity(database_id, table_id)`
（`crates/metric-doris/src/registered.rs:133-139`），配套 `verify()` 用
`SELECT DATABASE_ID,TABLE_ID FROM information_schema.metadata_name_ids WHERE ... TABLE_NAME='{self.table}' LIMIT 2`
并要求**恰好一行**（`policy.rs:352-365`，`let [Ok((database_id, table_id))] = ids.as_slice()`）。

多源推广需要：

- `RegisteredBinding.contract: Contract`（`registered.rs:41-48`）→ `Vec<Contract>`；
  `Contract.path: [String; 3]` 是单表三段路径（`registered.rs:19`），
  `Registered::table()` 直接取 `path[2]`（`registered.rs:124-126`）。
- `verify()` 改为逐表查询，且**每表都要「恰好一行」**；任一表身份漂移 → `Error::Schema`。
- `RegisteredBinding::validate()`（`registered.rs:72-120`）当前要求
  `catalog == "internal"`、`database == "readonly_lab"`、`model == "DUP"`、
  **全列 `native_type == "bigint"` 且 `mapped == "int64"`**、列名唯一、`self.columns` 键集合与合同列名集合相等。
  多源下需要决定：是否仍要求全部表都在 `internal.readonly_lab`？是否仍要求全 BIGINT？
  跨表类型一致（例如 JOIN 键两侧类型必须相同）需要新增核验。

#### A.2.4 许可模型

**（a）「已批准计划」怎么表达与比对**

现状是「编译 → 与已批准计划全等比较 → 发射」：

- 固定路径：`policy.rs:313-320`
  ```
  let plan = compile(request).map_err(|_| Error::InvalidRequest)?;
  let fixed = self.approved.iter().any(|(_, approved)| {
      plan.logical_plan() == approved.logical_plan()
          && plan.output_schema() == approved.output_schema()
  });
  if !fixed && matches!(permission, Permission::Fixed) {
      return Err(Error::Rejected(Reason::UnverifiedCombination));
  }
  ```
- 登记来源路径：`policy.rs:271-281`，与 `registered: &[CompileRequest]` 逐个 `compile()` 后做同样的
  `logical_plan()` + `output_schema()` 全等比较；**登记来源路径没有 dynamic 回退**
  （`prepare_registered` 不接受 `Permission`），所以受管临时 SQL 在登记来源上仍必须匹配登记计划
  ——`Ticket.registered` 注释明确写了这一点（`crates/metric-catalog/src/store/managed/query.rs:59-60`
  「登记来源的临时 SQL 必须匹配其中之一」）。
- 动态路径：`policy.rs:332-334`，`!fixed` 时改走 `supports_dynamic(&candidate.report)`
  （`policy.rs:24-59`）的**类型化操作白名单**。

多源下需要：

- `self.approved: Vec<Permit>`（`policy.rs:73`）是「模型内置许可计划」，来自 `model.approved()`
  （`policy.rs:92`）。多源模型的许可计划数量会**组合爆炸**（N 张表 × M 个 JOIN 形状 × 过滤组合），
  逐个枚举不现实。**建议改为「规范计划指纹」**（见 A.3）。
- 能力白名单从 `scans == 1` 扩展：`policy.rs:58` 与 `registered.rs:169`；
  并把 `InnerJoin` / `LeftJoin` 加入 `supports_dynamic`（`policy.rs:39-56`）与
  `registered::supports`（`registered.rs:158-167`）的白名单。
  注意 `registered::supports` 的白名单**不含 `Filter`**（`registered.rs:144-170`，
  任务背景已指出），而 `supports_dynamic` 含 `Filter`（`policy.rs:46`）。多源下这个差异需要 owner 明确：
  「登记来源是否允许行过滤」会直接决定 A.3 的崩法。
- `registered::supports` 的 `detail.sources.len() == 1` 条件（`registered.rs:162`、`:164`）
  语义需要重新定义：现在指「该聚合的输入来自单个源列」，多源下应改为「单个源**列**」而非「单张表」。

**（b）发射器单源前提**：见 A.1 #8 与 A.2.1。

**（c）血缘与 discovery**：多源血缘结构已存在（`Lineage.tables` + `sql_source/lineage.rs:48-55`），
`Snapshot::graph()`（`crates/metric-catalog/src/change.rs:94-103`）会 `model.lineage()` 再逐个
`trace_query()`。**多源不需要新血缘结构**，但需要确认
`change.rs:117-124` 的变更判定（`self.sources != candidate.sources` 或
`before.expressions["source"] != after.expressions["source"]` → `source_changed`/`Review`）
在多源下仍然合适——多源下「任一来源变更」应触发 Review，今天的比较是整体字符串比较，够用但偏粗。

**（d）结果序列化与限额**

- 行/字节限额在**结果侧**逐行逐格扣减：`crates/metric-doris/src/numeric.rs:143-165`
  （`self.rows.len() >= self.limits.rows` → `Error::RowLimit`；
  `self.limits.bytes.checked_sub(size)` → `Error::ByteLimit`）。
  结果全量驻留内存：`rows: Vec<Vec<Option<ScalarValue>>>`（`numeric.rs:119-123`）。
- **JOIN 基数爆炸的暴露面**：限额只约束**返回行**，不约束 Doris 侧的中间结果。
  服务端会话强制 `sql_select_limit = i64::MAX`、`default_order_by_limit = -1`
  （`policy.rs:415-419` 的 `check_session`），即**不依赖服务端截断**。
  唯一保护是 `query_timeout`（`policy.rs:170-171` 的 `timeout()`，
  会话侧 `crates/metric-doris/src/metadata.rs:105` 的 `SET query_timeout`）。
  **多表 JOIN 下这是真实的资源风险**：中间结果可以远大于 `limits.rows`，Doris 侧内存不受我们约束。
- 取消原语**已存在且与源数无关**：`CancelHandle` / `Control`
  （`crates/metric-doris/src/control.rs:15-49`），`Control::check()` 在 `try_recv` 到信号时返回
  `Error::Cancelled`。多源不需要新取消原语。
- 响应体另有 256 KiB 上限：`crates/metric-api/src/catalog/managed.rs:442-445`
  （`bytes.len() > MAX_REQUEST_BYTES` → `DorisError::ByteLimit`）。
- 输出类型白名单：`numeric.rs:126-135` 只接受 `Int64 | Decimal128 | Date32`，多源不改变这条。
- **建议新增**：多源切片应显式引入「JOIN 基数上界」判定（例如要求 JOIN 键在一侧唯一，
  或要求部署配置声明 `max_join_rows`），否则「受管临时 SQL 多表只读」在 Doris 侧不可控。

#### A.1.1 补充：任务背景未列出的额外单源拒绝点（本轮新发现）

| # | 位置 | 现状 | 影响 |
|---|---|---|---|
| 15 | `crates/metric-catalog/src/store/managed.rs:170-172` | `Deployment::verify()`：`let [source] = snapshot.sources.as_slice() else { return Err(Error::Binding); };` | **目录/部署层的单源硬门**。被 `published()`（`store/managed/discovery.rs:91`）、`admit()`（`store/managed/query.rs:242-246`）、发布（`store/managed/publish.rs:225`）共同依赖。**多源必须先改这里，否则受管路径在到达 Doris 之前就被拒** |
| 16 | `crates/metric-catalog/src/store/managed/publish.rs:243-247` | `let [declared] = snapshot.sources.as_slice() else { return Err(Error::Binding); };` 随后 `deployment.binding(&declared.id, declared.version)` + `self.authorize_source(declared)` | 发布路径的单源假设，且只对**一个**来源做 `authorize_source` |
| 17 | `crates/metric-catalog/src/store/managed.rs:332-337` | `authorize_managed`：`deployment.sources().any(\|binding\| self.principal.sources.contains(&binding.reference))` —— **any 而非 all** | **多源下的授权漏洞**：写路径 `Principal::authorize` 要求**全部**来源被授予（`crates/metric-catalog/src/snapshot.rs:117-136`），但受管读/执行路径只要求**任一**来源。多源必须改成「快照的全部来源都被授权」，否则持有一个来源权限的主体可读/执行 JOIN 了未授权来源的模型 |
| 18 | `crates/metric-doris/src/models.rs:39-43` | `Model::approved()`：`let [table]: [Table; 1] = request.catalog.tables.try_into()...` | 内置许可模型（`Model::Items` 等）单表；多源模型的 `approved` 需要新形态 |
| 19 | `crates/metric-compiler/src/planner.rs:145-152` | `direct` 模式 `let [source] = sources.try_into().map_err(\|_\| CompileError::internal("单表来源绑定数量错误"))?` → `SourceBindings::Direct` | 说明 **`Direct` 变体在结构上就是单源**，多源**只能**走 `SourceBindings::Sql`（`planner.rs:150-152`）。这与任务背景一致，但值得写进结论：多源不是「扩展 Direct」，而是「让 Sql 变体走通生产路径」 |
| 20 | `crates/metric-compiler/src/backend/requirements.rs:281-283` | `if join.filter.is_some() \|\| join.on.len() != 1 { detail.operation = Operation::Unknown; }` | JOIN 只接受「单个等值 ON、无 join filter」，与定义层 `sql_source.rs:348-355` 的约束一致。多源下若要支持复合 ON 键，需要同步放宽这里 |
| 21 | `crates/metric-server/src/binding.rs:57-68` | `Managed { discovery, quota, workspace, source, source_version, bindings, registered }` —— 部署配置是**单个** `source` + `source_version` | 部署配置形态是单源；`Deployment::new` 也只接受一个 `source`（`store/managed.rs:52-76`），多来源只能靠 `Deployment::registered()` 追加登记来源（`:79-108`） |

#### A.2.5 目录/部署层（补充组件）

多源不只改 Doris 侧，还需要改**目录部署模型**：

- `Deployment.sources: BTreeMap<(String, i64), SourceBinding>`（`store/managed.rs:39-42`）**已经是多源容器**，
  `Deployment::registered()` 可追加（`:79-108`），`source_ids()`（`:131-136`）与 `deployed()`（`:139-162`）
  已是多源形状。**好消息：容器不用改，要改的是 `verify()` 的单源解构（`:170-172`）与 `publish.rs:243-247`。**
- `metric.bindings` 表按 `(workspace, source_id, source_version, version)` 存 `fingerprint`
  （`store/managed.rs:296-301` 的 `SELECT`，`publish.rs:364` 的 `INSERT`）——多源下每张表一条，
  发布时需要**逐源**核对 `expected_binding_version`（现在只有一个 `expected_binding_version`，
  `publish.rs:250-254`）。**这是发布合同的结构性变更**：`specs/040-managed-publications/spec.md:9`
  的请求体 `revision,expected_publication,expected_binding_version` 需要变成数组。
- `Publication` 结构体有单一 `source_id` / `source_version`（`store/managed.rs:291-293`，`#[serde(skip)]`）
  与 `binding_version`（`:281`）；`admit()` 依赖它选 reader
  （`crates/metric-api/src/catalog/managed.rs:418-425` 用
  `(publication.source_id, publication.source_version, publication.binding_version)` 三元组取 reader）。
  **多源下 reader 的选择键必须变成集合。**

### A.3 与「许可判定 / 策略注入解耦」的顺序依赖

#### A.3.1 多表 + 行过滤在现行全等比较下为什么必然崩

现行判定链（`crates/metric-doris/src/policy.rs:313-334`）：

1. `compile(request)` 得到 `CompiledQuery`；
2. 与 `self.approved`（内置许可计划）或 `registered`（当前发布的全部登记查询）做
   **`logical_plan()` + `output_schema()` 全等比较**（`policy.rs:314-317`、`:272-278`）；
3. 全等 → 发射；不等且 `Permission::Fixed` → `UnverifiedCombination`；
   不等且 `Permission::Dynamic` → 改走 `supports_dynamic` 类型化白名单（`policy.rs:332-334`）。

**常量在比较范围内**：028 明确「相同输出的其他计算、**常量**或排序被拒」
（`specs/028-doris-execution-policy/spec.md:14`）。因此每一个过滤字面量都产生一个不同的逻辑计划，
已批准集合必须**枚举所有过滤取值**。这一点在单表下已经勉强可行（受管登记查询 ≤16 条，
`crates/metric-catalog/src/snapshot.rs:94`）。

多表下这个集合变成**笛卡尔积**：

```
已批准计划数 ≈ (JOIN 形状: 表对 × INNER/LEFT × 键方向)
            × (过滤列组合)
            × (过滤字面量取值)
            × (分组键组合)
            × (度量组合)
```

而 `registered` 的上界是快照的 `queries`（≤16），`self.approved` 是编译期固定的 `Vec<Permit>`
（`policy.rs:73`、来源 `policy.rs:92` 的 `model.approved()`）。**两者都无法承载多表 + 行过滤的组合空间**，
所以「多表 + 行过滤」在全等比较下**必然**退化成「几乎所有查询都被拒」或「需要人工登记海量计划」。

**更硬的崩点：策略注入无处可放。** 现行链路里**根本没有策略注入点**——
`prepare_with` 直接 `compile(request)` 原始请求再比较（`policy.rs:313`）。
若将来要注入行过滤/列掩码：

- 注入在比较**之后** → 实际执行的计划 ≠ 已批准计划，「许可」名存实亡，审计也无法复核；
- 注入在比较**之前** → 注入的谓词成为计划的一部分，被批准的必须是「已注入策略的计划」，
  于是**每个用户 × 每条策略**都要有一份已批准计划，组合爆炸比多表本身更严重。

**还有一个已存在的实证**：`registered::supports` 的白名单**不含 `Filter`**
（`crates/metric-doris/src/registered.rs:144-170`），而 `supports_dynamic` **含** `Filter`
（`policy.rs:46`）。也就是说登记来源路径今天连**单表**行过滤都不允许。
`specs/057-dynamic-source-binding/spec.md:28` 写明「模型定义 filter 与查询 WHERE 均拒绝」。
**多表 + 行过滤在登记来源路径上今天是双重禁止。**

#### A.3.2 解耦后多源许可能否成立

**能成立，但需要一个新的判定对象。** 解耦后的形态：

| 阶段 | 判定对象 | 用途 |
|---|---|---|
| pre-policy | **规范计划指纹**（canonical plan fingerprint）：只含结构——来源集合、JOIN 类型与键、投影/聚合/分组形状、输出 schema；**不含**常量、**不含**策略注入的谓词 | 许可判定（是否属于已批准形状） |
| post-policy | 注入行过滤/列掩码后的完整计划 | **仅用于执行与审计**，不再参与许可判定 |

这样：

- 已批准集合只需枚举**结构形状**（多表下仍然可控：表对 × JOIN 类型 × 分组/度量组合），
  过滤常量不再进入指纹 → 组合爆炸消失。
- 行过滤/列掩码在 post-policy 注入，审计记录「注入后的实际计划 + 注入的策略标识」，
  许可与执行各有一条可复核的证据链。
- 多源许可能够成立，因为 `scans >= 2` 的形状可以被指纹白名单覆盖，
  不需要「每个 JOIN 基数 × 每个过滤值」都登记。

**代价 / 需要 owner 拍板的点**：

1. 指纹的**规范化**必须稳定：DataFusion 的 `LogicalPlan` 相等性对表达式顺序、别名、
   常量折叠敏感。现有全等比较直接用 `plan.logical_plan() == approved.logical_plan()`
   （`policy.rs:315`），解耦后需要自己定义「规范化」——**这是一个新的、可被绕过的安全边界**，
   规范化写错等于放宽许可。
2. 指纹必须覆盖**来源身份**（哪张物理表、哪个 `catalog_index`），否则「同形状但换了表」会被误判为已批准。
   现有 `Deployment::verify` 的 `fingerprint`（`store/managed.rs:164-179`）是**绑定配置指纹**
   （`metric.bindings.fingerprint`，`publish.rs:98`），**不是计划指纹**——两者不要混淆。
3. 审计要新增「post-policy 实际计划」的记录位；今天 `metric.events` 只存
   `action/outcome/name/revision/publication/source_id/source_version/binding_version/query_id/reason/duration_ms`
   （`crates/metric-catalog/governance.sql:8-25`），**没有计划或策略字段**，需要扩列或另立表。

#### A.3.3 建议的先后顺序与理由

**建议：口径端点（B） → 解耦（pre-policy 指纹） → 多源路线一 → 多源路线二。**

理由：

1. **口径端点先做**：纯只读，不触碰任何执行许可断言，不改 `scripts/check.py` 的执行门禁；
   且它是平台接入的前置（平台今天零后端 HTTP 客户端，见 B.5）。风险最低、收益最广。
2. **解耦必须在多源之前**：如 A.3.1 所述，多表 + 行过滤在全等比较下必然崩。
   如果先做多源再解耦，会先写一套「多源的全等比较」然后立刻作废，
   并且中途会产出一批「已验收但马上要 supersede」的多源断言。
3. **路线一先于路线二**：路线一（受管查询）不放开用户 SQL 语法，JOIN 形状由已发布模型的
   `source` 决定，攻击面只有「模型作者」；路线二放开 `check_shape`（`query.rs:273-281`），
   攻击面扩大到「任何持 `dynamic_sql` 的执行者」，且直接决定 Doris 侧 JOIN 基数。
4. **反例（不建议的顺序）**：先做多源路线二。会在解耦缺失的情况下同时放开
   「多表」和「用户可控 SQL」，且必须立刻 supersede 047b（`specs/047b-dynamic-sql-policy/spec.md:11`
   「仍拒绝动态多源」）与 047a H4714（`specs/047a-sql-console/spec.md:48`），
   评审面最大。

### A.4 对既有规格与验收的影响

#### A.4.1 逐切片影响

| 切片 | status | 相关条款（file:line） | 多源下的处置 |
|---|---|---|---|
| **028** `028-doris-execution-policy` | implemented | `spec.md:9`「`CompiledQuery::emit_doris_for_table` 对**单个指定逻辑表**在生成阶段绑定物理表」；`spec.md:13` H2801「只允许单段物理名、**唯一逻辑表**与固定列合同」；`spec.md:14` H2802「相同输出的其他计算、**常量**或排序被拒」 | **必须 supersede 或收窄**。`emit_doris_for_table` 的单源前提（`emitter.rs:102-109`）与 H2801 的「唯一逻辑表」是硬合同。建议：**保留** `emit_doris_for_table` 语义不变（单源特化），**新增**多源发射入口与新验收，避免重写 028 已验收行为 |
| **030** `030-doris-query-api` | implemented | `spec.md:9`「只执行 028 许可的三个计划」；`spec.md:13`「无多租户、公开网络、持久任务、连接池、**任意 SQL 或新计划**」 | 独立查询路径（`--enable-query`）**建议不动**。多源只在受管路径落地，030 保持原合同 |
| **040** `040-managed-publications` | implemented | `spec.md:5`「`METRIC_MANAGED_CONFIG` 指定**一个**工作区 `workspace`、逻辑来源 `source`、`source_version` 与 `bindings` 数组」；`spec.md:9` 请求体 `revision,expected_publication,expected_binding_version`（**单个** `expected_binding_version`）；`spec.md:14`「发布和回滚均先复验版本、上游权限、登记查询、内置完整许可、明细保真…」 | **需要改合同**：发布请求体的 `expected_binding_version` 要变成**按来源的数组/映射**（对应 `publish.rs:243-254` 的单源解构与 `metric.bindings` 的 `(workspace,source_id,source_version,version)` 主键）。这是**破坏性 API 变更**，需 owner 评审 |
| **041** `041-service-governance` | implemented | `spec.md:5`「`models` 是允许的模型名称数组，`discover` 允许列举，`read` 允许读取定义和血缘」「工作区、模型和来源同时匹配才可执行」；`spec.md:17`「不涉及 … 跨引擎或新的 SQL 许可」 | **需要改**：`authorize_managed` 的 any→all（`store/managed.rs:332-337`）属于授权收紧，不破坏 041 语义但需要新验收；`spec.md:17` 的「不涉及新的 SQL 许可」在路线二下需要 supersede |
| **047a** `047a-sql-console` | implemented | `spec.md:36` `GET /published/{name}` 合同；`spec.md:37` `POST /sql/{id}`「只允许对**单个已发布语义模型**的一条消费 SELECT」；`spec.md:48` H4714「解析单模型 SELECT，拒绝物理库限定名、DDL、DML、**JOIN**、多语句、非法字段和隐藏源列」 | 路线一：**不改**（JOIN 仍由定义层表达，消费语法仍单 FROM）。路线二：**必须 supersede H4714**，直接或间接断言 `crates/metric-compiler/tests/console.rs:11` 的 `"SELECT region FROM stock JOIN other ON true"` |
| **047b** `047b-dynamic-sql-policy` | implemented | `spec.md:11`「动态许可扩展已发布模型上的**单表**分组和全局聚合…**仍拒绝动态多源**、未经许可的窗口和未知运算」；`spec.md:13-16` H4721—H4725 | **路线二必须 supersede**「仍拒绝动态多源」这句。路线一不需要（动态多源仍拒绝，只是受管查询可以多源）。**这是本任务里最需要 owner 明确的一条**：047b 的「动态多源」指「动态（临时 SQL）路径下的多源」，与「受管登记查询的多源」是两件事，spec 文字没有区分 |
| **057** `057-dynamic-source-binding` | **draft** | `spec.md:3`「单次发布和查询仍只允许**一个来源**」；`spec.md:13`「禁用筛选、计算键、排序、窗口、**JOIN**、近似、本地补偿及未知节点」；`spec.md:28`「JOIN、窗口、排序、近似、本地补偿与未知节点拒绝」「模型定义 filter 与查询 WHERE 均拒绝」 | **draft 状态，改动成本最低**。但注意 `spec.md:26` P6「保持 `draft`…流程状态不视为审批」，且 `spec.toml` 的三个验收 `pending = false`、测试已存在（`crates/metric-doris/src/tests.rs` 的 `registered_plan_policy`、`crates/metric-cli/tests/catalog/governance/registration.rs` 的 `registered_permissions`/`registered_execution`）。登记来源的多源需要**新 policy 版本**（现在只有 `bigint_v1`，`registered.rs:11`、`:73`） |
| **002/021/022/023**（sql-source 系列） | implemented | 定义层 source 的 JOIN/CTE/UNION 合同 | **不需要改**。多源正是靠这些已验收能力；`sql_source.rs:126-141`、`:335-362` 的「最多一次 INNER/LEFT 单等值 JOIN」限制**建议保留**（多源的第一版不需要放开） |

#### A.4.2 会被打破的断言位置（grep 核实）

**`scripts/check_compose.py`**（343 行）：

- `:253` `(shifted, 422, 'POLICY_BLOCKED', 'fixed')` —— **计划全等断言**：把登记 SQL 的日期
  `2024-03-03` 换成 `2024-04-03` 后，`fixed` 身份必须被 `POLICY_BLOCKED` 拒。
  **解耦（pre-policy 指纹）后这条会失效**（常量不再进指纹）。
- `:254-256` 窗口函数 `RANK() OVER (...)` → `422 POLICY_BLOCKED`（`tester` 身份）—— 动态白名单断言，
  多源下若白名单扩展需同步。
- `:218`、`:225`、`:230`、`:233`、`:237`、`:241` —— `dynamic_queries` 的具体行值/schema 断言
  （`H4721`/`H4722`），多源下若样例模型变多表需重算。
- `:267` `self.assertEqual(self.api('published')['models'], [])` —— 撤销后列表为空。

**`crates/metric-doris/src/tests.rs`**：

- `:67` `assert_eq!(observed, include_str!("models/expected.txt"))` —— **golden 文件**，
  内置模型的发射 SQL + params 全文比对。多源下若任何内置模型变多表，此文件必须重生成。
- `:83-86`（`checks_plans_and_lineage` 前置段）日期常量变更 → `UnverifiedCombination`。
- `:117-118`（`dynamic_plan_policy`）动态查询在 `prepare`（Fixed）下 → `UnverifiedCombination`。
- `:150-155`（`dynamic_plan_policy`）`RANK() OVER` → `UnverifiedCombination`。
- `:359-362`（`preflight_all_queries`）追加 `WHERE category > 101` → `UnverifiedCombination`。
- `:386-392`（`restricts_source_binding`）`emit_doris_for_table(&target(), "other", "sales_detail")` → `ReadBlocked`。
- `:419-423`（`checks_plans_and_lineage`）断言 SQL 含
  ``FROM `internal`.`readonly_lab`.`sales_detail` AS t0`` —— **单表别名 t0**，多源下会出现 `t1`。
- `:426-438` 定义/常量变更（`price * quantity`→`price + quantity`、`cost >= 0`→`cost >= 1`、
  `DISTINCT buyer`→`buyer`）→ `UnverifiedCombination`。**解耦后这三条全部失效。**
- `:469-473` 追加 `DESC` → `UnverifiedCombination`。
- `:733-741`（`executes_bound_queries`）表权限撤销 / 换成 `items` 表 → `ReadBlocked`。
- `:964-973`（`registered_plan_policy`）断言含 ``FROM `internal`.`readonly_lab`.`sale_detail` ``。
- `:978-996` 登记计划违反许可形状（含 `WHERE bucket > 1`）→ `UnverifiedCombination`。
- `:999-1007` **未登记的临时 SQL 形状合法但必须匹配登记计划** → `UnverifiedCombination`。
  这条正是「登记来源路径没有 dynamic 回退」的断言（对应 `policy.rs:271-281`）。

**其他**：

- `crates/metric-compiler/tests/console.rs:11` —— `"SELECT region FROM stock JOIN other ON true"` 必须报错（H4714）。
- `crates/metric-compiler/tests/sql_source.rs:275-300`、`:339`、`:571` —— 定义层 JOIN 的**负例**清单
  （`RIGHT JOIN`、`CROSS JOIN`、`FULL JOIN`、`USING`、`NATURAL JOIN`、多 JOIN、复合 ON、
  非等值 ON、LATERAL、表函数、自连接）。**多源第一版建议全部保留**，`sql_source.rs:335-362` 不放宽。
- `crates/metric-compiler/tests/model.rs:18-21` —— 定义层 JOIN 的血缘正例（已支持多源血缘）。
- `crates/metric-catalog/src/tests.rs:120` —— `actor.definition("sales_metrics") == Err(Error::Forbidden)`
  （read 许可位断言，与多源无关但改授权时需注意）。

#### A.4.3 是否必须 supersede 047b

**分路线回答：**

- **路线一（受管查询多源）**：047b 的「仍拒绝动态多源」**不需要 supersede**。
  047b 约束的是「动态（临时 SQL）执行许可」，路线一保持动态路径单源。
  但 047b `spec.md:11` 的「动态许可扩展已发布模型上的**单表**分组和全局聚合」在多源模型上会变成
  「动态许可在多源模型上只允许单表形状」——**语义需要澄清但不必 supersede**。
- **路线二（受管临时 SQL 多表只读）**：**必须 supersede** `spec.md:11` 的「仍拒绝动态多源」，
  并同步 supersede 047a `spec.md:48` H4714 的「拒绝 JOIN」。
- 无论哪条路线，**028 `spec.md:13` H2801 的「唯一逻辑表」与 057 `spec.md:3` 的「一个来源」都要处理**
  （028 建议收窄而非 supersede；057 是 draft，直接改）。

### A.5 两条路线的代价差异

| 维度 | 路线一：为**受管查询**（编译后的受管查询）支持多源 | 路线二：为**受管临时 SQL**（多表只读）支持多源 |
|---|---|---|
| 用户可见变化 | 无。消费语法仍单 FROM、无 JOIN（`query.rs:273-281` 保持） | 有。放开 `check_shape` 的 FROM/JOIN 白名单，或让临时 SQL 能引用多源模型 |
| 谁决定 JOIN 形状 | **模型作者**（定义层 `source`，`sql_source.rs:335-362` 已限制为一次 INNER/LEFT 单等值） | **执行者**（持 `managed.sql` + `managed.dynamic_sql` 的身份，`store/managed/query.rs:124-143`、`:287`） |
| 需改的拒绝点 | #4 #5 #6 #8 #9 #10 #11 #12 #15 #16 #17 #18（`policy.rs` / `registered.rs` / `emitter.rs` / `store/managed.rs` / `publish.rs` / `models.rs`） | 路线一全部 **+** #1 #2（`query.rs:273-278`）**+** `registered::supports` 白名单加入 JOIN |
| 许可模型 | 已批准计划仍是「登记查询的全等」（`policy.rs:271-281`）；多源下登记查询数量仍 ≤16（`snapshot.rs:94`），**可控** | 动态白名单 `supports_dynamic`（`policy.rs:24-59`）必须容纳 JOIN + 多 scan；**这是新的攻击面** |
| 是否需要 pre-policy 解耦 | **不必须**（登记查询全等仍可行，只要多源模型的登记查询由作者枚举） | **必须**（用户可控 SQL × 多表 × 过滤常量，全等比较不可行，见 A.3.1） |
| 资源风险 | 中。JOIN 形状固定，Doris 侧中间结果可预期；仍需 `max_join_rows` 之类的上界 | **高**。执行者可控 JOIN 基数；限额只在结果侧（`numeric.rs:143-165`），服务端 `sql_select_limit = i64::MAX`（`policy.rs:415-419`），唯一保护是 `query_timeout`（`policy.rs:170-171`） |
| 需 supersede 的规格 | 028 H2801（建议收窄）、057 `spec.md:3`/`:13`/`:28`（draft，直接改） | 路线一全部 **+** 047b `spec.md:11`「仍拒绝动态多源」 **+** 047a `spec.md:48` H4714 |
| 需打破的测试 | `metric-doris/src/tests.rs` 的 `:419-423`（t0 别名）、`:964-973`（单表 FROM）、`:67` golden 文件、`publish.rs` 单源路径相关集成测试 | 路线一全部 **+** `crates/metric-compiler/tests/console.rs:11`、`scripts/check_compose.py:253`（若同时解耦） |
| 授权面变化 | `authorize_managed` any→all（`store/managed.rs:332-337`）——**收紧** | 同左，另需评审「`dynamic_sql` 身份是否允许触发多表 JOIN」 |
| 预估工作量（相对） | 1× | 2—3×（含解耦前置） |

**建议**：先做路线一，且**第一版只支持「定义层 source 的一次 INNER/LEFT 单等值 JOIN」**
（`sql_source.rs:126-141`、`:335-362` 的现有约束），不放开 `sql_source.rs` 的任何限制。
这样多源的实际形状空间很小，许可白名单可以枚举，路线一的「不必须解耦」判断才成立。

### A.6 风险与未核实

**已核实的风险**

1. **emitter 的表名消费顺序**（`emitter.rs:174-177`、`:285`）与 `catalog_index` 顺序不一定一致。
   单源下被「恰好一张表」掩盖；多源下可能张冠李戴。**建议多源切片的第一件事就是加
   「遍历顺序 == catalog_index 顺序」的断言。**
2. **`SourceBindings::Sql` 的 TableScan 匹配按 `logical_name`**（`requirements.rs:177-180`），
   同名表（同一张表 JOIN 自己）会匹配错。定义层只禁止「ON 两端 qualifier 相同」
   （`sql_source.rs:358-360`），**没有禁止两张同名物理表**。
3. **JOIN 后粒度语义未定义**。`target.grain: BTreeMap<usize, bool>`（`backend/mod.rs:38`）是按源索引的，
   但「JOIN 引入的重复行」无法用现有三态（`Some(true)`/`Some(false)`/`None`）表达。
   现有 `check_table` 的 `DataLoss` 判定（`policy.rs:432-443`）只针对单表模型类型。
4. **授权 any→all 是收紧**，可能让现有身份在多源模型上从「可执行」变成「拒绝」——
   属于行为变更，需要在 evidence 里显式记录。
5. **`registered::supports` 不含 `Filter`**（`registered.rs:144-170`），
   `specs/057-dynamic-source-binding/spec.md:28` 明确「模型定义 filter 与查询 WHERE 均拒绝」。
   多源 + 行过滤在登记来源路径上是双重禁止，解耦不能自动解决「是否允许行过滤」这个 owner 决策。

**未核实（本轮未展开）**

- 未核实 `crates/metric-compiler/src/backend/requirements.rs` 在多表 JOIN 下
  `detail.sources` 的具体形状（`(table, column)` 集合基数），
  因此 `registered.rs:162`/`:164` 的 `detail.sources.len() == 1` 该如何重新定义**未确定**。
- 未核实 `crates/metric-doris/src/models/permits.rs` 与 `crates/metric-doris/src/models/*.json`
  的内置许可清单规模，无法判断多源内置模型的 `approved` 计划数量上界。
- 未核实 `metric.bindings` / `metric.publications` 的 SQL schema（`crates/metric-catalog/managed.sql`、
  `governance.sql`、`registry-history.sql`）在多源下是否需要迁移；
  已核实 `metric.events`（`governance.sql:8-25`）**没有计划或策略字段**，审计需要扩列或另立表。
- 未核实 `metric-interop`（`/v1/interop/assess`，`crates/metric-api/src/lib.rs:50`）
  是否也需要多源能力；本轮未读该 crate。
- 未核实 Doris 侧对多表 JOIN 的 `query_timeout` 行为（未实机验证）。

---

## B. 发布范围、只读、结构化口径端点改造面

### B.1 目标能力 vs 现状缺口（逐条核实）

目标：按 **publication + revision** 返回结构化口径——维度与度量（**含表达式**）、模型级 filter、
来源（source）、由表达式推导的时间口径（时间函数 + filter 时间条件）、版本标识。

#### B.1.1 现有端点（方法 / 路径 / 返回字段 / 所需授权）

| 端点 | 路由注册 | 处理 | 返回字段 | 所需授权 |
|---|---|---|---|---|
| `GET /v1/assets/published?after=` | `crates/metric-api/src/catalog.rs:67` | `catalog.rs:297-318` → `Session::published`（`crates/metric-catalog/src/store/managed/discovery.rs:42-127`） | `{"models":[{"name","publication"}]}`（`discovery.rs:100`、`:126`） | `authorize_managed`（`store/managed.rs:328-339`）+ `managed.execute` + `access.discover`（`discovery.rs:48-52`） |
| `GET /v1/assets/published/{name}` | `catalog.rs:68` | 同上，`name.is_some()` 分支（`discovery.rs:101-116`）→ `describe()`（`discovery.rs:130-157`） | `name, publication, revision`；**有 `read` 才加** `dimensions`（**仅名称数组**）、`measures`（**仅名称数组**）、`queries[].sql`；无 `read` 时 `queries` 只有 `name` | `authorize_managed` + `managed.execute` + `principal.model(name)`（`discovery.rs:58-60`）；`read` 决定是否含名称数组与 SQL（`discovery.rs:103`、`:131-135`、`:142-144`） |
| `GET /v1/assets/models` | `catalog.rs:42` | `catalog.rs:319-344` → `Session::list`（`store.rs:137-166`） | `{"models":[{name, head_revision}]}` | `principal.access` 的 `models` 过滤（`store.rs:138`）；**不按已发布过滤** |
| `GET /v1/assets/models/{name}/revisions/{revision}` | `catalog.rs:44` | `catalog.rs:355-363` → `Session::show`（`store.rs:168-177`） | `Revision`（含 `snapshot`，其中 `metric_view.definition` 是**不透明 YAML 文本**，`crates/metric-compiler/src/contract.rs:89-95`） | `principal.definition(name)` = `access.models` + **`access.read`**（`crates/metric-catalog/src/lib.rs:206-212`）；**不是发布范围**（草稿/历史均可读） |
| `GET /v1/assets/models/{name}/revisions/{revision}/lineage` | `catalog.rs:45-48` | `catalog.rs:358-360` → `Session::lineage`（`store/graph.rs:126-148`） | `VersionLineage{name, revision, graph: Lineage, upstream}`（`store/graph.rs:17-22`） | 同 `show`（`store/graph.rs:127` 调 `self.show(...)`，故需 `read`） |
| `GET /v1/catalog/objects/{target}` | `catalog.rs:56` | `catalog.rs:276-294` → `CatalogRead::Describe`（`store/managed/objects.rs:123`、`:170-204`） | `object_id, name, kind, version, status, fields[{role, ordinal, name, type, nullable}]` | per-object `describe` 位（`crates/metric-catalog/src/lib.rs:137-147`） |
| `GET /v1/catalog/external/{instance}/objects` | `catalog.rs:65` | `catalog.rs:271-274` → `external::respond` | `ExternalRef{..., payload, ...}`（`store/external.rs:1065-1080`），`payload` 含 `definition`/`dependencies`/`fields`（`provider.rs:557-567`） | `managed.external`（`sync.rs:383`）+ 可见性状态（`external.rs:1059`） |

#### B.1.2 哪些结构今天**完全读不到**（逐项）

| 目标字段 | 今天能否读到 | 依据 |
|---|---|---|
| 维度/度量**名称** | 能（需 `read`） | `discovery.rs:133-134`：`model.dimension_names()` / `measure_names()`（`crates/metric-compiler/src/lib.rs:260-274`） |
| 维度/度量**表达式** | **不能**（HTTP 层完全不可达） | 数据在内存里：`Lineage.expressions["dimension/{name}"]` 与 `["measure/{name}"]` 存的是**原始 YAML 表达式文本**（`crates/metric-compiler/src/lineage.rs:72-84`），但 `Lineage.expressions` 带 `#[serde(skip)]`（`lineage.rs:15-16`），**序列化时被丢弃**。唯一另一条路是 `GET .../revisions/{revision}` 的原始 YAML（需 `read`，且不是发布范围） |
| 模型级 **filter** | **不能**（HTTP 层不可达） | `Lineage.expressions["model/filter"]`（`lineage.rs:53-57`）同样被 `#[serde(skip)]` 丢弃。原始文本另存 `metric_view::MetricView.filter`（`crates/metric-compiler/src/metric_view.rs:31`），但该模块是**私有模块**（`lib.rs:7` `mod metric_view;`），`parse` 是 `pub(crate)`（`metric_view.rs:266`） |
| **source**（来源 SQL / 物理表） | **部分** | 血缘图有 `Lineage.tables: BTreeMap<String,String>`（`lineage.rs:12`），`VersionLineage.upstream` 暴露 `source`+`table`（`store/graph.rs:137-143`，`Mapping` 用 `#[serde(flatten)]` 展平 `Reference` + `Table`）；`Lineage.expressions["source"]`（`lineage.rs:52`）被 skip。**注意：`/lineage` 端点需要 `read`，且不是发布范围** |
| **时间口径**（时间函数 + filter 时间条件） | **完全不能** | 无任何端点暴露。类型化的时间操作只存在于 `CapabilityReport.details[].operation`（`crates/metric-compiler/src/backend/mod.rs:86-92`：`BusinessDate`/`DateTrunc(TimeGrain)`/`PeriodShift(TimeGrain)`/`DaysBefore(i32)`/`RunningSum(TimeGrain)`/`ClosingDay`），而 `CompiledQuery::assess_backend`（`mod.rs:245-251`）**需要 `BackendTarget`**，且没有任何 HTTP 端点调用它 |
| **版本标识**（publication + revision） | 能 | `published/{name}` 返回 `publication` + `revision`（`discovery.rs:100-102`）；`/lineage` 返回 `revision`（`store/graph.rs:135`）但**不含 publication** |
| **按 publication 限定**的结构化口径 | **不能** | `published()` 的 `describe()`（`discovery.rs:130-157`）是唯一按发布范围返回的入口，但它只输出名称数组与 `queries[].sql` |
| 登记查询的 **schema** | **不能**（HTTP 层） | `Snapshot.queries[].schema`（`snapshot.rs:62-68`）在 `Snapshot::validate()` 里被填充（`snapshot.rs:263-280`），但 `describe()` 不输出 |
| 草稿 vs 发布的区分 | `list` 不区分 | `Session::list`（`store.rs:137-166`）只按 `access.models` 与 `active_filter()` 过滤，`active_filter()` **只排除退役**（`store/lifecycle.rs:26-32`），**不按已发布过滤**（与任务背景一致） |

**关键结论**：结构化口径的数据**今天已经在内存里算出来了**（`Snapshot::graph()` →
`model.lineage()` → `Lineage.expressions`，`crates/metric-catalog/src/change.rs:94-103`），
只是被 `#[serde(skip)]` 挡住。**缺口是「序列化 + 授权语义 + 端点形态」，不是数据能力。**

### B.2 端点形态与 ADR-007 裁决点（关键）

#### B.2.1 ADR-007 决策 1 原文（逐字，行号已核实）

`docs/decisions/007-process-and-mode-boundaries.md`（共 116 行）：

- **:18**「平台与智能体层的能力（Genie Agents、Genie One、Genie Code、六个 Web 产品面、治理与目录页面）由**新增的平台模式**或**独立的 gateway 进程**承载，不并入 `metric-server` 现有的编译、查询、目录路由。」
- **:20**「现有 `metric-server` 的路由集合（`/v1/compile`、探活、`--enable-query`、`--enable-catalog [--enable-managed]`）保持不变，既有验收与合同不重写。」
- **:21**「需要平台能力时，另起进程（当前的 `genie serve`，或后续独立 gateway），通过 HTTP 合同调用后端；两层不互相链接代码。」
- **:22**「平台模式与 gateway 的具体形态（同一二进制的新模式，还是独立程序）由后续切片决定，本 ADR 只固定"不并入现有后端路由"这一条。」
- **:23**「**平台模式若采用，只承载非流式平台 API**：同步请求/响应的平台接口（配置、目录读、治理与非流式产品面接口）。流式事件、模型循环与长连接不进后端进程；聊天代理始终是独立进程（决策 2），与是否采用平台模式无关。」
- **:25-27**「代码层面：平台层（`src/genie/`、`web/`、`agents/`、`config/`）不进入 Rust crate 依赖图……平台层只通过 HTTP 合同访问后端，不链接任何 `metric-*` crate。」「部署层面：平台模式只是 `metric-server` 二进制里新增的一组路由，复用同一个构建产物与进程，它与平台层之间仍然只有 HTTP 合同。」
- **:92**「现有切片（001—063）的合同、验收与证据不需要重写；本 ADR 不改变任何已验收行为。」
- **:93**「后续任何跨层接入切片都要显式说明它落在哪个进程、是否触碰 query/catalog 互斥。」
- **:3**「草案 · 2026-12-26 · 待产品负责人与数据架构师会签 · 背景：metric_view 合并进 data_agent」
- **:116**「本 ADR 为草案，待产品负责人与数据架构师会签后生效。会签前不作为实现或排期依据。」

#### B.2.2 判断：新增只读路由是否被允许、是否需要显式 supersede

**判断：按字面不允许，需要显式 supersede 或修订；且 ADR-007 目前是草案，本身不构成排期依据。**

分三层：

1. **字面层（:20）**：`:20` 明确「现有 `metric-server` 的路由集合……保持不变」。
   在 `--enable-catalog` 里新增 `/v1/assets/published/{name}/definition` **就是变更该路由集合**。
   注意 `:20` 枚举的是「`/v1/compile`、探活、`--enable-query`、`--enable-catalog [--enable-managed]`」，
   并没有逐条列出 `/v1/assets/**`；但它绑定了 `--enable-catalog` 这个**模式**，
   而 catalog 模式的路由集合就是 `crates/metric-api/src/catalog.rs:41-84` 那一组。**新增路由落在该集合内。**
2. **范围层（:18）**：`:18` 的适用对象是「平台与智能体层的能力」并列举了
   「Genie Agents、Genie One、Genie Code、六个 Web 产品面、治理与目录页面」。
   口径只读端点**不是**这些能力之一，它是**后端目录合同的扩展**（与 055 的 `/v1/catalog/objects/{target}`
   同类）。因此有理由论证「不在 :18 的禁止范围内」。**但这是解释性判断，不是原文授权**，
   且 `:22` 说「本 ADR 只固定"不并入现有后端路由"这一条」——保守读法仍然禁止。
3. **效力层（:3、:116）**：ADR-007 是**草案**，「会签前不作为实现或排期依据」。
   因此严格说，它既不能作为「禁止」的最终依据，也不能作为「允许」的依据。
   **PM 需要先让 owner 会签或明确裁定**，否则任何落点决定都缺少依据。

**其他限制新增路由的 ADR-007 条款**：

- **:23** 平台模式「只承载非流式平台 API」——口径端点是同步请求/响应，**符合**。
- **:39-42**（决策 3）`--enable-query` 与 `--enable-catalog` 继续互斥；
  `:42`「该互斥来自已验收的授权假设（查询路由持共享令牌、目录路由持 PostgreSQL 凭据与受管工作区），
  解除互斥等于把两类凭据与故障域合并，属于破坏性变更，需另立 ADR」。
  **含义**：如果新端点落在「同一二进制的平台模式」（`:26`），该模式要读目录就必须持 PostgreSQL 凭据，
  于是变成「第三个持目录凭据的模式」——**不违反 query/catalog 互斥**（它不与 `--enable-query` 同时开），
  但需要 owner 确认「平台模式与 `--enable-catalog` 是否互斥」。**建议：平台模式与 `--enable-catalog`、
  `--enable-query` 三者互斥**，避免凭据/故障域合并。
- **:46-49**（平台侧凭据模型）平台不得持有查询共享令牌；最终用户身份必须透传到后端；
  `:49`「现状缺口：后端查询路由目前只有单一共享 Bearer，尚未支持按用户身份透传与逐用户授权。
  补齐这一能力……是独立切片；在它落地前，平台不得通过自建路径绕过，也不得把共享令牌当作用户身份使用。」
  **含义**：新端点若要给平台用，**授权仍必须由后端按身份判定**（今天的 `Principal` 是静态身份表，
  `crates/metric-catalog/src/lib.rs:184-213`、`:277-280` 的 `identities`），平台不得自行判定。
- **:76**（决策 5）「平台层不直接读写后端的元数据库；平台需要目录信息时走后端 HTTP 合同。」
  **含义**：**后端必须提供一个 HTTP 读口**——这从反面证明「纯 gateway 路线」不可行：
  gateway 不能直连 PostgreSQL，所以它仍要调后端某个路由。
- **:81**（口径权威）「**后端 metric view YAML 是口径的唯一权威**：维度、度量定义与来源
  （`source`、维度表达式、度量聚合、时间与过滤口径）以后端已发布模型为准。」
  **这一条直接支持本任务**：新端点正是把「后端唯一权威」暴露给平台的通道。
  `:83` 提到平台 `KnowledgeStore` 的 `column_values`（见 C.3）；`:86`「冲突检测、提示方式与版本协商的具体裁定**另立 ADR**」。

#### B.2.3 三种落点的对比与建议

| 落点 | 是否需 supersede ADR-007 | 代价 | 评价 |
|---|---|---|---|
| **(a) 新增 `/v1/assets/published/{name}/definition` 到 catalog 模式** | **需要**（`:20` 路由集合不变） | 最小：复用 `Session`/`Principal`/`Deployment`/`Snapshot`，复用 `published()` 的 PUBLISHED SQL（`discovery.rs:7-23`）与 `describe()` 的授权骨架 | 收益最高、风险最低，但需要 owner 批准修订 `:20`（或裁定「目录合同扩展不属于平台能力」） |
| **(b) metric-server 新增「平台模式」路由组**（`:26` 形态） | **不需要**（`:26` 明确「新增的一组路由」） | 中：需新增 CLI 开关（今天只有 `bind/mtls/allow_private_databases/enable_query/enable_catalog/enable_managed`，`crates/metric-server/src/main.rs:12-35`）、需持目录凭据、需与 `--enable-catalog`/`--enable-query` 互斥（`:39-42`）、需在 `:93` 要求下显式说明落点 | **合规性最好**。但会引入第三个持 PostgreSQL 凭据的模式，运维与授权面变宽 |
| **(c) 独立 gateway 进程** | **不需要** | **最大且今天不可行**：gateway 侧**完全没有** Principal/Session/Grants、PostgreSQL 目录访问、publication/revision 解析（证据见 B.5）；且 `:76` 禁止平台直读元数据库，所以 gateway 仍要调后端路由 → 回到 (a) 或 (b) | **不建议**。等于 (a)/(b) + 一层额外进程 |

**建议**：优先 **(a) + 显式 ADR-007 修订**（把「后端目录合同的只读扩展」与「平台能力」区分开，
在 `:20` 加一句「后端目录合同的只读扩展不在本条禁止范围内，但仍需独立切片与验收」）；
若 owner 不接受修订，则退到 **(b)**，并明确「平台模式与 `--enable-catalog`/`--enable-query` 三者互斥」。

### B.3 结构化提取

#### B.3.1 快照里的 definition 是不透明 YAML 文本（已核实）

- `MetricViewInput { name, definition: String }`，`definition` 是 Spark metric view 0.1 结构的 **YAML 文本**
  （`crates/metric-compiler/src/contract.rs:89-95`，doc 注释在 `:89`「定义体是Spark metric view 0.1结构的YAML文本，由绑定器解析」）。
- 快照持久化的是这个文本：`Snapshot.metric_view: MetricViewInput`（`crates/metric-catalog/src/snapshot.rs:79`），
  `Draft.definition: String`（`snapshot.rs:19`）。
- 上限：定义体 YAML 最大 64 KiB（`crates/metric-compiler/src/metric_view.rs:17` `MAX_DEFINITION_BYTES`）；
  维度/度量各最多 32 项（`metric_view.rs:19` `MAX_ITEMS`）。

#### B.3.2 后端是否已有可复用的解析/规范化入口

**有，但今天都是 `pub(crate)` 或私有模块，外部不可复用。**

| 入口 | 位置 | 可见性 | 产出 |
|---|---|---|---|
| `metric_view::parse(text) -> MetricView` | `crates/metric-compiler/src/metric_view.rs:266` | **`pub(crate)`**，且 `mod metric_view;` 是私有模块（`lib.rs:7`） | `MetricView { source: String, filter: Option<String>, dimensions: Vec<NamedExpr{name, expr}>, measures: Vec<NamedExpr> }`（`metric_view.rs:29-34`）——**这正是「定义层原始结构」** |
| `ValidatedModel::lineage() -> Lineage` | `crates/metric-compiler/src/lineage.rs:46` | **`pub`**，`pub mod lineage;`（`lib.rs:6`） | `Lineage { tables, fields, dependencies, expressions }`（`lineage.rs:10-17`），其中 `expressions` 是 `pub` 字段但带 `#[serde(skip)]`（`lineage.rs:15-16`） |
| `ValidatedModel::trace_query(&mut Lineage, name, text)` | `lineage.rs:105` | `pub` | 把登记查询的 where/having/qualify/group/order 节点加入 `dependencies`（`lineage.rs:120-146`），**不写 `expressions`** |
| `definition::BoundDefinition` | `crates/metric-compiler/src/definition.rs:41-48` | **`pub(crate)`**，`mod definition;` 私有（`lib.rs:5`） | `BoundDefinition { name, input: BoundSource, filter: Option<Expr>, dimensions: Vec<BoundField>, measures: Vec<derived::BoundMeasure> }`——**这是「编译/规范化后的结构」** |
| `sql::*`（`parse_statements`、`parse_source`、`for_each_expression`、`source_reference`、`bind_predicate`） | `crates/metric-compiler/src/sql.rs:136`、`:211`、`:457`、`:697`、`:801` | 全部 **`pub(crate)`**，`mod sql;` 私有（`lib.rs:11`） | SQL 解析与绑定工具 |
| `sql_source::*` | `crates/metric-compiler/src/sql_source.rs` | 私有（`lib.rs:12`） | 定义层 source 计划（`SourcePlan::Table/Select/Union`） |
| `CompiledQuery::assess_backend(&BackendTarget) -> CapabilityReport` | `crates/metric-compiler/src/backend/mod.rs:245-251` | **`pub`** | `CapabilityReport { target, semantic_profile, conclusion, details: Vec<Detail>, reasons }`（`mod.rs:226-232`），`Detail` 含 `phase/operation/sources/outputs/inputs/result/conditions/candidate/evidence/rule/reasons`（`mod.rs:186-202`） |
| `Snapshot::graph() -> Lineage` | `crates/metric-catalog/src/change.rs:94-103` | `pub(crate)`（metric-catalog 内部） | `model.lineage()` + 逐个 `trace_query()` |
| `Snapshot::model() -> ValidatedModel` | `crates/metric-catalog/src/snapshot.rs:242-261` | `pub` | 校验 + `referenced_tables().len() == sources.len()` |

**是否需要新增依赖：不需要。** YAML 解析已用 `yaml_rust2`（`metric_view.rs:8-10`），
SQL 解析用 datafusion 自带的 `sqlparser`（`sql_source.rs`/`sql.rs`）。`Cargo.lock` 无需变更。

**但需要新增 metric-compiler 的公开 API**，二选一（或都做）：

- **方案 1（最小）**：把 `Lineage.expressions` 显式序列化（新增一个 `Lineage::expressions()` 访问器或
  一个新的序列化结构），**不需要动 `metric_view` / `definition`**。
  产出 = 「定义层原始表达式文本」+ `source` + `model/filter`。
  代价：`Lineage` 今天用 `#[derive(Serialize)]`（`lineage.rs:10`），`expressions` 的 `#[serde(skip)]`
  是**刻意**的（055 合同，见 B.6）。**新增端点必须用独立响应结构，不要去掉 `#[serde(skip)]`**，
  否则会同时改变 `/lineage` 端点的响应体（破坏 039 血缘验收）。
- **方案 2（更完整）**：新增 `pub fn definition(&self) -> MetricView`（或 `pub struct DefinitionView`）
  暴露 `metric_view::parse` 的结果，把 `metric_view` 模块或该结构改为 `pub`。
  产出 = 完整的定义层原始结构（`source` / `filter` / `dimensions[{name, expr}]` / `measures[{name, expr}]`）。
  **这是最贴近目标能力的方案**，且与 `Lineage.expressions` 内容一致（`lineage.rs:52`、`:56`、`:74` 都是从
  `view` 取的），但更结构化（数组而非扁平 map）。

#### B.3.3 「定义层原始结构」vs「编译/规范化后的结构」

| 维度 | 定义层原始结构（`metric_view::MetricView` / `Lineage.expressions`） | 编译/规范化后的结构（`BoundDefinition` / `CompiledQuery` / `CapabilityReport`） |
|---|---|---|
| 内容 | `source` SQL 文本、`filter` 文本、每个维度/度量的 `expr` **原始文本** | 绑定后的 `Expr`、`BoundColumn`（含 `data_type`/`nullable`）、`SourcePlan`、逻辑计划、类型化 `Operation` |
| 可得性 | 已有（`metric_view.rs:29-34`、`lineage.rs:15-16`），只需公开 | 已有但需要 `BackendTarget`（`assess_backend`，`mod.rs:245`）或私有模块 |
| 忠实度 | **逐字保真**，与后端 YAML 唯一权威（ADR-007:81）一致 | 已规范化，**可能与 YAML 字面不同**（如常量折叠、类型提升、JOIN 重排） |
| 能否推导时间口径 | **不能直接**——只有文本，需要再解析 | **能**——`Operation::BusinessDate`/`DateTrunc(TimeGrain)`/`PeriodShift(TimeGrain)`/`DaysBefore(i32)`/`RunningSum(TimeGrain)`/`ClosingDay`（`mod.rs:86-92`）是类型化的 |
| 风险 | 文本可能含方言/大小写差异，平台侧若自行解析会**产生第二套语义**（违反 ADR-007:56「平台侧不得自行实现指标语义」） | 规范化规则变化会**静默改变口径输出**；且 `assess_backend` 是**引擎相关**的（Doris/Druid/PrestoDb，`mod.rs:16-21`），口径端点不应绑定引擎 |
| 055 冲突 | 原始定义文本正是 055 `spec.md:9` 明确禁止暴露的「定义」 | 类型化操作比「定义」更抽象，但仍是派生自定义的信息 |

**建议：返回「定义层原始结构」作为主体（逐字保真、与 ADR-007:81 的唯一权威一致），
时间口径作为**派生字段**单独给出，并显式标注「由后端推导，平台不得自行重算」。**

#### B.3.4 时间口径怎么推导（三种做法与代价）

| 做法 | 入口 | 代价 | 风险 |
|---|---|---|---|
| (a) 只给原始文本 | `Lineage.expressions` / `MetricView` | 零改动 | **不满足目标**（「由表达式推导的时间口径」需要后端给结论，否则平台要自己解析 = 第二套语义） |
| (b) 从 `CapabilityReport.details` 提取类型化时间操作 | `CompiledQuery::assess_backend`（`mod.rs:245-251`）→ 过滤 `Operation::BusinessDate \| DateTrunc \| PeriodShift \| DaysBefore \| RunningSum \| ClosingDay`（`mod.rs:86-92`），按 `Detail.phase`（`mod.rs:59-66`）区分 Row/PostAggregate | 需要对**每个登记查询**编译一次（`Snapshot::validate` 已经在发布时做过，`snapshot.rs:263-280`），并**需要一个 `BackendTarget`** | `assess_backend` 绑定引擎；口径端点应引擎中立。**建议新增一个 target-neutral 入口**（如 `CompiledQuery::operations()`，只跑 `requirements::collect`，跳过 `doris::assess`） |
| (c) 用 sqlparser 重新解析表达式文本 | `sql::parse_statements`（`sql.rs:136`）+ `sql::for_each_expression`（`sql.rs:457`）+ `sql::source_reference`（`sql.rs:697`） | 需把 `sql` 模块的若干函数改为 `pub` | 与 (b) 重复且更脆（文本 → AST → 语义，容易与编译器判定不一致） |

**模型级 filter 的时间条件**：`BoundDefinition.filter: Option<Expr>`（`definition.rs:45`）是 DataFusion `Expr`，
`filter.column_refs()` 已被用于血缘（`lineage.rs:58-60`）。类型化时间操作在 filter 中会表现为
`Phase::Row` 的 detail（`requirements.rs:287-300` 的 `LogicalPlan::Filter` 分支）。

**结论**：时间口径需要 **(b) 的 target-neutral 变体** = 新增一个 `pub` 入口返回
`Vec<(Phase, Operation, sources)>`。这是本任务里**唯一需要改动 metric-compiler 内部逻辑**的部分
（其余都是公开已有数据）。

### B.4 授权与审计

#### B.4.1 今天的许可位（核实结果：只有一个「定义」位）

**任务背景说「read 与 definition 是两个许可位」——核实后不准确。** 实际是**一个**位 `access.read`，
它 gate「定义读取」；另有 `access.discover`（列举）与 per-object 的
`reference`/`discover`/`describe`/`history`（`crates/metric-catalog/src/lib.rs:126-147`）。

| 许可位 | 定义位置 | gate 哪些动作（file:line） |
|---|---|---|
| `access.models: Vec<String>` | `lib.rs:129` | `Principal::model(name)`（`lib.rs:195-204`）→ 不在列表里返回 `Error::NotFound`。被 `show`（`store.rs:185`）、`history`（`store/managed.rs:375`）、`published`（`discovery.rs:59`）、`authorize_query`/`authorize_sql`（`store/managed/query.rs:116`、`:137`、`:206`）使用 |
| `access.discover` | `lib.rs:130` | `published` 列表（`discovery.rs:50`：`name.is_none() && !access.discover` → Forbidden）；`capabilities` 响应（`discovery.rs:37`） |
| **`access.read`** | `lib.rs:131` | **`Principal::definition(name)`（`lib.rs:206-212`）= `model(name)` + `access.read`**。被以下 gate：`show`（`store.rs:169`）、`check`（`store/graph.rs:151`）、`write`（`store.rs:276`）、`retire`（`store/lifecycle.rs:75`）、`lineage`（经 `show`，`store/graph.rs:127`）。另外 `published/{name}` 的 `describe()` 用 `read` 决定是否输出名称数组与 `queries[].sql`（`discovery.rs:103`、`:131-135`、`:142-144`） |
| `access.objects[].reference` | `lib.rs:140` | `Principal::authorize(&draft.sources)`（`snapshot.rs:117-136`）：写/读快照时要求**每个**来源被授予 |
| `access.objects[].discover` / `.describe` / `.history` | `lib.rs:142-146` | 055 的 `/v1/catalog/objects`（枚举）、`/v1/catalog/objects/{target}`（精确描述）、历史版本（`specs/055-unified-discovery/spec.md:7`） |
| `managed.execute` | `lib.rs:171` | `published`（`discovery.rs:50`）、`admit`（`store/managed/query.rs:182`）、`authorize_query`（`:108`）、`authorize_sql`（`:127`）、`authorize_scoped_sql`（`:71`） |
| `managed.sql` | `lib.rs:172` | `authorize_sql`（`query.rs:127`）、`authorize_scoped_sql`（`:71`）、`admit`（`:182`） |
| `managed.dynamic_sql` | `lib.rs:173` | `Ticket.dynamic_sql = name.is_none() && grants.dynamic_sql`（`query.rs:287`） |
| `managed.audit` | `lib.rs:177` | `Session::audit()`（`store/managed/governance.rs:379-391`）、外部实例审计（`sync.rs:462`）、同步审计（`sync.rs:295`） |
| `managed.historical` | `lib.rs:174` | `admit` 中按 publication 执行历史版本（`query.rs:216`） |
| `principal.write` | `lib.rs:188` | `write`（`store.rs:269`）、`check`（`store/graph.rs:152`）、`retire`（`store/lifecycle.rs:72`） |

`specs/041-service-governance/spec.md:5` 的原文与代码一致：「`discover` 允许列举，`read` 允许读取定义和血缘」。

#### B.4.2 新端点该用哪个许可位

**建议：复用 `access.read`，不新增许可位。** 理由：

1. `read` 的既有语义就是「读取定义和血缘」（`specs/041-service-governance/spec.md:5`），
   新端点提供的正是「已发布版本的定义结构」，语义完全落在既有定义内。
2. 新增许可位会扩大 `Access`/`Grants` 的配置面（`lib.rs:126-147`、`:165-182` 都是
   `#[serde(default, deny_unknown_fields)]`），需要 038/041 的身份配置迁移与新验收；
   而复用 `read` **零配置迁移**。
3. 但**必须叠加「发布范围」约束**：`read` 今天能读草稿与历史（`show` 不看发布状态），
   新端点必须走 `published()` 的 PUBLISHED SQL（`discovery.rs:7-23`），
   该 SQL 已包含「当前未撤销发布 + 部署绑定匹配 + 未退役」三重过滤
   （`discovery.rs:19-22`），并调用 `deployment.verify(&revision.snapshot, binding, Some(&fingerprint))`
   （`discovery.rs:91`）与 `verify_links`（`:92`）。**这一段可以直接复用，不需要新写。**

**需要新增的授权判定**（不是新许可位，是新判定）：

- `authorize_managed` 今天只要求 `deployment.sources().any(...)`（`store/managed.rs:332-337`）。
  口径端点应与 `Principal::authorize` 一致要求**全部**来源被授予（`snapshot.rs:117-136`），
  否则持一个来源权限的主体可读到 JOIN 了未授权来源的模型定义。
  **注意这与 A.2.5 的 any→all 是同一处改动，建议合并到同一 item。**

#### B.4.3 是否需要审计

**今天成功读不写审计。** 核实：

- `metric.events` 表结构（`crates/metric-catalog/governance.sql:8-25`）：
  `event_id, created_at, workspace, actor, action, outcome, duration_ms, name, revision, publication, source_id, source_version, binding_version, query_id, reason`。
  `action` 是**自由 text，无枚举约束**（`governance.sql:13`），`reason` 也是自由 text（`:24`）。
- 成功事件的写入点：触发器（`governance.sql:33-52`，覆盖 `revisions` 的 create/save、
  `publications` 的 publish/rollback、`admissions`/`completions` 的 admit/complete）、
  `retire`（`store/lifecycle.rs:144`）、`register`（`store/registration.rs:257`）、
  查询动作（`store/managed/governance.rs:217-221` 的 run/cancel/recover）、
  `revoke`（`store/managed/governance.rs:321-325`）。
- **失败**才写：`Session::record_failure`（`store/managed/governance.rs:393-405`），
  只写 `workspace, actor, action, outcome, duration_ms`（**无 name/revision/publication**），
  由 `crates/metric-api/src/catalog.rs:443-457` 在错误路径调用。
- `GET /v1/assets/audit` 读审计需 `managed.audit`（`store/managed/governance.rs:379-391`），
  只返回本工作区最近 100 条。

**建议**：

1. **口径读取应当审计**——它是「口径权威」的读取，且 ADR-007:47 要求「最终用户身份必须透传到后端，
   由后端按用户做行级过滤、列掩码与审计」。今天读不审计会让「谁读过口径」无痕。
2. **不需要新许可位**：`managed.audit` 是**读**审计的位（`governance.rs:380`），
   写入审计是后端内部行为，不需要额外授权。
3. **实现代价很小**：`metric.events` 的 `action`/`reason` 是自由文本，
   直接 `INSERT ... action='definition_read'`（或用 `record_failure` 的同形函数）即可，
   **不需要 schema 迁移**。但要注意 `governance.sql:27-30` 的两个唯一索引
   （`revoked_publications`、`query_transitions`）只约束特定 action，新增 action 不受影响。
4. 若要与失败审计区分，应新增一个 `record_read` 而非复用 `record_failure`
   （后者语义是失败，且不写 name/revision/publication）。

### B.5 版本协商

**后端今天没有任何版本 header。** 核实：

- 请求头只识别三种：`Authorization`（`crates/metric-api/src/catalog.rs:230-235`，`unique()` 要求**恰好一个**值，
  `catalog.rs:145-149`）、`Content-Type`（`crates/metric-api/src/lib.rs:72-78` 的 `is_json`）、
  `Idempotency-Key`（`catalog.rs:375`、`:420`，同样要求唯一）。
- 版本靠**路径前缀**：`/v1/assets/**`、`/v1/catalog/**`，且**已有 `/v2/assets/sql/{id}`**
  （`catalog.rs:69-70`），在 `submit` 里按前缀分派 `Submission::Scoped`/`Sql`/`Registered`
  （`catalog.rs:394-400`）。
- 库内格式版本：`metric.format` 的 `check_version(&[4, 5])`（`store/managed.rs:239`），
  `self.registry = ... == 5`（`:239`）；快照 `format: u32 = 1`（`snapshot.rs:11`）
  与 `compiler: "metric-compiler/<版本>/038"`（`snapshot.rs:12`），
  `Snapshot::check_size` 校验二者（`snapshot.rs:225-231`）。
- 055 的格式门禁：未启用格式返回 404（`specs/055-unified-discovery/spec.md:19`）。

**新响应形状的版本化建议**：

1. **首选：独立路径 + 响应内 `format` 字段**。例如
   `GET /v1/assets/published/{name}/definition?publication=N`，
   响应含 `{"format": 1, "name", "publication", "revision", "binding_version", "definition": {...}}`。
   路径前缀保持 `/v1`（不引入 `/v2`，避免与 `/v2/assets/sql` 的语义混淆），
   形状版本靠响应内的 `format` 整数，**与 `Snapshot.format`（`snapshot.rs:11`）的既有做法一致**。
2. **不要加版本 header**：后端今天没有 header 协商机制，新增会引入一条新的请求解析路径
   （且 `unique()` 的「恰好一个值」约束需要同步），收益低于路径 + 响应字段。
3. **响应必须带 `binding_version` 与 `compiler`**：口径的可复现性依赖
   「哪个编译器版本 + 哪个绑定版本」产出该结构。`Snapshot.compiler`（`snapshot.rs:12`）与
   `Publication.binding_version`（`store/managed.rs:281`）今天都已有，直接带上。
4. **ADR-007:86 明确「冲突检测、提示方式与版本协商的具体裁定另立 ADR」**——
   所以版本协商的**语义**（平台如何处理 format 不匹配）不在本切片范围，本切片只需保证
   「形状可识别 + 版本可读」。

### B.6 055 冲突与规格影响

#### B.6.1 055 全文相关条款（`specs/055-unified-discovery/spec.md`，共 28 行）

| 行号 | 原文 | 与新端点的关系 |
|---|---|---|
| `:3` | 「受管格式 5 上开放只读目录。所有端点按 Bearer 身份限制在部署工作区和 `local.default`。不扫描 Doris，**不授予引用、执行或定义读取权**，不改变 `\d`、发布和业务 SQL。」 | 「不授予定义读取权」——055 的目录发现**不提供**定义读取。新端点若挂在 `/v1/catalog/**` 下会与这句冲突；若挂在 `/v1/assets/published/**` 下则**不在 055 范围内** |
| `:7` | 「`access.objects` 默认空数组。每项包含规范小写 `id`（对象 UUID），以及默认关闭的 `discover`、`describe`、`history`。前两项分别控制枚举和精确描述，可独立授予。`history` 扩大可见版本到草稿和历史，不单独授予任何动作。原 `access.models`、`sources`、`managed.register` 均不隐含新权限。」 | 055 的授权模型是 per-object 位，**与 `access.read` 无关**。新端点用 `read` 不触碰 055 的授权合同 |
| `:9` | 「表默认可见最新登记版本。模型默认只见当前未撤销且部署绑定匹配的发布，禁止回退到旧发布。历史授权默认显示最新保存版本，允许显式选版本。退役对象不可见。**描述仅含公开字段元数据，不含定义、查询、依赖、凭据和物理路径。**」 | **这是硬合同**。但要注意它约束的是 **055 的 describe（`/v1/catalog/objects/{target}`）**，不是 `/v1/assets/published/{name}`（后者由 047a `:36` 定义）。**给 055 的 describe 加口径 = 直接违反 `:9`；新增独立端点 = 不违反 `:9`** |
| `:13-17` | 接口表：`/v1/catalog/catalogs`、`/v1/catalog/schemas?catalog=local`、`/v1/catalog/objects`、`/v1/catalog/objects/{target}` | 055 的路由集合。新端点**不应**加在这里 |
| `:19` | 「摘要含 `object_id`、`name`（全名）、`kind`、`version`、`status`（`registered`、`published`、`draft` 或 `historical`）。详情增加 `fields`，按角色和位置返回 `role`、`ordinal`、`name`、`type` 和 `nullable`。200 返回 JSON。参数或游标错误 400，无枚举权 403，不可见对象、版本、工作区及未启用格式 404。禁止总数和隐藏对象提示。」 | 055 详情字段清单（实现见 `store/managed/objects.rs:170-204`）。**不含表达式** |
| `:21` | 「SDK 和 CLI 共享接口。控制台和 `-c/-f` 接受 `SHOW CATALOGS`、`SHOW SCHEMAS [IN local]`、`SHOW OBJECTS\|TABLES\|METRIC VIEWS [IN local.default] [LIMIT n] [AFTER 游标]`、`DESCRIBE 目标 [VERSION n]`。不生成查询编号，不覆盖上次查询状态。」 | `DESCRIBE` 的输出形状受 `:9` + `:19` 约束。**不要用 `DESCRIBE` 承载口径** |
| `:25-28` | H5501—H5504 | 见 B.6.3 |

**结论（055 冲突的最小范围）**：

- **不要改 055 的 describe**。055 `:9` 的「描述仅含公开字段元数据，不含定义、查询、依赖、凭据和物理路径」
  是硬合同，且 `:3` 的「不授予定义读取权」是切片目的。给它加口径必须 supersede 整个 055 的授权模型。
- **新增独立端点不与 055 冲突**，前提是：(i) 不复用 `/v1/catalog/objects/{target}` 路径；
  (ii) 不复用 per-object `describe` 位；(iii) 不改 `DESCRIBE` 的输出形状。
- **真正需要 supersede 的最小范围**：**047a `spec.md:36`**（`GET /published/{name}` 的返回字段合同）
  ——如果选择「扩展现有端点」而非「新增路径」。若选择新增路径，
  则需要**新增一个 specs 切片**（见 B.6.2），并在其中显式引用 055 `:9` 与 047a `:36`，
  声明「本端点是有意的例外：它用 `access.read` 而非 per-object `describe`」。
- **另一个 055 之外的隐藏冲突**：`crates/metric-catalog/src/store/registry.rs:15-37` 的 `fields()` 与
  `metric.object_fields` 表（`registry.rs:39-56`）已经把 `role/ordinal/name/type/nullable` 落库，
  055 的 describe 读的就是它（`store/managed/objects.rs:179-194`）。
  **不要往 `metric.object_fields` 加表达式列**——那会让 055 的 describe 立刻泄露定义。
  表达式应留在快照（`metric.revisions.snapshot`）里，由新端点现算。

#### B.6.2 需要新立 specs 切片

`scripts/check_specs.py:10-46` 的要求（已核实）：

- 每个切片目录必须含 `spec.toml`、`spec.md`、`plan.md`、`tasks.md`、`evidence.md`（`:19-21`）。
- `spec.toml` 的 `status` 只能是 `draft` / `ready` / `implemented`（`:17-18`）。
- 每个 `acceptance` 项：`id` 不重复（`:24-26`）、`test_file` 必须在 ROOT 内（`:31-32`）、
  `test_file` 必须存在且**文本包含 `test_name`**（`:36-39`）；
  `pending = true` 只允许在 `status == "draft"` 时使用（`:33-35`）。
- **`spec.md` 中所有 `H\d{3,}` 必须与 `spec.toml` 的 acceptance id 集合完全相等**（`:40-42`），
  多一个或少一个都报错。
- 编号规则：`H\d{3,}` 即至少 3 位数字；切片目录编号按现有序列（最大 `063-catalog-acceptance`），
  **新切片建议 `064-…`**（AGENTS.md 规定 `specs/` 编号只属后端，不在 `openspec/` 复用）。

**建议的新切片**（一个或两个）：

- `064-published-definition-endpoint`：端点形态、授权（复用 `read` + 发布范围 + 全部来源授权）、
  响应形状与 `format` 版本、审计（新增 `definition_read` action）、055/047a 的例外声明。
  验收建议：H6401（授权：read/discover/execute 组合的 403/404 矩阵，跨工作区与退役不可见）、
  H6402（发布范围：草稿领先时仍返回发布版本；撤销后 404；历史 publication 需 `historical`）、
  H6403（结构完整性：维度/度量表达式、模型 filter、source、时间口径与 YAML 逐字一致）、
  H6404（审计：读取写 `metric.events`，失败仍写 `record_failure`）。
- 若同时做时间口径的 target-neutral 提取，可能需要 `065-…`（metric-compiler 的公开 API 扩展）
  或并入 064。

#### B.6.3 会被打破的既有断言

- **055**：`crates/metric-catalog/src/tests.rs` 的 `object_grants`（H5501）、
  `crates/metric-cli/tests/catalog/governance/objects.rs` 的 `object_pages`（H5502）与
  `object_versions`（H5503）、`scripts/check_console.py` 的 `test_object_discovery`（H5504）。
  **只要不改 055 的 describe 与 `metric.object_fields`，这四项都不受影响**（这是选「新增端点」的核心收益）。
- **047a**：`scripts/check_compose.py` 的 `published_access`（H4713，`:193`）——
  若扩展 `GET /published/{name}` 的返回字段，需检查该测试是否对响应键集合做严格断言（**本轮未核实该函数体**）。
- **041**：`crates/metric-catalog/src/tests.rs` 的 `model_access`（H4105）断言
  `actor.definition("sales_metrics") == Err(Error::Forbidden)`（`tests.rs:120`）——
  复用 `read` 不改这条。
- **新增端点本身的并发/限额**：`crates/metric-api/src/catalog.rs:85-91` 的三个信号量
  （`slots=8`、`controls=2`、`status=2`）与 `catalog.rs:436` 的 10 秒总时限、
  `catalog.rs:248-250` 的 `try_acquire` 失败 → 503 `CATALOG_UNAVAILABLE`。
  口径端点要编译模型（`Snapshot::model()` + `lineage()` 是 CPU 密集），
  **必须走 `self.directory.planners` 信号量**（`discovery.rs:104-109` 已有先例：
  `try_acquire_owned()` 失败 → `Error::Unavailable`），否则会占满 `slots`。

### B.7 与 metric_view 作为目录资产（055 已实现 kind=METRIC_VIEW）的关系

**是的，新端点就是「平台侧目录产品面」的数据来源。** 依据：

1. 055 已把 metric view 建模为目录资产：`/v1/catalog/objects?kind=METRIC_VIEW`
   （`specs/055-unified-discovery/spec.md:16`），摘要含 `kind`、`version`、`status`
   （`spec.md:19`，实现 `store/managed/objects.rs:161-167`），
   详情含 `fields[{role, ordinal, name, type, nullable}]`（`objects.rs:186-195`）。
2. 055 的详情**故意不含**定义（`spec.md:9`），所以「目录产品面」今天只能显示字段名与类型，
   **无法显示口径**。新端点补的正是这一块。
3. ADR-007:81 把后端 YAML 定为口径唯一权威；`:83-85` 规定平台 `KnowledgeStore`
   （`src/genie/agents/definition.py:23-27` 的 `synonyms`/`joins`/`sql_expressions`/`column_values`）
   「只提供术语同义词、关联提示、示例写法与取值提示」，「与后端 YAML 冲突时一律以后端 YAML 为准」。
   **新端点是平台拿到「后端 YAML 权威」的唯一合规通道**（ADR-007:76 禁止平台直读元数据库）。
4. 落地形态建议：平台侧目录页面先用 055 的 `/v1/catalog/objects/{target}` 拿字段元数据，
   再用新端点拿口径；两者用 `name`（全名）+ `version`/`publication` 关联。
   **注意 055 的 `version` 是对象版本（`metric.object_versions`），新端点的 `revision`/`publication`
   是模型版本——两套版本标识需要在平台侧显式映射，不能混用。**

### B.8 风险与未核实

**已核实的风险**

1. **`Lineage.expressions` 的 `#[serde(skip)]` 是刻意的**（`lineage.rs:15-16`）。
   去掉它会同时改变 `GET .../lineage` 的响应体（`store/graph.rs:126-148` 的 `VersionLineage.graph`），
   破坏 039 血缘验收。**必须用独立响应结构，不要动 `Lineage` 的 derive。**
2. **`metric.object_fields` 不能加表达式列**——055 的 describe 直接读它
   （`store/managed/objects.rs:179-194`），加列即泄露定义。
3. **`authorize_managed` 的 any 语义**（`store/managed.rs:332-337`）在口径端点上会放大成
   「持一个来源权限即可读 JOIN 了未授权来源的模型定义」。与 A.2.5 是同一处改动。
4. **响应体 256 KiB 上限**：`describe()` 已有 `MAX_REQUEST_BYTES` 检查
   （`discovery.rs:149-155`），`store/graph.rs:31-40` 的 `bounded()` 同理。
   口径端点要输出全部表达式 + 登记查询，**可能超限**，需要分页或按 `queries` 选择性输出。
5. **CPU 密集**：`Snapshot::model()`（`snapshot.rs:242-261`）会 `validate_model`，
   `lineage()` 会再解析一次 YAML（`lineage.rs:51` 的 `metric_view::parse`）。
   必须走 `directory.planners` 信号量（`discovery.rs:104-109` 先例）。

**未核实（本轮未展开）**

- 未核实 `scripts/check_compose.py:193` 的 `published_access` 函数体，
  因此「扩展 `GET /published/{name}` 是否会打破 H4713」**未确定**。
- 未核实 `crates/metric-catalog/src/store/managed/objects.rs` 中
  `CatalogRead::Describe` 的 `selection()`（`objects.rs:256`）与 `visible`（`:291`、`:362`）细节，
  因此「055 describe 的可见性判定与新端点的发布范围判定是否可能不一致」**未确定**。
- 未核实平台侧（`src/genie/`）是否已有目录产品面的数据结构可以承接新端点的响应
  （本轮只确认平台**没有任何后端 HTTP 客户端**，见 B.2.3(c) 的证据）。
- 未核实 `metric-client`（Rust SDK）是否需要同步扩展；
  `crates/metric-client/src/console.rs:112-158` 的 `published()` / `describe()` 是现有 SDK 入口。

---

## C. 补核结论

### C.1 specs/055 全文与「口径可读性」「describe 合同」相关的条款

`specs/055-unified-discovery/spec.md` 全文 28 行，`spec.toml` status = `implemented`，
验收 H5501—H5504。逐条相关条款：

| 行号 | 原文（逐字） | 类别 |
|---|---|---|
| `:3` | 「受管格式 5 上开放只读目录。所有端点按 Bearer 身份限制在部署工作区和 `local.default`。不扫描 Doris，不授予引用、执行或定义读取权，不改变 `\d`、发布和业务 SQL。关联 [ADR-003](../../docs/decisions/003-catalog-access.md)。」 | **口径可读性**：明确「不授予定义读取权」——055 本身不提供口径读取 |
| `:7` | 「`access.objects` 默认空数组。每项包含规范小写 `id`（对象 UUID），以及默认关闭的 `discover`、`describe`、`history`。前两项分别控制枚举和精确描述，可独立授予。`history` 扩大可见版本到草稿和历史，不单独授予任何动作。原 `access.models`、`sources`、`managed.register` 均不隐含新权限。」 | **授权模型**：per-object 位，与 `access.read` 无关 |
| `:9` | 「表默认可见最新登记版本。模型默认只见当前未撤销且部署绑定匹配的发布，禁止回退到旧发布。历史授权默认显示最新保存版本，允许显式选版本。退役对象不可见。描述仅含公开字段元数据，不含定义、查询、依赖、凭据和物理路径。」 | **describe 硬合同**（「描述仅含公开字段元数据，不含定义、查询、依赖、凭据和物理路径」）+ **发布范围语义**（与 `published()` 的 PUBLISHED SQL 一致） |
| `:13-17` | 接口表：`GET /v1/catalog/catalogs`、`/v1/catalog/schemas?catalog=local`、`/v1/catalog/objects`、`/v1/catalog/objects/{target}` | **路由集合** |
| `:19` | 「摘要含 `object_id`、`name`（全名）、`kind`、`version`、`status`（`registered`、`published`、`draft` 或 `historical`）。详情增加 `fields`，按角色和位置返回 `role`、`ordinal`、`name`、`type` 和 `nullable`。200 返回 JSON。参数或游标错误 400，无枚举权 403，不可见对象、版本、工作区及未启用格式 404。禁止总数和隐藏对象提示。」 | **describe 返回字段清单** + 错误码 |
| `:21` | 「SDK 和 CLI 共享接口。控制台和 `-c/-f` 接受 `SHOW CATALOGS`、`SHOW SCHEMAS [IN local]`、`SHOW OBJECTS\|TABLES\|METRIC VIEWS [IN local.default] [LIMIT n] [AFTER 游标]`、`DESCRIBE 目标 [VERSION n]`。不生成查询编号，不覆盖上次查询状态。」 | **CLI/控制台合同**（`DESCRIBE`） |
| `:25` | 「H5501 拒绝非法、重复授权，历史权限不能单独生效。」 | 验收 |
| `:26` | 「H5502 真实 PostgreSQL 跨类型分页，防止游标篡改、跨身份与跨过滤复用。精确描述独立授权，未授权、撤权和跨工作区不泄露。」 | 验收（含「精确描述独立授权」） |
| `:27` | 「H5503 有效发布、草稿、固定历史版本与撤销可见性符合合同，旧发现权限不变。」 | 验收（「旧发现权限不变」） |
| `:28` | 「H5504 伪终端与批处理读取同一目录 API，命令不进入业务 SQL，表格安全转义。」 | 验收 |

**结论**：055 全文只有**两处**直接限制口径可读性——`:3` 的「不授予定义读取权」与 `:9` 的
「描述仅含公开字段元数据，不含定义、查询、依赖、凭据和物理路径」。两者约束的都是
**055 自己的 describe（`/v1/catalog/objects/{target}`）**。
**新端点只要不复用该路径、不复用 per-object `describe` 位、不改 `DESCRIBE` 输出、
不往 `metric.object_fields` 加列，就不与 055 冲突。**

### C.2 specs/046 的错误码相关条款

`specs/046-remote-api-tls/spec.md` 全文 22 行，`spec.toml` status = `implemented`，验收 H4601—H4608。

**结论：046 不含任何错误码枚举条款。** 逐条核实相关表述：

| 行号 | 原文 | 是否定义错误码 |
|---|---|---|
| `:3` | 「基线 `12b0c35`。自然人和 Agent 通过同一 CLI 和 Rust SDK 访问受控网络中的独立服务。服务端继续持有数据库配置。保留所有业务请求、响应、权限、编译和执行语义。」 | 否（「保留……语义」） |
| `:9` | 「TLS 1.3 双向认证，HTTP/1.1。……专用客户端 CA 签发的有效客户证书获准探活和编译。查询、取消、模型、DDL、审计等另需现有 Bearer 身份和权限。证书不授予数据库或业务主体权限。证书有效性由对端握手时校验。」 | 否 |
| `:10` | 「……只接受独立来源地址，拒绝用户信息、路径、查询、片段、零端口和明文降级。SDK 禁用代理与重定向。**CLI 连接和配置错误沿用退出 1 和固定的不可用错误，拒绝业务请求沿用原映射。**」 | **否**——只说「沿用原映射」，不列举 |
| `:11` | 「证书通过重启轮换。限受控网络，未提供证书签发、在线撤销、证书到业务主体映射、数据库 TLS、公开互联网防护、OCI 或多引擎。」 | 否 |
| `:15` | 「H4601 服务拒绝配置残留、缺失、非法证书和密钥不匹配，**错误脱敏**，默认回环合同通过。」 | 否（只要求脱敏） |
| `:17` | 「H4603 SDK 严格校验 HTTPS 地址，CLI 拒绝缺失配置、降级和无效服务身份。」 | 否 |
| `:18` | 「H4604 持有客户证书仍需查询 Bearer，拒绝未授权查询、取消和错误来源。」 | 否 |

**因此：与「错误码拆码 / 新端点错误体」有关的条款不在 046，而在**：

| 来源 | 位置 | 内容 |
|---|---|---|
| `specs/030-doris-query-api/spec.md:11` | 独立查询路径 | 「身份错误 401，数据源越权 403，标识或输入非法 400，过大 413，媒体类型错误 415，策略或语义拒绝 422。……连接、结果和预算错误 502，内部错误 500。」 |
| `specs/040-managed-publications/spec.md:16`、`:18` | 受管路径 | 「沿用 038 错误，增加 422 策略/变更拒绝、502 后端失败和 504 超时。读取器行数或字节超限返回 413 `RESOURCE_LIMIT`（H4004）……」「错误只返回目录 `error.code`。`BINDING_MISMATCH` 表示缺失或漂移，`BREAKING_CHANGE` 拒绝普通发布，`REVIEW_REQUIRED` 需要复核，`POLICY_BLOCKED` 表示计划或物理合同不获许可。」 |
| `specs/041-service-governance/spec.md:15` | 治理 | 「取消胜出时查询返回 409 `CANCELLED`，未确认时 502，终态写入失败时 503。」 |
| `specs/047a-sql-console/spec.md:41` | 受管接口 | 「400 `INVALID_REQUEST` 表示请求结构错误，400 `INVALID_SQL` 表示解析或消费语句形状非法，422 `INVALID_QUERY` 表示无法绑定已授权模型的表达式，422 `POLICY_BLOCKED` 表示计划未获许可。401 未认证，403 无操作权限，404 模型不可见或未发布，409 编号冲突或取消，413 超限，502/503/504 为后端失败、服务不可用或超时。」 |
| `specs/055-unified-discovery/spec.md:19` | 目录发现 | 「参数或游标错误 400，无枚举权 403，不可见对象、版本、工作区及未启用格式 404。」 |
| `specs/001-semantic-compile/spec.md:121`、`:133`、`:134` | 编译 | `INVALID_REQUEST`/`RESOURCE_LIMIT`/`415` 映射表 |
| **实现** | `crates/metric-api/src/catalog.rs:98-120` | `classification(error) -> (StatusCode, &'static str)`：`INVALID_REQUEST`/`INVALID_SQL`/`INVALID_QUERY`/`INVALID_DDL`/`RETIREMENT_BLOCKED`/`UNAUTHORIZED`/`FORBIDDEN`/`NOT_FOUND`/`CONFLICT`/`CANCELLED`/`RESOURCE_LIMIT`/`INVALID_MODEL`/`POLICY_BLOCKED`/`BINDING_MISMATCH`/`BREAKING_CHANGE`/`REVIEW_REQUIRED`/`BACKEND_FAILED`/`TIMEOUT`/`CATALOG_UNAVAILABLE` |
| **实现** | `crates/metric-api/src/catalog.rs:94-96`、`:122-143` | 错误体形状：`{"error":{"code":...}}`；`catalog_error` 只对 `DdlSyntax`（加 `offset`）与 `RetirementBlocked`（加 `blockers`）附加字段 |
| **实现** | `crates/metric-doris/src/text.rs:14-45` | 独立查询路径的 `Error::classification()` → `(code, stage)`；`Reason` 细分只覆盖 5 个变体，其余走 `_ => "POLICY_BLOCKED"`（`text.rs:26`） |

**给 item 54 的结论**：错误码拆码**不受 046 约束**（046 只要求「沿用原映射」+ 脱敏）。
约束来自 040/041/047a/055 的**已验收码串**与 `catalog.rs:98-120` 的映射表。
「不改对外码串」意味着：新增的细分标识只能进**审计**（`metric.events.reason`，`governance.sql:24`）
或进**响应体的附加字段**（需谨慎——`catalog.rs:94-96` 的 `failure()` 只输出 `code`，
`catalog_error` 只对两类错误加字段；加字段属于响应体变更）。

### C.3 column_values 的后端对应概念（逐条结论）

**总结论：后端不存在任何「列取值示例 / 样本行 / 统计信息」概念。**

| 候选位置 | 结论 | 证据 |
|---|---|---|
| **平台侧 `KnowledgeStore.column_values`** | **存在（但属平台，非后端）** | `src/genie/agents/definition.py:27` `column_values: dict[str, list[str]] = Field(default_factory=dict)`；同构声明 `src/genie/agents/draft.py:33`、`src/genie/actions/agents.py:90`；消费点 `src/genie/semantic/context.py:69-72`（拼成「取值提示」文本）。ADR-007:83 明确它「只提供术语同义词、关联提示、示例写法与取值提示」，`:85`「与后端 YAML 冲突时一律以后端 YAML 为准」 |
| **`metric-providers` 的 `Field`** | **不存在** | `crates/metric-catalog/src/provider.rs:279-285`：`Field { name, native_type, nullable, position }`——**只有 4 个字段，无取值/统计/注释** |
| **`metric-providers` 的 `ObjectRecord`** | **不存在** | `provider.rs:287-300`：`namespace, kind, name, id, version, fields, definition, dependencies, unknown, visibility`——**无样本行、无统计** |
| **`metric-providers` 的 `Capabilities`** | **不存在** | `provider.rs:239-251`：`kinds, listing, paging, details, stable_ids, versions, definitions, incremental, watermark`——**无 statistics/sample 能力位** |
| **Unity provider（`crates/metric-providers/src/unity/record.rs`）** | **不存在** | `record.rs:47-73` 的 `fields()` 只取 `name`/`type_text`/`nullable`/`position`；`record.rs:76-83` 的 `definition()` 取 `view_definition`；`record.rs:84-90` 的 `dependencies()` 取 `view_dependencies`。**无 profile/statistics/sample** |
| **Gravitino provider（`crates/metric-providers/src/gravitino.rs`）** | **不存在** | `gravitino.rs:201-227` 只取 `name`/`type`/`nullable`/`position`；`gravitino.rs:228-239` 构造的 `ObjectRecord` 里 `definition: Some(String::new())`、`dependencies: Some(Vec::new())`——**定义与依赖都是空的，更无取值** |
| **规范化载荷 `Normalized.payload`** | **不存在** | `provider.rs:557-567` 的 body 只有 `definition, dependencies, fields, id, kind, name, namespace, unknown, version, visibility` |
| **`metric.object_fields`（055 的字段索引）** | **不存在** | `crates/metric-catalog/src/store/registry.rs:15-37` 的 `fields()` 只写 `role, ordinal, field{name,type,nullable}`；`registry.rs:39-56` 的 `index()` 只 `INSERT role/ordinal/name/type/nullable` |
| **DataFusion `TableSource` 的 statistics** | **存在但恒为 `None`** | `crates/metric-compiler/src/sql_source.rs:272` `sample: None`；`crates/metric-compiler/src/sql.rs:383` `sample: None`——**统计信息从不填充**，因此任何「基数/NDV」推断都无来源 |
| **后端 catalog 的 `Column` 合同** | **不存在** | `crates/metric-compiler/src/contract.rs:122-129`：`Column { name, data_type, nullable }` |
| **Doris 侧元数据核验** | **不存在** | `crates/metric-doris/src/policy.rs:390-407` 的 `describe()` 只读 `Field`/`Type`/`Null`；`policy.rs:366-382` 只查 `TABLE_MODEL` 与 `DESC`。**不读 `information_schema.columns` 的统计列，也不读样本** |
| **后端是否有「取值示例」端点** | **不存在** | 全仓 `rg -in 'sample\|statistic\|distinct_count\|row_count\|histogram\|ndv\|example_value\|column_value'` 在 `crates/` 下只命中测试夹具名（`crates/metric-providers/src/gravitino/types.rs:296` 的 `sample` 是 JSON 夹具变量、`crates/metric-providers/src/unity/record.rs:183` 的 `SAMPLES` 是夹具文件、`crates/metric-compiler/tests/sql_source.rs:325` 的 `TABLESAMPLE` 是被拒的 SQL 语法、`crates/metric-compiler/src/sql_source.rs:272` 与 `sql.rs:383` 的 `sample: None` 是 DataFusion 字段） |
| **平台 `SqlBackend`/`TableMeta`** | **不存在** | `src/genie/backends/base.py:13-17` `ColumnMeta { name, data_type, comment }`；`:20-25` `TableMeta { schema, name, comment, columns }`——**无取值**。`rg 'column_values\|sample\|distinct' src/genie/backends/*.py` 无命中 |

**结论**：`column_values` 是**平台独有的说明性上下文**，后端**没有**对应概念。
若平台需要「列取值示例」，只有三条路：
(i) 继续由平台 `KnowledgeStore` 手工维护（现状，ADR-007:83 允许）；
(ii) 后端新增一个「取值示例」端点——**这需要新的执行路径（要真的查数据），
与口径端点的纯读性质完全不同，且会触碰 028/030/040 的执行许可**；
(iii) 后端在目录同步时从外部目录的 statistics 采集——**当前 provider 接口无此能力位**
（`provider.rs:239-251`），Unity/Gravitino 的解析也不读统计（`unity/record.rs:47-73`、`gravitino.rs:201-227`）。
**建议：本 item 不做 (ii)/(iii)，(i) 保持现状并在口径端点的响应里显式声明「后端不提供取值示例」。**

### C.4 附加补核：拒答原因折叠（应 PM 插入提问，与 item 54 相关）

#### C.4.1 `Reason` 完整变体（`crates/metric-compiler/src/backend/mod.rs:152-168`，共 14 个）

`UnknownEngine:154`、`UnknownBuild:155`、`MissingSetting:156`、`SettingMismatch:157`、
`UnknownOperator:158`、`UnknownLineage:159`、`UnverifiedShape:160`、`MissingSourceFact:161`、
`LossyOperation:162`、`DataLoss:163`、`PolicyBlocked:164`、`ReadBlocked:165`、
`UnverifiedCombination:166`、`UnverifiedLocal:167`。

四类语义的归属：

| 语义 | 是否有专属变体 | 实际落在哪 |
|---|---|---|
| 执行面不支持（跨表/多表） | **无** | 分散在三个：`UnverifiedCombination:166`（`policy.rs:333`、`:294` 的 `scans == 1` 拒绝）、`DENIED`/`ReadBlocked:165`（`policy.rs:304-306`、`:265-267` 的 catalog 解构）、`UnknownOperator:158`（`requirements.rs:281-283` 把「join.filter 非空或 on.len() != 1」标为 `Operation::Unknown`） |
| 策略读阻断 | **有但被过度复用** | `ReadBlocked:165`，产出点至少 4 个：`policy.rs:15` 的 `DENIED` 常量（用于 `:305`、`:308`）、`crates/metric-doris/src/lib.rs:163`（`USE readonly_lab` 失败）、`mod.rs:290`（`AllowLocal` 下 `readable` 为 false） |
| 请求无效 | **不在 Reason 里** | `metric_doris::Error::InvalidRequest`（`crates/metric-doris/src/lib.rs:49`）；更上游是 `metric_compiler::ErrorCode::InvalidRequest`（`crates/metric-compiler/src/lib.rs:30`） |
| 不支持的语法 | **不在 Reason 里** | `metric_compiler::ErrorCode::UnsupportedSyntax`（`lib.rs:36`，字符串 `UNSUPPORTED_SYNTAX` 在 `lib.rs:70`），由 `crates/metric-compiler/src/query.rs:85-90` 的 `unsupported()` 产生 |

#### C.4.2 `policy.rs` 精确代码与出口（286-336）

```
304:        let [table] = request.catalog.tables.as_slice() else {
305:            return Err(DENIED);            // 多表 catalog → DENIED
306:        };
307:        if table.name != self.logical {
308:            return Err(DENIED);            // 表名不匹配 → 同一个 DENIED
309:        }
310:        if table.columns != self.columns {
311:            return Err(Error::Schema);      // 列合同不符 → 不同（Error::Schema）
312:        }
313:        let plan = compile(request).map_err(|_| Error::InvalidRequest)?;  // 编译错误全折叠
```

- `DENIED = Error::Rejected(Reason::ReadBlocked)`（`policy.rs:15`）。
- **多表被拒（`:304-306`）与表名不匹配（`:307-309`）走同一个 `return Err(DENIED)`、同一个变体。**
- 列合同不符走 `Error::Schema`（`:310-312`；登记路径 `policy.rs:268-270` 同）。
- 登记路径（`prepare_registered`）的多表解构在 `policy.rs:265-267`，**同形**。
- **`UNSUPPORTED_SYNTAX` 的折叠点是 `policy.rs:313` 与 `policy.rs:271`**
  （`map_err(|_| Error::InvalidRequest)`）：`CompileError` 的 `code`/`stage`/`path` 全部丢弃。
  之后：
  - 受管 SQL 提交：`crates/metric-api/src/catalog/managed.rs:407-410`
    `DorisError::InvalidRequest if sql => Error::InvalidQuery` → 422 `INVALID_QUERY`；
  - 登记查询：`managed.rs:152-160` `classify` 的
    `DorisError::InvalidRequest | DorisError::Rejected(_) | DorisError::Schema => Error::Policy`
    → 422 `POLICY_BLOCKED`；
  - 独立查询路径：`crates/metric-doris/src/text.rs:18` `Error::InvalidRequest => ("INVALID_REQUEST", "compile")`。

#### C.4.3 产生点是否本来就是不同分支

**是。信息在产生时还在，只是被同一个变体/常量吞掉。** 分支清单：

| 语义 | 产生点 |
|---|---|
| 多表 catalog（受管/动态路径） | `policy.rs:304-306` |
| 多表 catalog（登记路径） | `policy.rs:265-267` |
| 表名不等于 `logical` | `policy.rs:307-309` |
| 列合同不符 | `policy.rs:310-312`、`:268-270`（→ `Error::Schema`，未被吞） |
| 运行期读阻断 | `crates/metric-doris/src/lib.rs:160-163`（`USE readonly_lab`）、`mod.rs:286-292`（`AllowLocal` + `readable` 为 false） |
| 编译期不支持语法 | `query.rs:273-281` → `query.rs:85-90` → `policy.rs:313` / `:271` 折叠 |
| 发射器单源前提 | `emitter.rs:102-109` → `policy.rs:324` `.map_err(\|error\| Error::Rejected(error.reason))` |

**至少 5 个语义不同的分支汇聚到 2 个出口**（`DENIED` 与 `Error::InvalidRequest`）。

#### C.4.4 item 54 内的最小改法（不改对外码串与响应体）

**推荐：新增 `Reason` 变体 + 在产生点分流。** 依据：

- `Reason` 全仓**无 exhaustive match**——只有 `contains`、`insert` 和带 `_` 兜底的 `matches!`
  （`policy.rs:27-35`、`registered.rs:148-153`、`text.rs:20-28`），加变体**编译安全**。
- `crates/metric-doris/src/text.rs:26` 的 `_ => "POLICY_BLOCKED"` 兜底保证**对外码串不变**。
  （注意 `ErrorCode::as_str`（`crates/metric-compiler/src/lib.rs:62-81`）是 exhaustive match，
  但那是 `ErrorCode` 不是 `Reason`，不受影响。）

建议新增两个变体：`MultiSourceUnsupported`（`policy.rs:304-306` 与 `:265-267`）、
`SourceMismatch`（`policy.rs:307-309`）。

**波及位置（全部已核实行号）**：

| 位置 | 影响 |
|---|---|
| `crates/metric-doris/src/text.rs:20-28` | 有 `text.rs:26` 的 `_ => "POLICY_BLOCKED"` 兜底 → **对外码串不变，可不改** |
| `crates/metric-doris/src/policy.rs:24-59`（`supports_dynamic`） | `policy.rs:27-35` 用 `!matches!(reason, UnverifiedShape \| UnverifiedCombination)` → 新变体**默认视为阻断**（安全默认）；但若新变体进入 `report.reasons` 会改变既有判定，需评审 |
| `crates/metric-doris/src/registered.rs:144-170`（`supports()`） | `registered.rs:148-153` 同样 `!matches!` 写法，同上 |
| `crates/metric-compiler/src/backend/mod.rs:312-315` | `summarize` 的 `known` 判定是逐个 `contains`，**不受影响** |
| `crates/metric-doris/src/tests.rs:1033`、`:1037` | 断言 `Reason::PolicyBlocked`（过期绑定）——不受影响 |
| `crates/metric-compiler/tests/backend_capabilities.rs:342` | 断言 `report.reasons.contains(&Reason::PolicyBlocked)`——不受影响 |
| `crates/metric-doris/src/tests.rs:117`、`:154`、`:361`、`:436`、`:472`、`:988`、`:993`、`:1006` | 断言 `UnverifiedCombination`——不受影响 |
| `crates/metric-doris/src/tests.rs:387-391` | 断言 `ReadBlocked`，来自 `emitter.rs:102-109` 经 `policy.rs:324` 映射——**不受影响** |
| **`crates/metric-doris/src/tests.rs:400`** | 断言 `Err(Error::Rejected(Reason::ReadBlocked))`，由「改 `input.catalog.tables[0].name`」触发 `policy.rs:307-309` → **拆成 `SourceMismatch` 后必须同步** |
| `crates/metric-doris/src/tests.rs:735`、`:740` | 断言 `ReadBlocked`（表权限撤销 / 换表），来自运行期 → 不受影响 |

**备选（更小但更侵入）**：不改 `Reason`，只在产生点附加**仅用于审计的细分标识**，
配合 `metric.events` 的自由文本 `reason` 列（`crates/metric-catalog/governance.sql:24`，
写入点 `store/managed/governance.rs:217-221`、`:321-325`）。
零对外影响、零白名单影响，但要改 `Error::Rejected(Reason)` 的形状或加旁路字段，波及面反而更广。

---

## D. 事实 / 推断 / 未核实

### D.1 事实（本工作区逐行核实，可直接引用）

**多源拒绝点（14 处任务背景已列 + 7 处本轮新发现）**

- `crates/metric-compiler/src/query.rs:273-275`（FROM 恰好一个关系）、`:276-278`（JOIN）、`:279-281`（FROM 关系）。
- `crates/metric-doris/src/policy.rs:265-267`（登记路径 catalog 单表）、`:304-306`（受管/动态路径 catalog 单表）、
  `:307-309`（表名 = logical）、`:310-312`（列合同）、`:313`（编译错误折叠）、`:314-320`（计划全等）、
  `:332-334`（动态白名单）、`:58`（`scans == 1 && aggregate`）、`:15`（`DENIED` 常量）。
- `crates/metric-doris/src/registered.rs:169`（`scans == 1`）、`:144-170`（白名单不含 `Filter`）、
  `:133-139`（单表 `check_identity`）、`:124-126`（`table()` 取 `path[2]`）、`:11`（`bigint_v1`）、
  `:72-120`（`validate()` 全 BIGINT + `internal.readonly_lab` + `DUP`）。
- `crates/metric-compiler/src/backend/emitter.rs:102-109`（`emit_doris_for_table` 单源前提）、
  `:208`（`tables.len() == 1`）、`:230-232`（未消费表名 → `UnknownLineage`）。
- **本轮新发现**：`crates/metric-catalog/src/store/managed.rs:170-172`（`Deployment::verify` 单源）、
  `:332-337`（`authorize_managed` 用 `any`）、`crates/metric-catalog/src/store/managed/publish.rs:243-247`（发布单源）、
  `crates/metric-doris/src/models.rs:39-43`（内置许可单表）、`crates/metric-compiler/src/planner.rs:145-152`
  （`Direct` 变体单源）、`crates/metric-compiler/src/backend/requirements.rs:281-283`（JOIN 约束）、
  `crates/metric-server/src/binding.rs:57-68`（部署配置单 `source`）。

**多源已具备的能力**

- `crates/metric-compiler/src/lib.rs:157-170`（`SourceBindings::Direct/Sql`）、`:172-177`（`SourceBinding`）。
- `crates/metric-compiler/src/backend/mod.rs:29-41`（`SourceColumn=(usize,usize)`、`grain`/`readable` 按源索引）、
  `:71-74`（`InnerJoin`/`LeftJoin`/`UnionAll`/`UnionDistinct`）、`:86-92`（时间操作）、`:186-202`（`Detail`）、
  `:226-232`（`CapabilityReport`）、`:245-251`（`assess_backend`）。
- `crates/metric-compiler/src/backend/requirements.rs:174-188`（`SourceBindings::Sql` 按 `logical_name` 匹配）、
  `:210-249`（Join 遍历）。
- `crates/metric-compiler/src/backend/emitter.rs:86-94`（`emit_doris` 多源）、`:174-177` + `:284-298`（位置消费表名）、
  `:337-364`（JOIN 渲染）。
- `crates/metric-compiler/src/sql_source.rs:126-141`、`:335-362`（定义层一次 INNER/LEFT 单等值 JOIN）。
- `crates/metric-compiler/src/lineage.rs:12`（`Lineage.tables`）、
  `crates/metric-compiler/src/sql_source/lineage.rs:48-55`（JOIN 右支血缘）。
- `crates/metric-catalog/src/snapshot.rs:93`（`sources` 1..=16）、`:251-253`（引用表数 = 来源数）。
- `crates/metric-catalog/src/store/managed.rs:39-42`、`:79-108`、`:131-162`（`Deployment` 多源容器）。

**口径端点现状**

- `crates/metric-api/src/catalog.rs:41-84`（路由集合）、`:94-96` + `:122-143`（错误体）、
  `:98-120`（`classification`）、`:230-235`（Authorization）、`:297-318`（published 分派）、
  `:355-363`（revision / lineage）、`:436`（10 秒时限）、`:85-91`（信号量）。
- `crates/metric-catalog/src/store/managed/discovery.rs:7-23`（PUBLISHED SQL）、`:42-127`（`published`）、
  `:130-157`（`describe`）、`:26-40`（`capabilities`）。
- `crates/metric-catalog/src/lib.rs:126-147`（`Access`/`ObjectGrant`）、`:165-182`（`Grants`）、
  `:195-204`（`model`）、`:206-212`（`definition` = `model` + `read`）。
- `crates/metric-catalog/src/store.rs:137-166`（`list`）、`:168-177`（`show`）、`:179-195`（`read`）。
- `crates/metric-catalog/src/store/lifecycle.rs:26-32`（`active_filter` 只排退役）。
- `crates/metric-catalog/src/store/graph.rs:17-22`（`VersionLineage`）、`:31-40`（`bounded`）、`:126-148`（`lineage`）。
- `crates/metric-catalog/src/change.rs:94-103`（`Snapshot::graph`）、`:105-136`（`compare` 用 `expressions`）。
- `crates/metric-compiler/src/lineage.rs:10-17`（`Lineage`，`expressions` 带 `#[serde(skip)]`）、
  `:46-103`（`lineage()` 写 `expressions`）、`:105-148`（`trace_query` 不写 `expressions`）。
- `crates/metric-compiler/src/metric_view.rs:17`（64 KiB）、`:19`（各 32 项）、`:23-34`（`NamedExpr`/`MetricView`）、
  `:266`（`parse` 是 `pub(crate)`）。
- `crates/metric-compiler/src/contract.rs:89-95`（`MetricViewInput.definition` 是不透明 YAML）。
- `crates/metric-compiler/src/lib.rs:3-15`（模块可见性）、`:29-46`（`ErrorCode`）、`:62-81`（`as_str` exhaustive）、
  `:237-287`（`ValidatedModel` 公开面）。
- `crates/metric-catalog/src/store/registry.rs:15-37`、`:39-56`（`metric.object_fields` 只存 role/ordinal/name/type/nullable）。
- `crates/metric-catalog/src/store/managed/objects.rs:123`、`:170-204`（055 describe 字段清单）。
- `crates/metric-catalog/src/store/external.rs:1059`、`:1065-1080`（外部对象 payload 可见性）、
  `crates/metric-catalog/src/provider.rs:239-251`、`:279-285`、`:287-300`、`:557-567`。
- `crates/metric-catalog/governance.sql:8-25`（`metric.events`）、`:27-30`（唯一索引）、`:33-52`（触发器）。
- `crates/metric-catalog/src/store/managed/governance.rs:217-221`、`:321-325`、`:379-391`、`:393-405`。
- `crates/metric-catalog/src/store/managed/query.rs:59-61`（`Ticket.registered` 注释）、`:124-143`（`authorize_sql`）、
  `:174-292`（`admit`）、`:287`（`dynamic_sql`）。
- `crates/metric-api/src/catalog/managed.rs:152-160`（`classify`）、`:407-410`（InvalidRequest→InvalidQuery）、
  `:416-432`（reader 选择与执行分派）、`:442-445`（256 KiB）。
- `crates/metric-doris/src/numeric.rs:119-165`（结果侧限额）、`crates/metric-doris/src/control.rs:15-49`（取消原语）、
  `crates/metric-doris/src/policy.rs:390-407`（`describe`）、`:411-423`（`check_session`）、`:432-443`（`check_table`）。
- `crates/metric-server/src/main.rs:12-35`（只有 5 个开关）、`:37-70`（模式分派）。
- `crates/metric-client/src/console.rs:112-158`（SDK 的 `published`/`describe`）。
- 平台侧：`src/genie/agents/definition.py:23-27`（`KnowledgeStore`）、`src/genie/semantic/context.py:22-23`、`:58-72`、
  `src/genie/backends/base.py:13-25`；`rg 'httpx|requests\.|aiohttp' src/genie` **无命中**；
  `rg 'v1/assets|v1/compile' src web agents config` **无命中**。

**规格与 ADR**

- `docs/decisions/007-process-and-mode-boundaries.md:3`、`:18`、`:20`、`:21`、`:22`、`:23`、`:25-27`、`:39-42`、
  `:46-49`、`:56`、`:76`、`:81`、`:83-86`、`:92`、`:93`、`:116`。
- `specs/055-unified-discovery/spec.md` 全文 28 行（见 C.1）。
- `specs/046-remote-api-tls/spec.md` 全文 22 行（见 C.2）。
- `specs/047a-sql-console/spec.md:36`、`:37`、`:39`、`:41`、`:48`。
- `specs/047b-dynamic-sql-policy/spec.md:11`、`:13-16`。
- `specs/028-doris-execution-policy/spec.md:9`、`:13`、`:14`。
- `specs/040-managed-publications/spec.md:5`、`:9`、`:14`、`:16`、`:18`。
- `specs/041-service-governance/spec.md:5`、`:15`、`:17`。
- `specs/057-dynamic-source-binding/spec.md:3`、`:11`、`:13`、`:26`、`:28`（status = `draft`）。
- `specs/030-doris-query-api/spec.md:9`、`:11`、`:13`。
- `scripts/check_specs.py:10-46`。
- `scripts/check_compose.py:193`、`:214-241`、`:243-268`、`:253`、`:254-256`、`:267`。
- `crates/metric-compiler/tests/console.rs:4-19`（`:11` 是 JOIN 负例）。
- `crates/metric-compiler/tests/sql_source.rs:66`、`:275-300`、`:339`、`:483`、`:571`。
- `crates/metric-compiler/tests/model.rs:18-21`。
- `crates/metric-doris/src/tests.rs:67`（golden `models/expected.txt`）、`:83-86`、`:117-118`、`:150-155`、
  `:359-362`、`:386-392`、`:400`、`:419-423`、`:426-438`、`:469-473`、`:733-741`、`:964-973`、`:978-996`、
  `:999-1007`、`:1033`、`:1037`、`:1043-1044`。
- `crates/metric-compiler/tests/backend_capabilities.rs:342`。
- `crates/metric-catalog/src/tests.rs:120`、`:125`。

### D.2 推断（基于事实的判断，需 owner 确认）

1. **口径端点应复用 `access.read`，不新增许可位**——依据 `specs/041-service-governance/spec.md:5`
   的既有语义「`read` 允许读取定义和血缘」+ 零配置迁移。
2. **`authorize_managed` 的 `any` 应改为 `all`**——与写路径 `Principal::authorize`
   （`snapshot.rs:117-136`）对齐；这是**授权收紧**，属行为变更。
3. **新增只读路由按 ADR-007:20 字面被禁止，需显式 supersede 或修订**；ADR-007 是草案（`:3`、`:116`），
   本身不构成排期依据。**这是必须由 owner 裁定的点。**
4. **纯 gateway 路线不可行**——ADR-007:76 禁止平台直读元数据库，gateway 仍需后端 HTTP 读口；
   且平台侧今天零后端客户端。
5. **多源必须先做许可/策略解耦**——多表 × 行过滤常量的组合空间超出 `registered`（≤16）与
   `approved`（编译期固定）的承载能力（A.3.1）。
6. **路线一（受管查询多源）不必须解耦**，路线二必须。
7. **多源第一版应保持 `sql_source.rs:126-141`/`:335-362` 的「一次 INNER/LEFT 单等值 JOIN」限制**，
   使形状空间可枚举。
8. **口径端点应返回「定义层原始结构」为主体 + 类型化时间口径作为派生字段**，
   并显式声明「平台不得自行重算」（ADR-007:56）。
9. **时间口径需要一个 target-neutral 的新公开入口**（只跑 `requirements::collect`，跳过 `doris::assess`），
   因为 `assess_backend` 绑定引擎（`mod.rs:245-251`）。
10. **不要去掉 `Lineage.expressions` 的 `#[serde(skip)]`**——会改变 `/lineage` 响应体，破坏 039。
11. **不要往 `metric.object_fields` 加表达式列**——055 的 describe 直接读它。
12. **建议的 item 21 顺序**：口径端点 → 解耦 → 多源路线一 → 多源路线二（0.2）。
13. **错误码拆码不受 046 约束**（046 只要求「沿用原映射」+ 脱敏）；约束来自 040/041/047a/055 与
    `catalog.rs:98-120`。新增 `Reason` 变体是 item 54 内的最小改法（C.4.4）。
14. **`column_values` 后端无对应概念**，本 item 不建议补（需新执行路径或新 provider 能力位）。

### D.3 未核实（本轮未展开，需后续确认）

1. `scripts/check_compose.py:193` 的 `published_access` 函数体——「扩展 `GET /published/{name}`
   是否打破 H4713」未确定。
2. `crates/metric-catalog/src/store/managed/objects.rs` 的 `selection()`（`:256`）与
   `visible`（`:291`、`:362`）细节——055 describe 可见性与新端点发布范围是否可能不一致。
3. `requirements.rs` 在多表 JOIN 下 `detail.sources` 的具体形状——因此
   `registered.rs:162`/`:164` 的 `detail.sources.len() == 1` 该如何重新定义未确定。
4. `crates/metric-doris/src/models/permits.rs` 与 `crates/metric-doris/src/models/*.json` 的
   内置许可清单规模——多源内置模型的 `approved` 计划数量上界未知。
5. `crates/metric-catalog/managed.sql`、`governance.sql`、`registry-history.sql` 的完整 schema
   ——多源下 `metric.bindings`/`metric.publications` 是否需要迁移未确定
   （已核实 `metric.events` 无计划/策略字段）。
6. `metric-interop`（`/v1/interop/assess`，`crates/metric-api/src/lib.rs:50`）是否需要多源能力——本轮未读该 crate。
7. Doris 侧多表 JOIN 的 `query_timeout` 实际行为——未实机验证。
8. 平台侧（`src/genie/`、`web/`）是否已有目录产品面数据结构可承接新端点响应——本轮只确认无后端 HTTP 客户端。
9. `crates/metric-client`（Rust SDK）扩展口径端点的具体改动面——本轮只读了 `console.rs:112-158`。
10. 本报告全部行号基于工作区分支 `jimmylu/item21-change-impact-assessment`（HEAD `fb243e9`，
    比 `main` 超前 147 个提交）。**若 PM 要求「基于 main」（`30d3dd7`），行号需复核。**

---

*报告结束。生成方式：只读调研，未修改仓库任何文件、未提交、未推送、未建分支、未动 GitHub。*
