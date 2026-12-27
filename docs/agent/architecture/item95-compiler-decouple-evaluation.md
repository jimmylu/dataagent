# COMPILER 与 crate 版本解耦评估（只读）

仓库：`/Users/jimmylu/orca/workspaces/data_agent/research-compiler-decouple`（remote `https://github.com/jimmylu/dataagent.git`）。
本轮为只读评估：未改任何仓库文件、未提交、未推送、未建分支、未评论 PR。全部行号来自 `git show origin/main:<path> | cat -n` 与 `git grep -n ... origin/main -- <路径>`。

## 0. 基线

- `git fetch origin` 后 `origin/main` = `8c83c23`（Merge PR #25），**已前进于任务给定的 `2bdd2ba`**。
- `2bdd2ba..origin/main` 共 17 个提交，`git diff --name-only 2bdd2ba..origin/main -- crates/ specs/` **为空**；全部改动落在 `docs/`（4 个文件、879 行新增）：
  `docs/agent/architecture/builder-delete-report.md`、`docs/agent/architecture/web-test-flake-report.md`、
  `docs/agent/specs/2026-12-26-cross-layer-http-contract-draft.md`、`docs/decisions/010-duckdb-semantic-rules.md`。
- 结论：**差异不触及 `crates/` 与 `specs/`**，本报告结论对 `2bdd2ba` 与 `8c83c23` 同样成立。
- 本地 `main` = `30d3dd7`（陈旧，缺 `crates/` 与 `specs/`），未作为依据。

## 1. 现状全量取证：COMPILER / FORMAT 全链路

### 1.1 定义

| 事实 | 位置 |
|---|---|
| `const FORMAT: u32 = 1;` | `crates/metric-catalog/src/snapshot.rs:11` |
| `const COMPILER: &str = concat!("metric-compiler/", env!("CARGO_PKG_VERSION"), "/038");` | `crates/metric-catalog/src/snapshot.rs:12` |
| `env!("CARGO_PKG_VERSION")` 在 `metric-catalog` crate 内展开，取的是 **metric-catalog 自己的包版本**（不是 metric-compiler 的） | `crates/metric-catalog/src/snapshot.rs:12` + `crates/metric-catalog/Cargo.toml:3`（`version.workspace = true`） |
| 11 个成员 crate 全部 `version.workspace = true`，共用根版本 | `Cargo.toml:17-22`（`version = "0.2.0"`）、`crates/metric-compiler/Cargo.toml:3` |
| 当前值 = `metric-compiler/0.2.0/038` | 由上两行推导（`Cargo.toml:18` = `0.2.0`） |

**关键事实**：由于所有 crate 共用 workspace 版本，`metric-compiler` 单独 bump **不会**改变该串；只有根 `Cargo.toml` 的 `version` 变化才会改变它（`Cargo.toml:18`）。

**历史事实（决定性）**：
- `COMPILER` 自 038 引入后**从未修改**：`git log -p --follow origin/main -- crates/metric-catalog/src/snapshot.rs` 中该行只在 `5eca376`（038，2026-12-15）作为新增行出现一次。
- 根版本在 `6d8d992`（2026-12-22，`docs: T5 发布定稿——版本号 0.2.0`）由 `0.1.0` 改为 `0.2.0`（`git show 6d8d992 -- Cargo.toml`，`-version = "0.1.0"` / `+version = "0.2.0"`）。
- 因此 **2026-12-15 至 2026-12-22 之间由 0.1.0 构建写入的 revision，其 `compiler` 字段值是 `metric-compiler/0.1.0/038`**，与当前常量失配。`CHANGELOG.md:16` 记录 `[0.1.0] - 2026-12-19` 已作为发布版本存在。
- 该次 bump **没有**伴随任何 `metric.revisions.snapshot` 迁移脚本（`crates/metric-catalog/` 下只有 `upgrade-039.sql`、`upgrade-042.sql`，均不改 `snapshot` 正文，见 1.6）。

### 1.2 Snapshot 结构体与 serde 属性

`crates/metric-catalog/src/snapshot.rs:70-83`：

```
70  #[derive(Deserialize, Serialize)]
71  #[serde(deny_unknown_fields)]
72  pub(super) struct Snapshot {
73      format: u32,
74      compiler: String,
75      pub workspace: String,
...
83  }
```

- **`deny_unknown_fields`：有**（`:71`）。旧快照多出任何未知键即反序列化失败。
- **`skip_serializing_if`：`compiler` 与 `format` 都没有**（`:73-74` 裸字段）。对比同文件 `Reference.relation` / `Reference.upstream` 用了 `#[serde(default, skip_serializing_if = "Option::is_none")]`（`:31-38`）——这是可用的先例。
- **`compiler` 类型是 `String`（owned），不是 `&'static str`**（`:74`）；字段私有（无 `pub`），因此 crate 内 `crate::tests` 不能直接读写该字段，只能经 `serde_json::Value` 往返（可见性：私有字段仅在 `snapshot` 模块及其子模块可见）。
- 序列化字段顺序即声明顺序：`format, compiler, workspace, actor, input_dialect, semantic_profile, metric_view, sources, catalog, queries`。`serde_json::to_string` 输出紧凑 JSON（无空格），这是 1.5 字节级比对的前提。

### 1.3 创建 / 序列化（写）路径

- 唯一构造点：`Directory::prepare_with` 组装 `Snapshot { format: FORMAT, compiler: COMPILER.to_owned(), ... }` —— `crates/metric-catalog/src/snapshot.rs:176-198`（`format` 在 `:177`，`compiler` 在 `:178`）。
- 写入前校验：`snapshot.validate()` —— `crates/metric-catalog/src/store.rs:307`（在 `spawn_blocking` 内，`:304-315`）。
- 序列化与尺寸：`let text = serde_json::to_string(&snapshot)` —— `crates/metric-catalog/src/store.rs:316`；`text.len() > MAX_REQUEST_BYTES` → `TooLarge`（`:317-319`）。
- checksum 与 INSERT：`&checksum(revision, &text)` —— `crates/metric-catalog/src/store.rs:337`，写入 `metric.revisions(...,snapshot,checksum)`（`:330-339`）。
- `checksum` 定义：`Sha256(revision.to_be_bytes() || text)` —— `crates/metric-catalog/src/store.rs:85-91`。
- 表结构约束：`snapshot text NOT NULL CHECK (octet_length(snapshot) <= 262144)`、`checksum bytea NOT NULL CHECK (octet_length(checksum) = 32)` —— `crates/metric-catalog/schema.sql:22-23`。
- 测试用构造入口（`#[cfg(test)]`）：`Directory::snapshot` / `Directory::prepare` —— `crates/metric-catalog/src/snapshot.rs:140-150`。

### 1.4 校验（check_size）

`crates/metric-catalog/src/snapshot.rs:225-240`：

```
225  pub fn check_size(&self) -> Result<(), Error> {
226      if self.format != FORMAT
227          || self.compiler != COMPILER
228          || self.sources.len() != self.catalog.tables.len()
229      {
230          return Err(Error::Unavailable)
231      }
232      if serde_json::to_vec(self)...len() > MAX_REQUEST_BYTES { return Err(Error::TooLarge) }
```

- **精确匹配**（`!=`，非前缀/集合），失配即 `Error::Unavailable`。
- `Error::Unavailable` → HTTP `503` + `"CATALOG_UNAVAILABLE"`：`crates/metric-api/src/catalog.rs:118`。
- 调用者（全部会因失配而 503）：
  - `Snapshot::model()` —— `snapshot.rs:242-243`（`self.check_size()?` 后才 `validate_model`）。
  - `Snapshot::validate()` —— `snapshot.rs:263-280`（`:264` 调 `model()`，末尾 `:279` 再 `check_size()`）。
  - `registry::fields()` —— `crates/metric-catalog/src/store/registry.rs:21`（`snapshot.model()?`）。
  - `managed::discovery::describe()` —— `crates/metric-catalog/src/store/managed/discovery.rs:132`（`snapshot.model()?`）。
- `FORMAT` 与 `COMPILER` 在全仓只出现在 `snapshot.rs:11,12,177,178,226,227`（`git grep -n 'COMPILER' origin/main` 排除 `COMPILER_BUSY`/`COMPILER_CAPACITY` 后仅 3 处代码命中）。**没有任何 SQL 读取 `snapshot->>'compiler'`**（`git grep -n -i 'compiler' origin/main -- '*.sql'` 无命中）。

### 1.5 restore 路径（checksum → 反序列化 → validate → 重新序列化再比 checksum）

`crates/metric-catalog/src/store.rs:197-230`（`Session::restore`）：

| 步骤 | 行号 | 事实 |
|---|---|---|
| 第一次 checksum | `:200-202` | `checksum(revision, text) != row.checksum` → `Unavailable` |
| 反序列化 | `:203` | `serde_json::from_str::<Snapshot>(text)`，失败 → `Unavailable`（`deny_unknown_fields` 在此生效） |
| 身份/名称/作者复核 | `:204-209` | 不符 → `Unavailable` |
| 来源权限 | `:210` | `snapshot.check_access(&self.principal)?` |
| 并发许可 | `:212-214` | `planners.try_acquire_owned()` 失败 → `Unavailable` |
| validate | `:217` | `snapshot.validate().map_err(|_| Error::Unavailable)?` —— **这里触发 `check_size` 的 compiler 精确匹配** |
| 重新序列化 | `:218` | `serde_json::to_string(&snapshot)` |
| 第二次 checksum | `:219-221` | 与库内 checksum 再比一次，不符 → `Unavailable` |

`validate()` 会**改写** `queries[].schema`（`snapshot.rs:276-278`，用当前编译器重编译登记 SQL 得到的 `output_schema`），所以第二次 checksum 实际同时校验「当前解析器语义能逐字复现旧快照」。

### 1.6 rebuild 路径

`crates/metric-catalog/src/store/registry.rs:233-269`（`rebuild`，由 `upgrade_registry` 在格式 4→5 事务内调用，`:182`）：

- `:246-247` 反序列化 `Snapshot`（失败 → `Invalid`）；
- `:248-254` checksum + workspace/name/actor 复核（不符 → `Conflict`）；
- `:255` `snapshot.validate()?` —— 同样触发 compiler 精确匹配；
- `:256-258` **`serde_json::to_string(&snapshot) != text` → `Conflict`**（逐字节比对，比 restore 更严：连 checksum 都不重算，直接要求文本相同）；
- `:259` `fields(&snapshot)?`（再次 `model()`）；`:264` `index(...)`。

### 1.7 「stored snapshot 里的 compiler 值从哪来、restore 时是否会被当前常量覆盖」——确切答案

- **来源**：写入时由当时运行二进制的常量填充，`snapshot.rs:178` `compiler: COMPILER.to_owned()`；随后 `store.rs:316` 序列化、`store.rs:337` 计算 checksum，一起落库（`schema.sql:22-23`）。
- **restore 时不会被覆盖**：`restore`（`store.rs:197-230`）与 `rebuild`（`registry.rs:233-269`）都只做「反序列化 → 校验 → 原样重新序列化」，**没有任何一处把 `compiler` 重新赋值为当前常量**；`Snapshot` 也没有 `Default`/构造重写路径（唯一构造点是 `snapshot.rs:176-198`，只在写路径被调用）。
- 因此：**解耦（放宽/多值/不比较 compiler）不会破坏 round-trip 与二次 checksum**——因为参与二次 checksum 和 rebuild 逐字比对的仍是**库内原值**。反过来，**任何在读取时把 `compiler` 归一化为当前常量、或给 `Snapshot` 新增无 `skip_serializing_if` 的字段**的做法，会立刻让 `store.rs:219` 与 `registry.rs:256` 失败。

### 1.8 全仓读写 compiler 串的位置（穷举）

| 类别 | 位置 | 事实 |
|---|---|---|
| 定义 | `crates/metric-catalog/src/snapshot.rs:12` | 唯一常量 |
| 写入 | `crates/metric-catalog/src/snapshot.rs:178` | 唯一构造赋值 |
| 校验 | `crates/metric-catalog/src/snapshot.rs:227` | 唯一比较 |
| 序列化输出 | `crates/metric-catalog/src/store.rs:20-25`（`Revision` derive `Serialize`，含 `snapshot`）+ `crates/metric-api/src/catalog.rs:361-362`（`show` 直接 `Json(result)`） | **`compiler` 出现在 `GET /v1/assets/models/{name}/revisions/{revision}` 响应体里**（对外可见，但非独立合同字段） |
| SQL | 无 | 没有任何 `.sql` 读 `compiler` |
| 测试 / fixture | **无** | `git grep -n '"compiler"' origin/main` 零命中；`crates/metric-cli/tests/fixtures/*.json` 无快照文本；无 golden snapshot 文本 |
| specs | 仅文字描述，无值断言 | `specs/038-model-catalog/spec.md:36`「快照包含格式及编译器标识」 |
| docs | `docs/blog/rust-code-reading-guide.md:288`「快照 `format` 与 `compiler`｜`snapshot.rs`｜制约旧定义的可重建性，升级须演练旧库恢复」；`docs/agent/specs/2026-12-26-cross-layer-http-contract-draft.md:50`、`:94`（明确记录本风险） | 需同步 |
| evidence.md | 无任何切片断言 compiler 串的值 | `git grep -n -i compiler origin/main -- specs` 仅命中 000/001/002/011/012/028/053/062 的无关内容 |

## 2. 解耦方案评估（按可行性排序）

### 2.0 结论摘要

- **(a) 可行且最小**，但**只覆盖 0.2.0 时期写入的 revision**；0.1.0 时期（2026-12-15—2026-12-22）写入的 revision 今天已经失配，冻结当前值**不能**救回它们。
- **(b) 是 (a) 的必要补充**，且是唯一能救回 0.1.0 时期数据的低风险手段；不需要 DDL、不需要重写 `snapshot` 文本。
- **(c) 不推荐**：会改 `metric.revisions.snapshot` 字节与 `checksum`，与 `specs/053-catalog-registry/spec.md:7`（H5301「重跑保持 ID、**快照字节、摘要**、请求重放和事件数」）的既有断言正面冲突，且不可逆。

### 2.1 方案 (a)：把 COMPILER 改成与 crate 版本脱钩的显式常量，且**保持当前值不变**

**改法（最小）**：把 `snapshot.rs:12` 从 `concat!(..., env!("CARGO_PKG_VERSION"), ...)` 改为字面量，值仍为 `metric-compiler/0.2.0/038`：

```
const COMPILER: &str = "metric-compiler/0.2.0/038";
```

**核实结果**：

| 问题 | 答案 | 依据 |
|---|---|---|
| 现有已存快照里的 compiler 具体是什么值 | **没有仓库内实例可查**：唯一构造处 `snapshot.rs:178` 用当前常量；仓库无 fixture / golden 文本 / 测试断言任何具体值（`git grep -n '"compiler"' origin/main` 零命中）。实际值取决于**写入时运行的二进制**：0.2.0 构建 → `metric-compiler/0.2.0/038`；2026-12-22 之前的 0.1.0 构建 → `metric-compiler/0.1.0/038`（`git show 6d8d992 -- Cargo.toml`；038 于 2026-12-15 合入 `5eca376`） | 1.1、1.7、1.8 |
| 保持值不变是否即可让既有 revision 继续 restore | **对 0.2.0 时期写入的 revision：是**（`snapshot.rs:227` 精确匹配通过，`store.rs:219` 与 `registry.rs:256` 的字节比对不受影响，因为 `compiler` 原值保留）。**对 0.1.0 时期写入的 revision：否**，它们在今天已经 503，冻结当前值不会改变这一点 | `snapshot.rs:227`、`store.rs:200-221`、`registry.rs:255-258` |
| 后续 crate 版本 bump 是否不再触发 503 | **是**。改成字面量后 `Cargo.toml:18` 的任何变化都不再进入该串；`snapshot.rs:12` 不再引用 `env!` | `snapshot.rs:12`、`Cargo.toml:18` |

**改动文件清单**：`crates/metric-catalog/src/snapshot.rs`（仅第 12 行）。

**是否需要 DDL**：否。`metric.revisions` 结构不变（`schema.sql:14-27`），`metric.format` 版本不变。

**是否改对外合同**：
- HTTP 形状：不变（`snapshot.compiler` 仍是同一字符串）。
- 错误码串 / 状态码：不变（`crates/metric-api/src/catalog.rs:118` 仍是 503 `CATALOG_UNAVAILABLE`）。
- 唯一可观察变化：未来 crate 版本升级后，**新写入 revision 的 `compiler` 字段不再反映真实 crate 版本**（见 §6）。

**是否影响既有断言与证据文件**：无。仓库内没有任何测试或 fixture 断言该串的值（1.8）；`specs/038-model-catalog/spec.md:36` 只要求「快照包含格式及编译器标识」，字面量仍满足。需同步的只有文档：`docs/blog/rust-code-reading-guide.md:288`、`docs/agent/specs/2026-12-26-cross-layer-http-contract-draft.md:50`、`:94`。

**残留风险**：`metric-compiler` 的语义改动将不再有任何机器门禁阻止它进入旧快照的 restore/rebuild——这正是需要 §3 的判定规则来补。

### 2.2 方案 (b)：双值（或多值）接受窗口

**最小改法**：`snapshot.rs:12` 保留为字面量当前值；把 `snapshot.rs:226-229` 的精确比较改为对**受控常量集合**的成员判断：

```
const COMPILER: &str = "metric-compiler/0.2.0/038";
const ACCEPTED: [&str; 2] = ["metric-compiler/0.2.0/038", "metric-compiler/0.1.0/038"];
// check_size: || !ACCEPTED.contains(&self.compiler.as_str())
```

- 写入仍只写 `COMPILER`（`snapshot.rs:178` 不变），窗口只影响**读取校验**。
- 集合用 `const` 数组而非运行时配置：避免引入部署配置面与 `deny_unknown_fields` 之外的合同。
- **不得**在读取时把 `self.compiler` 归一化/改写（会破坏 `store.rs:219` 与 `registry.rs:256`）。

**改动文件清单**：`crates/metric-catalog/src/snapshot.rs`（第 12 行 + `check_size` 第 226-229 行）；新增单元测试（§4）。

**是否需要 DDL**：否。

**是否改对外合同**：否。HTTP 形状、错误码串、状态码全部不变；`show` 响应里 `compiler` 仍回显库内原值（`crates/metric-api/src/catalog.rs:361-362`），这恰好保留了可诊断性（§6）。

**窗口何时收敛**：
1. 先用只读 SQL 盘点存量（不改数据）：
   `SELECT snapshot::jsonb->>'compiler' AS c, count(*) FROM metric.revisions GROUP BY 1;`
2. 某旧值计数归零（且确认无离线备份会被再次 `pg_restore` 回灌）后，从 `ACCEPTED` 移除该值。
3. 收敛判据必须同时覆盖 `pg_dump`/`pg_restore` 路径：`specs/042-asset-lifecycle/evidence.md:17` 与 `specs/063-catalog-acceptance/spec.md:45` 都演练「把备份恢复到另一个空库」，恢复出的旧行同样要能 restore。

**收敛时如何迁移**：**不做数据迁移**。旧值行保持原样继续可读；只有在 §3 判定为「破坏性变更」时才统一 bump 常量，届时旧值行将不可读——所以收敛前必须先完成 §3 的规则落地与 §4 的回归测试。

**是否影响既有断言与证据文件**：无（无值断言，见 1.8）。`specs/053-catalog-registry/spec.md:7` 的「快照字节、摘要不变」不受影响，因为本方案不改库内字节。

### 2.3 方案 (c)：全量快照迁移（仅在 a/b 都不可行时）

**前提**：本方案**不可逆**（改写已提交正文与摘要），且与既有断言冲突，**不建议**在未获 owner 明确授权前执行。

**先例**：
- `crates/metric-catalog/upgrade-039.sql:1-8`：`BEGIN` → `LOCK TABLE metric.format, metric.revisions IN ACCESS EXCLUSIVE MODE` → 改 `metric.format` 版本 → 建 GIN 索引 → `COMMIT`。**不改 `snapshot` 正文**。
- `crates/metric-catalog/upgrade-042.sql:1-24`：`pg_advisory_xact_lock(41001)` + `LOCK TABLE metric.format IN ACCESS EXCLUSIVE MODE` → `DO $$ ... RAISE EXCEPTION 'expected metric format 3'` 前置校验 → 建 `metric.retirements` → 改格式版本 → `COMMIT`。**同样不改 `snapshot` 正文**。
- 结论：**仓库内没有「重写 `metric.revisions.snapshot` 文本」的先例**；本方案是全新风险面。

**迁移脚本要点（若必须做）**：
1. `BEGIN;` + `LOCK TABLE metric.revisions IN ACCESS EXCLUSIVE MODE;`（沿用 `upgrade-039.sql:2` 的锁风格），并 `SELECT pg_advisory_xact_lock(41001);`（沿用 `upgrade-042.sql:2`）。
2. **必须做纯文本替换，不能用 `jsonb` 往返**：`registry.rs:256` 要求 `serde_json::to_string(&snapshot) == text` 逐字节相等，而 `jsonb` 会重排键序；serde 输出是紧凑 JSON（`store.rs:316`），因此用
   `UPDATE metric.revisions SET snapshot = replace(snapshot, '"compiler":"metric-compiler/0.1.0/038"', '"compiler":"metric-compiler/0.2.0/038"') WHERE snapshot LIKE '%"compiler":"metric-compiler/0.1.0/038"%';`
3. **checksum 必须随之重算**（`store.rs:85-91`：`sha256(revision 的 8 字节大端 || snapshot 文本)`）：
   `UPDATE metric.revisions SET checksum = sha256(decode(lpad(to_hex(revision),16,'0'),'hex') || convert_to(snapshot,'UTF8')) WHERE ...;`
   （依赖 PostgreSQL 11+ 的 `sha256(bytea)`；具体函数可用性**未核实**——本轮未连接任何数据库。）
4. `metric.format` 版本是否要动：**不需要**（`FORMAT` 与库格式是两套，`snapshot.rs:11` vs `store.rs:56-58`/`registry.rs:130-138`）。若动了会连带 `check_version` 白名单（`store.rs:57` 的 `&[2]`、`managed.rs:239` 的 `&[4,5]`）。
5. 前置校验与失败回滚：仿 `upgrade-042.sql:4-9` 的 `DO $$ ... RAISE EXCEPTION`；整个脚本单事务，失败即 `ROLLBACK`，库保持原状（`specs/053-catalog-registry/spec.md:8` H5302 要求「不得留下部分迁移」）。
6. **停机窗口**：必须停服（`specs/041-service-governance/spec.md:3`、`docs/operations.md:101-108` 的「停服备份后执行」口径），并先 `pg_dump`（`specs/042-asset-lifecycle/evidence.md:17` 的 `-Fc -n metric` 先例）。
7. **失败回滚**：只能靠 `pg_dump`/`pg_restore` 整库回滚；没有逐行回滚路径（checksum 与正文一起被改写）。
8. **不可逆标注**：本动作改写已提交正文与摘要，事后无法从库内区分「迁移过」与「原生写入」，且会使既有 evidence（`specs/053-catalog-registry/evidence.md:15`「H5301、H5305 核对历史快照和校验和逐字不变」）失去可复核基线。

**改动文件清单**：新增 `crates/metric-catalog/upgrade-0XX.sql`；`docs/operations.md:101-108` 的升级表新增一行；`docs/guides/catalog.md` 同步；新切片 `specs/<编号>/`（`scripts/check_specs.py:19-21` 要求 `spec.md`/`plan.md`/`tasks.md`/`evidence.md` 齐全，`:40-42` 要求 `spec.toml` 的验收 ID 与 `spec.md` 中 `H\d{3,}` 一一对应）。

**是否改对外合同**：不改 HTTP 形状/错误码/状态码，但**改 `show` 响应体里 `compiler` 字段的历史值**（`crates/metric-api/src/catalog.rs:361-362`），属对外可见的数据变更。

## 3. 「何时才允许变更语义能力版本」的判定规则（可执行判据）

### 3.1 相关现状事实

| 事实 | 位置 |
|---|---|
| 定义体 YAML 只接受 `version: 0.1`（常量 `VERSION = "0.1"`） | `crates/metric-compiler/src/metric_view.rs:20`；校验 `:216-218`（不符 → `只支持version 0.1`）；缺失 version → `:226-228` |
| 根键白名单只有 5 个：`version, source, filter, dimensions, measures` | `crates/metric-compiler/src/metric_view.rs:209` |
| 维度/度量条目键白名单只有 `name, expr` | `crates/metric-compiler/src/metric_view.rs:184`；缺一即拒 `:192-194` |
| **未知键直接报错**（定位到该键路径） | `crates/metric-compiler/src/metric_view.rs:147-149`（`未知字段{key}`，错误码 `InvalidDefinition`/`Stage::Definition`，见 `:36-43`） |
| 重复键报错 | `crates/metric-compiler/src/metric_view.rs:150-152` |
| 不支持锚点 / tag / 别名 / 多文档 | `crates/metric-compiler/src/metric_view.rs:71-79`、`:98`、`:238-240` |
| 解析结果结构 `MetricView { source, filter, dimensions, measures }`，**没有显示名/口径说明/同义词字段** | `crates/metric-compiler/src/metric_view.rs:29-34` |
| 快照里存的是**定义体原文**（不透明文本），不是解析结果 | `crates/metric-compiler/src/contract.rs:89-95`（`MetricViewInput { name, definition }`，`deny_unknown_fields`）；`crates/metric-catalog/src/snapshot.rs:79`、`:183-186` |
| restore/rebuild 会用**当前解析器**重解析该原文并重编译登记 SQL，再把 `queries[].schema` 写回快照 | `crates/metric-catalog/src/snapshot.rs:263-280`（`:276-278` 写回 schema） |
| 快照新增字段会因 `deny_unknown_fields` 拒绝旧行；新增字段若无 `skip_serializing_if` 会破坏逐字比对 | `crates/metric-catalog/src/snapshot.rs:71`；`crates/metric-catalog/src/store.rs:219`；`crates/metric-catalog/src/store/registry.rs:256`；可用先例 `snapshot.rs:31-38` |

### 3.2 必须变更语义能力版本常量（破坏性）

任一条成立即判为破坏性，必须 bump 常量并按 §2.2 开接受窗口 + §4 加回归：

1. **输出 schema 变化**：任一已存（definition, catalog, queries）三元组在 `Snapshot::validate()` 后产出的 `queries[].schema` 字节与之前不同（`snapshot.rs:263-280`）→ `store.rs:219` 二次 checksum 与 `registry.rs:256` 逐字比对必失败。
2. **接受集收窄**：此前可写入的 definition / 来源合同 / 登记 SQL 现在被拒（`validate_model`、`model.compile`：`snapshot.rs:244-273`；`registry.rs:220` 的 `validate_table`）。
3. **语义改变而语法不变**：绑定、类型推导、聚合展开、规划形状、时间/粒度规则的任何改动（`crates/metric-compiler/src/definition.rs`、`planner.rs`、`sql/`），即使 YAML 键集不变。
4. **既有键语义变化**：例如把 `filter` 改为必填、改变 `measures` 空列表的处理（`metric_view.rs:221`、`:232-234`）、改变标量/null 分类（`:82-101`）。
5. **YAML `version` 接受集变化**：若开始要求 `0.2` 或拒绝 `0.1`（`metric_view.rs:20`、`:216-218`）——旧 `0.1` 原文将无法 restore。
6. **给 `Snapshot` 增加字段但未用 `#[serde(default, skip_serializing_if = "Option::is_none")]`**（`snapshot.rs:71` + `store.rs:219` + `registry.rs:256`）。
7. **改变写入时的 `format` 或来源/表数量不变量**（`snapshot.rs:11`、`:228`）。

### 3.3 不得变更常量（兼容扩键，对应已定裁决「在 0.1 上扩键」）

以下全部成立时**不得** bump 常量（本次「显示名、口径说明、同义词列表」扩键属于此类）：

1. 只在 `metric_view.rs:209` 根白名单与 `:184` 条目白名单中**新增可选键**；所有已存 definition 原文不含这些键，因此旧文本的解析结果与现在逐字相同。
2. 新键只承载元数据，**不参与**绑定、规划、类型推导与输出 schema；`queries[].schema` 逐字不变。
3. `version` 仍只接受 `"0.1"`（`metric_view.rs:20`、`:216-218`），`Snapshot.format` 仍为 1（`snapshot.rs:11`），`Snapshot` 结构与序列化形状不变。
4. 未知键与重复键仍然拒绝（`metric_view.rs:147-152`）——扩键只加白名单条目，不放宽为「忽略未知键」。
5. 显示名等**从已存的 `definition` 原文在读取时解析得出**，不新增 `Snapshot` 字段（`contract.rs:89-95` 已把原文完整保存，`snapshot.rs:79`）。
6. 若确实必须新增 `Snapshot` 字段：必须 `#[serde(default, skip_serializing_if = "Option::is_none")]`，且保证所有旧行该字段为 `None`（先例 `snapshot.rs:31-38`）。

**可执行判据（单条命令式检查）**：对候选改动，取任一已存 definition 原文，跑「反序列化 → `validate()` → `serde_json::to_string`」，与改动前的输出**逐字节比对**；不相等即破坏性（走 §3.2），相等即兼容扩键（走 §3.3，不得 bump）。

**注意（写入侧合同变化）**：扩键会让此前返回 `INVALID_DEFINITION`（未知字段）的输入变为被接受——这是写入时 422 边界的**放宽**，需要在 `specs/` 切片里记录，但不构成 restore 破坏性。

## 4. 503 回归测试设计

### 4.1 测试 A：旧 compiler 值仍能通过校验（不需要 PostgreSQL）

- **落点**：`crates/metric-catalog/src/tests.rs`，新增独立 `#[test]`（建议名 `legacy_compiler_values_still_restore`），与既有 `validates_snapshot`（`:261-319`）并列。
- **可用夹具**：`configuration()`（`:84-91`）、`draft()`（`:93-100`）、`Directory::new` + `authenticate`（`:28`、`:118`）、`Directory::snapshot`（`snapshot.rs:140-145`，`#[cfg(test)]`）。
- **写法要点**：`Snapshot.compiler` 是私有字段（`snapshot.rs:74`），`crate::tests` 不能直接赋值；用 `serde_json::to_value(&snapshot)` → 改 `["compiler"]` 为旧值 → `serde_json::from_value::<Snapshot>` 往返。类型 `Snapshot`（`pub(super)`）与其 `pub` 方法 `check_size()`（`:225`）、`validate()`（`:263`）、`model()`（`:242`）在 crate 内可见。
- **断言**：
  1. 旧值（`metric-compiler/0.1.0/038`）→ `validate()` / `check_size()` 为 `Ok`；
  2. `serde_json::to_string(&snapshot)` 与改写后的文本**逐字相等**（复刻 `registry.rs:256` 的条件，防止未来实现把 compiler 归一化）；
  3. 未知/未来值（例：`metric-compiler/9.9.9/999`）→ `Err(Error::Unavailable)`（保留保护，避免窗口退化为「全放行」）；
  4. `format` 失配（改成 2）仍 → `Unavailable`（`snapshot.rs:226`）。
- **是否需要 PostgreSQL**：不需要。
- **是否需要 `#[ignore]` / 登记 `specs/ignored-tests.toml`**：不需要（无外部依赖）。
- **是否需要登记验收 ID**：`scripts/check_specs.py:23-42` 只校验 `spec.toml` 中已登记的 `test_file`/`test_name` 与 `spec.md` 的 `H\d{3,}` 一一对应；新增单元测试不强制登记。若要挂验收 ID，需同时在对应 `spec.md` 加 `H\d{3,}` 并在 `spec.toml` 加 `[[acceptance]]`（`:40-42` 会因「验收映射缺失或多余」报错）。
- **命令**：
  - `cargo test --locked -p metric-catalog --lib legacy_compiler`
  - 全量：`cargo test --locked -p metric-catalog --lib`

### 4.2 测试 B：旧 revision 端到端 restore 不返回 503（需要 PostgreSQL）

- **落点**：`crates/metric-cli/tests/catalog.rs::postgres_revisions`（函数 `:351-353`，`#[ignore = "requires local initdb, pg_ctl, psql and a non-root account"]`，登记于 `specs/ignored-tests.toml:120-127`，验收 ID `H3803` 见 `specs/038-model-catalog/spec.toml:14-17`）。
- **既有可复用的直接改库先例**：`:545`（`REVOKE INSERT ON metric.revisions`）、`:564`（`UPDATE metric.revisions SET snapshot = '{}' WHERE revision=1`）、`:571`（`DELETE FROM metric.format`）；既有 503 断言在 `:546-562` 与 `:565-569`。
- **新增断言**：
  1. `UPDATE metric.revisions SET snapshot = replace(snapshot, '"compiler":"metric-compiler/0.2.0/038"', '"compiler":"metric-compiler/0.1.0/038"') WHERE revision=1;` 并**重算 checksum**（`sha256(revision 的 8 字节大端 || snapshot)`，`store.rs:85-91`；SQL 侧写法见 §2.3 第 3 点，可用性**未核实**）；
  2. `show` 必须成功（HTTP 200），且响应里 `snapshot.compiler` 回显旧值（`crates/metric-api/src/catalog.rs:361-362`），**不得**是 `CATALOG_UNAVAILABLE`；
  3. 对照：只把 `format` 改成 2、或只让 `sources`/`catalog.tables` 长度失配时，仍必须 `CATALOG_UNAVAILABLE`（`snapshot.rs:226-231`）；
  4. 对照：篡改正文但**不**重算 checksum 时仍必须 `CATALOG_UNAVAILABLE`（`store.rs:200-202`）。
- **是否需要 `#[ignore]` 并登记**：该测试已 `#[ignore]` 且已登记；**只在函数体内追加断言，不新增 `#[ignore]` 属性**，因此 `specs/ignored-tests.toml` 无需改动（`scripts/check_ignored_tests.py` 校验的是「源码 `#[ignore]` ↔ 清单」一一对应，见 `docs/engineering/ignored-tests.md`）。
- **命令**：`cargo test --locked -p metric-cli --test catalog -- --ignored --nocapture postgres_revisions`（`--include-ignored` 用法见 `specs/038-model-catalog/evidence.md:13`）。

### 4.3 测试 C（可选）：rebuild / 升级路径仍接受旧值

- **落点**：`crates/metric-cli/tests/catalog/governance/registry.rs`（`registry_upgrade` / `registry_rollback` / `registry_write` / `registry_declared_dependency` / `registry_history`，登记于 `specs/ignored-tests.toml:360-403`），覆盖 `registry.rs:233-269` 的逐字比对（`:256`）。
- **命令**：`cargo test --locked -p metric-cli --test catalog -- --ignored --nocapture registry`（参照 `specs/053-catalog-registry/evidence.md:11` 的 `--ignored upgrade --test-threads=1`）。
- **不要**在 `crates/metric-cli/tests/catalog/acceptance/` 下新增文件或测试：`boundary.rs:56-66` 断言目录内文件名恰为 6 个（`boundary.rs, end_to_end.rs, isolation.rs, observability.rs, scale.rs, upgrade.rs`），`:79-101` 断言 `ignored == 5`（`:101`），且 `:89-97` 要求每个测试都有 `#[ignore]` 且原因含「PostgreSQL」；新增会同时打破 `assert_eq!(names, [...])` 与 `assert_eq!(ignored, 5, ...)`，并必须同步 `specs/ignored-tests.toml` 与 `specs/063-catalog-acceptance/spec.toml`。

### 4.4 门禁命令

- 全量：`python3 scripts/check.py`（九阶段：`scripts/check.py:19-29`：test_harness、check_specs、fmt、clippy、test、doc、check_split、check_tls、check_console；日志 `.artifacts/check.log`）。
- 单独校验（需 Python 3.11+）：`python3.11 scripts/check_specs.py`、`python3.11 scripts/check_ignored_tests.py`、`python3.11 scripts/test_check_ignored_tests.py`。

## 5. 与既有断言 / 证据的冲突面

### 5.1 specs/ 中涉及快照格式或编译器标识的条目（逐条）

| 位置 | 断言内容 | 与方案的关系 |
|---|---|---|
| `specs/038-model-catalog/spec.md:36` | 「版本返回 `revision,created_at,snapshot`，快照包含**格式及编译器标识**、工作区、作者、方言、profile、视图、来源版本、有序 catalog、登记 SQL 与输出合同」 | (a)/(b) 仍满足（字段与形状不变）；(c) 满足但**改写历史值** |
| `specs/038-model-catalog/spec.md:38` | 「历史读取使用持久快照，权限按当前身份复核。完整版本快照另限 256 KiB」 | 不受影响（`snapshot.rs:232-238`、`store.rs:317-319`） |
| `specs/038-model-catalog/spec.md:40` | 错误码表：503「存储异常或忙」 | 不变（`crates/metric-api/src/catalog.rs:118`） |
| `specs/038-model-catalog/plan.md:13` | 「读取时核对版本号与正文摘要，再次校验定义、重编译并比对包含输出字段的完整快照。**校验和只检测损坏**」 | 明确 checksum 语义；解耦不改；**但 §2.3 的迁移会改写正文与 checksum，超出「只检测损坏」的既有语义** |
| `specs/038-model-catalog/spec.toml:4-22` | H3801→`crates/metric-catalog/src/tests.rs::validates_snapshot`（`:6-7`）；H3802→`restricts_access`（`:11-12`）；H3803→`crates/metric-cli/tests/catalog.rs::postgres_revisions`（`:16-17`）；H3804→`catalog_mode`（`:21-22`） | §4.1/§4.2 的落点都在已登记文件/函数内，映射不需改动 |
| `specs/038-model-catalog/tasks.md:4` | 「来源验证、权限与快照测试，见 `validates_snapshot` 和 `restricts_access`」 | 不受影响 |
| `specs/038-model-catalog/evidence.md:13`、`:17` | 专项命令与 H3803「篡改正文触发完整性拒绝」 | §4.2 追加断言与既有断言同处一个测试，需保持既有断言不变 |
| `specs/039-lineage-check/plan.md:4` | 「目录保留 038 的快照及摘要编码」 | (a)/(b) 不改字节，无冲突；(c) 冲突 |
| `specs/039-lineage-check/evidence.md:11` | 「升级测试用无声明快照恢复格式 1 约束并移除索引，验证新服务拒绝旧格式，再执行 `upgrade-039.sql` 并成功重放原创建请求」 | 重放路径经 `store.rs:232-252` → `restore`，受 compiler 校验影响；(a)/(b) 保持可通过 |
| `specs/053-catalog-registry/spec.md:7`（H5301） | 「重跑保持 ID、**快照字节、摘要**、请求重放和事件数」 | **(c) 直接冲突**；(a)/(b) 无冲突 |
| `specs/053-catalog-registry/spec.md:8`（H5302） | 「损坏摘要或中途失败均不得留下部分迁移」 | (c) 需沿用单事务 + 前置 `RAISE EXCEPTION` |
| `specs/053-catalog-registry/evidence.md:11`、`:15` | 「H5301、H5305 核对**历史快照和校验和逐字不变**」；`pg_dump`/`pg_restore` 后重放创建请求 | (c) 会摧毁「逐字不变」的可复核基线 |
| `specs/058-schema-evolution/spec.md:44` | 503 `CATALOG_UNAVAILABLE` = 「合同或快照摘要不符、规划并发已满」 | 放宽 compiler 校验**不改变**该 503 的其他触发条件；需在文档中说明 compiler 失配不再属于该集合 |
| `specs/042-asset-lifecycle/spec.md:22`（H4205）、`evidence.md:17`、`:23` | 格式 3 备份恢复演练、「复验原始快照与审计」 | (a)/(b) 无冲突；(c) 需重新演练 |
| `specs/063-catalog-acceptance/spec.md:14` | 「验收测试放在 `crates/metric-cli/tests/catalog/acceptance/`，需要外部环境的用 `#[ignore]` 标注并写明依赖」 | 约束 §4.3：不要在该目录新增测试 |
| `specs/063-catalog-acceptance/spec.md:45`（H6302） | 「重放同一创建请求的应答与升级前一致；把同一备份恢复到另一个空库，格式 4 的旧状态仍可用」 | 若走 (b)，恢复出的旧 compiler 行必须仍可用 → 窗口收敛判据必须覆盖 `pg_restore` 路径 |
| `specs/063-catalog-acceptance/spec.md:49`（H6306）、`:53-55` | 「不改数据库格式，不改部署配置，不改 API 与 CLI 合同」；`boundary.rs` 映射见 `specs/063-catalog-acceptance/spec.toml:34-38` | (a)/(b) 满足；(c) 需新增切片与登记 |

**结论**：`specs/` 下**没有任何切片断言 compiler 串的具体值**（`git grep -n -i compiler origin/main -- specs` 仅命中 000/001/002/011/012/028/053/062 的无关内容）。冲突面集中在 **H5301「快照字节、摘要不变」**（仅 (c) 触发）与 **063 的边界断言**（仅在 acceptance 目录新增测试时触发）。

### 5.2 063-catalog-acceptance 与 boundary 断言是否受影响

- `crates/metric-cli/tests/catalog/acceptance/boundary.rs:56-66`：断言 acceptance 目录文件名恰为 6 个 → **只要不在该目录新增文件就不受影响**。
- `boundary.rs:79-83`：断言只有 `end_to_end.rs`/`isolation.rs`/`observability.rs` 启动后端容器。
- `boundary.rs:84-101`：`ignored` 计数断言 `assert_eq!(ignored, 5, ...)`（`:101`），且每个非 boundary 文件的每个 `#[test]` 都必须有 `#[ignore]` 且原因含「PostgreSQL」（`:89-97`）→ **在该目录新增任何测试都会失败**，必须同步改 `boundary.rs:101` 与 `specs/ignored-tests.toml`。
- `boundary.rs:34-38`：断言 `acceptance.rs` 根模块不直接声明 `#[test]`、不含外部集成名。
- 063 的 `packaged_upgrade_and_restore`（`acceptance/upgrade.rs`，登记 `specs/ignored-tests.toml:178-186`）用**当前二进制**创建 revision，因此不会自然覆盖历史 compiler 值——这正是 §4.2 需要显式改库的原因。

### 5.3 docs 是否需同步

| 文件 | 需要同步的内容 |
|---|---|
| `docs/blog/rust-code-reading-guide.md:288` | 「快照 `format` 与 `compiler`｜`snapshot.rs`｜制约旧定义的可重建性，升级须演练旧库恢复」→ 需说明 compiler 与 crate 版本解耦、以及新的判定规则（§3） |
| `docs/agent/specs/2026-12-26-cross-layer-http-contract-draft.md:50`、`:94` | 已明确记录「`COMPILER` 常量 bump 会让全部既有快照失效 → `Error::Unavailable(503)`」与「是否升 `0.2` 待裁决」→ 需按本报告结论更新（该文件属 `2bdd2ba..origin/main` 新增，不影响 `crates/`/`specs/` 结论） |
| `docs/operations.md:101-108` | 升级表（起点 → 停服备份后执行的 SQL）→ 仅 (c) 需新增一行；(a)/(b) 无需改 |
| `docs/guides/catalog.md:40` | 039 升级说明 → 仅 (c) 需同步 |
| `docs/engineering/semantic-tests.md`、`docs/engineering/sdd.md`、`docs/engineering/rust.md` | 本轮**未核实**其是否提及 compiler 串（`git grep -n -i compiler origin/main -- docs` 的命中中未见这三份文件的 compiler 断言）；若 §3 规则落地，建议在其中一处固化判据 |

## 6. 风险与未核实项

### 6.1 解耦后的可诊断性损失与补救

**损失**：解耦后 `snapshot.compiler` 不再记录真实编译器版本（`snapshot.rs:12` 不再含 `env!("CARGO_PKG_VERSION")`），因此「某 revision 是哪个解析器语义产出的」无法再从库内单字段直接读出。

**仍可用的定位手段（均有代码依据）**：
1. **`compiler` 字段仍被写入**（`snapshot.rs:178`），只是不再随 crate 版本变化——它变成「语义能力版本」，语义上仍可标识「产出的解析器语义代次」，只是不再等于 crate 版本号。
2. **库内仍保留完整可复现输入**：`definition` 原文（`contract.rs:89-95`）、`sources[].version` 与 `catalog.tables`（`snapshot.rs:80-81`）、`queries[].sql` 与 `queries[].schema`（`:82`）——任何 revision 都可离线重放比对。
3. **`queries[].schema` 是语义指纹**：restore 的二次 checksum（`store.rs:219`）与 rebuild 的逐字比对（`registry.rs:256`）会在解析器语义漂移时**失败**，即「漂移可被机器发现」，只是失败表现为 503 `CATALOG_UNAVAILABLE`（`crates/metric-api/src/catalog.rs:118`）而非可读诊断。
4. **建议补救（不需 DDL、不改对外合同）**：在 §2.2 的 `ACCEPTED` 窗口内**保留写入当前 crate 版本信息**——即继续把 `env!("CARGO_PKG_VERSION")` 写进 `compiler`（保持现状写入），只把 `check_size` 的比较从「精确等于当前值」改为「属于受控语义能力集合」。这样既不触发 503，又保留「哪一版二进制写的」这一诊断线索。代价是 `ACCEPTED` 需要显式枚举历史上出现过的值（当前已知：`metric-compiler/0.1.0/038`、`metric-compiler/0.2.0/038`）。
5. 若需要更强诊断，可另加**非门禁**的记录手段（例如在 `metric.revisions` 之外写审计事件），但那需要 DDL 与新切片，本轮不评估。

### 6.2 本轮未核实项（不推测）

1. **任何真实/持久数据库里 `metric.revisions.snapshot->>'compiler'` 的实际取值分布** —— 未核实（未连接任何数据库，未读取任何部署环境）。因此「是否存在 0.1.0 时期写入的行」**未核实**；§2.1/§2.2 的窗口必须先执行只读盘点 SQL 才能定案。
2. **PostgreSQL 侧 `sha256(bytea)` 与大端 `revision` 字节拼接的确切写法是否可用** —— 未核实（§2.3 第 3 点、§4.2 第 1 点为推导，未实测）。
3. **生产是否已发生过 503**：2026-12-22 的 `0.1.0 → 0.2.0` bump（`6d8d992`）在代码层面必然使 0.1.0 时期写入的 revision 失配，但**是否真实造成过 restore 失败未核实**（无部署/告警记录可查）。
4. **`docs/engineering/semantic-tests.md`、`sdd.md`、`rust.md` 是否包含 compiler 串相关约束** —— 未核实（本轮仅按 `git grep -i compiler -- docs` 的命中判断，未逐份通读）。
5. **`metric.format` 版本与 `Snapshot.format` 的耦合边界** —— 已核实两者独立（`store.rs:56-58` 的 `&[2]`、`managed.rs:239` 的 `&[4,5]`、`registry.rs:130-138` 的 4→5；`snapshot.rs:11` 的 `FORMAT = 1`），但**格式 5 之后是否还有未合入的格式演进计划** —— 未核实。
6. **`crates/metric-catalog/examples/catalog_upgrade.rs` 是否会读取或校验 compiler** —— 未核实（本轮未展开该文件；`git grep -n 'COMPILER'` 显示它不引用该常量，但未逐行确认其行为）。
7. **CI（`.github/workflows/ci.yml`、`ignored-tests.yml`）是否会对新增单元测试或 `postgres_revisions` 断言产生额外约束** —— 未核实（仅确认 `scripts/check.py:19-29` 的九阶段与 `ignored-tests.yml:91-110` 会跑清单校验）。
