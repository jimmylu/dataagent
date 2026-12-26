# 后端 metric view 源列 `sales.orders.amount` 的类型取证报告（只读事实核查）

- 仓库：`data_agent`（`/Users/jimmylu/orca/workspaces/data_agent/research-decimal-path`）
- 性质：只读核查。未修改任何仓库文件、未提交、未推送、未建分支、未评论 PR。
- 交付路径：`/tmp/rust2-decimal-path.md`（仓库之外）
- 取证方式：`git fetch origin` 后，全部 file:line 事实用 `git show origin/main:<path> | cat -n` 与
  `git grep -n ... origin/main -- <路径>` 取得；行号均为 `origin/main` 上的 1 基行号。

---

## 0. 基线核实（与任务给定基线的差异）

| 项 | 事实 |
|---|---|
| 已执行 `git fetch origin` | 是 |
| `origin/main` 当前 | `852d37d`（`Merge pull request #33 from jimmylu/jimmylu/validate-agent-joins`） |
| 任务给定基线 | `8c83c23` |
| `8c83c23` 是否为 `origin/main` 祖先 | 是（`git merge-base --is-ancestor 8c83c23 origin/main` → YES） |
| `8c83c23..origin/main` 提交数 | 26 |
| 本地 `main` | `30d3dd7`，`[origin/main: behind 203]`，缺 `crates/` 与 `specs/`；**未作为依据** |
| 当前工作树分支 | `jimmylu/research-decimal-path` @ `852d37d`，与 `origin/main` 同 commit |

### 0.1 `8c83c23..origin/main` 的 diff 是否触及 `crates/` 与 `specs/`

`git diff --stat 8c83c23 origin/main` 全部 21 个文件如下，**没有任何一个落在 `crates/` 或 `specs/`**：

```
.github/workflows/ci.yml
docs/agent/README.md
docs/agent/evals/data-snapshot-reproducibility.md
docs/agent/evals/eval-set-replan-facts.md
docs/agent/evals/eval-set-spec.md
docs/engineering/harness.md
pyproject.toml
src/genie/agents/definition.py
src/genie/backends/digest.py
src/genie/backends/seed.py
src/genie/cli.py
src/genie/workspace/seed.py
tests/conftest.py
tests/e2e/serve.py
tests/test_backend.py
tests/test_cli.py
tests/test_seed.py
tests/test_semantic.py
tests/test_session_startup.py
tests/test_snapshot_digest.py
uv.lock
```

结论：本报告全部 `crates/` 与 `specs/` 的 file:line 事实，在 `8c83c23` 与 `852d37d` 上**完全一致**，
基线前进不影响结论。

### 0.2 一处必须说明的基线差异：ADR-010 决策 5 不在 `origin/main` 上

| 文件 | `origin/main` | `origin/jimmylu/docs-adr-010-duckdb-semantic-rules`（`d681c30`） |
|---|---|---|
| `docs/decisions/010-duckdb-semantic-rules.md` | 70 行，只有 `### 1.`—`### 4.` 四个决策，**无决策 5** | 83 行，含 `### 5. 金额列精度与舍入`（第 56—66 行）与影响条目（第 73 行） |

任务提到的「ADR-010 决策 5」只存在于分支 `origin/jimmylu/docs-adr-010-duckdb-semantic-rules`。
本报告在引用决策 5 原文时**显式标注该分支**，不把它当作 `origin/main` 事实。
决策 5 原文（分支版 `docs/decisions/010-duckdb-semantic-rules.md:58`）：

> 金额列（源列）用 `decimal(18,2)`；**不做来源侧 CAST**。理由：金额的求和与比较必须精确到分；
> 浮点求和的结果依赖求和顺序（实测 B1 的期望值为 `16379.149999999998`）……

同文件第 62—64 行：

> **平台侧过渡期偏离**：平台演示数据与评测快照的金额列**暂为 DOUBLE**（`src/genie/backends/seed.py:78`：
> `amount DOUBLE, discount DOUBLE`）。…… **后端 metric view 侧按 `decimal(18,2)` 落地**，决策 5 的要求不变。

同文件第 73 行：

> **后端侧（毛销售额切片）**：金额列须为 `decimal(18,2)`；现有度量语法 `sum`／`avg`／`min`／`max`
> 只接受 int64 或 Decimal（`crates/metric-compiler/src/definition.rs:219-249`），与本条同向，
> 聚合是否接受 DOUBLE 列属该切片范围。

---

## 1. 后端今天有没有 `sales.orders` 这个源？

### 1.1 `crates/` 下 `sales.orders` 的每一处命中（全量，逐条分类）

`git grep -n "sales\.orders" origin/main -- crates/` 共 33 处命中，分布在 7 个文件。
**全部落在测试模块或测试夹具内，无一处是真实源、模型或已发布 revision。**

| # | file:line | 形态 | 分类 |
|---|---|---|---|
| 1 | `crates/metric-catalog/src/tests/domain.rs:155` | `{"sql":"SELECT region FROM prod.sales.orders","namespace":{}}` | 表名解析单测字符串 |
| 2 | `crates/metric-catalog/src/tests/domain.rs:156` | `{"sql":"SELECT region FROM sales.orders","namespace":{"catalog":"prod"}}` | 表名解析单测字符串 |
| 3 | `crates/metric-catalog/src/tests/domain.rs:167` | `{"sql":"SELECT region FROM prod.sales.orders"}` | 表名解析单测字符串 |
| 4 | `crates/metric-catalog/src/tests/domain.rs:168` | `{"sql":"SELECT region FROM sales.orders","namespace":{}}` | 表名解析单测字符串 |
| 5 | `crates/metric-catalog/src/tests/domain.rs:170` | `{"sql":"SELECT region FROM prod.sales.orders","namespace":{"workspace":"other"}}` | 表名解析单测字符串 |
| 6 | `crates/metric-cli/tests/catalog/acceptance.rs:339` | `let source = ["lab.sales.orders"];` | 验收测试 fixture 源名 |
| 7 | `crates/metric-cli/tests/catalog/acceptance.rs:346` | `"SELECT id FROM lab.sales.orders"` | 验收测试 SQL 字符串 |
| 8 | `crates/metric-cli/tests/catalog/governance/external/unity.rs:10` | `const QUERY: &str = "SELECT id FROM lab.sales.orders";` | 外部目录测试常量 |
| 9 | `crates/metric-cli/tests/catalog/governance/external/unity.rs:11` | `const DEFINITION: &str = "version: 1.1\nsource: lab.sales.orders\n..."` | 外部目录测试常量（注意 `version: 1.1`，非后端编译器的 `0.1`） |
| 10 | `crates/metric-cli/tests/catalog/governance/external/unity.rs:36` | `let source = ["lab.sales.orders"];` | 外部目录测试 fixture |
| 11 | `crates/metric-cli/tests/catalog/governance/external/unity.rs:810` | `Some((QUERY, "lab.sales.orders"))` | 外部目录测试断言 |
| 12 | `crates/metric-cli/tests/catalog/governance/external/unity.rs:817` | `Some((DEFINITION, "lab.sales.orders"))` | 外部目录测试断言 |
| 13 | `crates/metric-cli/tests/catalog/governance/external/unity.rs:964` | `&format!("{DATA}/tables/lab.sales.orders")` | 外部目录测试 HTTP 路径 |
| 14 | `crates/metric-providers/src/config.rs:572` | `config["providers"][0]["instance"]["scope"] = json!([["lab", "sales.orders"]]);` | provider 配置解析单测（`src/config.rs` 内的 `#[cfg(test)]` 断言） |
| 15 | `crates/metric-providers/src/unity/record.rs:184` | `const YAML: &str = "version: 1.1\nsource: lab.sales.orders\n..."` | Unity 记录映射单测常量 |
| 16 | `crates/metric-providers/src/unity/record.rs:318` | `(VIEW, Some("SELECT id FROM lab.sales.orders"), Some(&path))` | Unity 记录映射单测 |
| 17 | `crates/metric-providers/src/unity/record.rs:372` | `Some("SELECT id FROM lab.sales.orders")` | Unity 记录映射单测 |
| 18 | `crates/metric-providers/src/unity/record.rs:378` | `Some("SELECT id FROM lab.sales.orders")` | Unity 记录映射单测 |
| 19 | `crates/metric-providers/src/unity/record.rs:388` | `Some("SELECT id FROM lab.sales.orders")` | Unity 记录映射单测 |
| 20 | `crates/metric-providers/src/unity/record.rs:398` | `{"table":{"table_full_name":"lab.sales.orders"}}` | Unity 依赖解析单测 |
| 21 | `crates/metric-providers/src/unity/record.rs:400` | `Some("SELECT id FROM lab.sales.orders")` | Unity 记录映射单测 |
| 22 | `crates/metric-providers/src/unity/record.rs:608` | `Some(json!("lab.sales.orders"))` | Unity 记录映射单测 |
| 23 | `crates/metric-providers/src/unity/record.rs:624` | `{"dependencies":[{"table":{"table_full_name":"sales.orders"}}]}` | Unity 依赖解析单测 |
| 24 | `crates/metric-providers/tests/fixtures/unity-0.8.0-tables.json:173` | `"view_definition": "version: 1.1\nsource: lab.sales.orders\n..."` | 测试夹具 JSON |
| 25 | `crates/metric-providers/tests/fixtures/unity-0.8.0-tables.json:179` | `"table_full_name": "lab.sales.orders"` | 测试夹具 JSON |
| 26 | `crates/metric-providers/tests/fixtures/unity-0.8.0-tables.json:276` | `"view_definition": "SELECT id FROM lab.sales.orders"` | 测试夹具 JSON |
| 27 | `crates/metric-providers/tests/fixtures/unity-0.8.0-tables.json:282` | `"table_full_name": "lab.sales.orders"` | 测试夹具 JSON |
| 28 | `crates/metric-providers/tests/unity.rs:29` | `"version: 1.1\nsource: lab.sales.orders\nmeasures:..."` | provider 集成测试常量 |
| 29 | `crates/metric-providers/tests/unity.rs:30` | `const SQL: &str = "SELECT id FROM lab.sales.orders";` | provider 集成测试常量 |
| 30 | `crates/metric-providers/tests/unity.rs:98` | `&["lab.sales.orders"]` | provider 集成测试 |
| 31 | `crates/metric-providers/tests/unity.rs:107` | `&["lab.sales.orders"]` | provider 集成测试 |
| 32 | `crates/metric-providers/tests/unity.rs:139` | `&["lab.sales.orders"]` | provider 集成测试 |
| 33 | `crates/metric-providers/tests/unity.rs:762` | `["/tables/lab.sales.orders?include_browse=true"]` | provider 集成测试 HTTP 路径 |
| 34 | `crates/metric-providers/tests/unity.rs:859` | `let detail = format!("{BASE}/tables/lab.sales.orders?include_browse=true");` | provider 集成测试 HTTP 路径 |

（`git grep -c` 报告 7 个文件含命中；上表 34 行是逐行展开，其中 `src/config.rs:572`、
`src/unity/record.rs` 各行位于 `#[cfg(test)]` 模块内。）

补充核实：`crates/` 下 `sales` / `orders` 的其余命中（`git grep -n "sales" origin/main -- crates/`
排除测试路径后）全部是**测试模型名或列名**，不是源表定义，例如
`crates/metric-api/src/lib.rs:37-39`（启动探针 `source: sales`、表 `sales`、度量 `orders`）、
`crates/metric-doris/src/models/*.json`（`sales_metrics` 视图名、`store_sales` / `period_sales` / `order_lines` 等源表名）。

### 1.2 结论：后端仓库内**没有** `sales.orders` 这个源

- 后端仓库内**不存在**任何 `sales.orders` 的建表 DDL、迁移或种子数据。
  全仓 `CREATE TABLE` 命中（`git grep -n "CREATE TABLE" origin/main -- crates/ scripts/ validation/ deploy/`）
  去掉测试后只有两类：
  1. `crates/metric-catalog/*.sql` 的**目录元数据表**（`metric.*`，如 `schema.sql:7` 的 `metric.source_versions`、
     `registry.sql:15` 的 `metric.objects`）——不是业务源表；
  2. 验收/网络自检脚本里的 **Doris 实验表**：`scripts/acceptance/lab.py:221`
     （`CREATE TABLE readonly_lab.{store_sales_detail|period_sales_detail}`）、
     `scripts/check_database_network.py:146`（`CREATE TABLE sales_detail`）。
     两者都在 `readonly_lab` 库下，**都不是 `sales.orders`**。
- 后端源表的物理位置由策略写死为 `internal.readonly_lab.<table>`：
  `crates/metric-doris/src/policy.rs:282`（`format!("internal.readonly_lab.{}", self.table)`）与
  `crates/metric-doris/src/policy.rs:321`（同）。`registered.rs:76-79` 进一步要求登记路径必须是
  `catalog == "internal"` 且 `database == "readonly_lab"`。
- 已发布 revision 存放在运行期 PostgreSQL（`metric.revisions`，`crates/metric-catalog/src/store.rs:188`），
  仓库内**没有**任何 revision 数据。因此「某个已部署实例的目录里是否已登记 `sales.orders`」
  **无法从仓库核实 → 未核实**。

因此第 1 问的答案是：**后端侧今天不存在 `sales.orders` 源；`sales.orders.amount` 在后端既不是 DOUBLE
也不是 Decimal——它根本没有被登记。** 登记时列类型必须由声明方给出，见 1.3。

---

## 1.3 登记源时列类型由谁声明？——**两条路径都存在**

后端把「源表 + 列类型」变成可编译 `catalog.tables` 的入口共三条，其中两条是「声明」，一条是「发现」：

### 路径 A：部署配置声明（调用方/运维声明）

- 配置结构：`crates/metric-catalog/src/lib.rs:99-106`
  ```rust
  struct Source {
      workspace: String,
      id: String,
      version: i64,
      table: Table,          // metric_compiler::contract::Table
  }
  ```
- 装载：`crates/metric-catalog/src/lib.rs:265-276`（`for source in config.sources` 插入
  `sources: BTreeMap<(String, String, i64), Table>`，字段在 `lib.rs:222`）。
- 消费：`crates/metric-catalog/src/snapshot.rs:169-175`
  ```rust
  let key = (principal.workspace.clone(), source.id.clone(), source.version);
  tables.push(self.sources.get(&key).ok_or(Error::Model)?.clone());
  ```
  即：快照的 `catalog.tables` 直接取部署配置里声明的 `Table`（含每列 `type`）。
- 类型来源 = **调用方（部署配置 `catalog.json`）声明**，后端不核对远端。

### 路径 B：远端目录发现（Doris `DESC` → 映射 → 登记）

- 触发：`POST /v1/catalog/tables`（路由 `crates/metric-api/src/catalog.rs:52`，动作名 `register`
  见 `catalog.rs:255`；处理 `catalog.rs:421-423` → `crates/metric-api/src/catalog/managed.rs:185-219`）。
- 请求体只有四项，**不含任何列类型**：`crates/metric-catalog/src/store/registration.rs:8-15`
  ```rust
  pub struct Registration {
      name: [String; 3],
      connection: String,
      path: [String; 3],
      expected_version: i64,
  }
  ```
- 类型由服务端从远端 Doris 读出：`crates/metric-api/src/catalog/managed.rs:209-212`
  （`reader.metadata(&path)`）→ `crates/metric-doris/src/metadata.rs:99-142`
  （`DESC \`internal\`.\`{database}\`.\`{table}\``，见 `metadata.rs:118`）。
- 映射规则：`crates/metric-doris/src/metadata.rs:27-52`（`fn mapping`）
  ```rust
  // metadata.rs:45-51
  let mapped = match native {
      "bigint" => "int64",
      "date" => "date",
      "datetime(6)" => "timestamp",
      _ => "unsupported",
  };
  ```
  decimal 走 `metadata.rs:28-44`：`decimal(p,s)` 且 `1 ≤ p ≤ 38`、`s ≤ p`、
  `format!("decimal({precision},{scale})") == native` 时 `mapped = native`，否则 `"unsupported"`。
- 落库：`crates/metric-catalog/src/store/registration.rs:244-249`
  （`INSERT INTO metric.source_versions(workspace,source_id,version,table_contract)`）。
- 读回成 `Table`：`crates/metric-catalog/src/store/references.rs:42-58`
  ```sql
  'columns',(SELECT jsonb_agg(jsonb_build_object(
       'name',field->'name','type',field->'type','nullable',field->'nullable'
   ) ORDER BY pos) FROM jsonb_array_elements(s.table_contract::jsonb->'columns') ...)
  ```
  即编译用的 `Column.type` = 登记时写下的 `mapped`（可能是 `"unsupported"`）。
- 类型来源 = **从远端目录发现**（Doris `information_schema` / `DESC`），不是调用方声明。

### 路径 C：编译请求内联声明（`/v1/compile`）

- `crates/metric-compiler/src/contract.rs:97-129`：
  ```rust
  /// 物理表元数据文档；生产环境由数据目录或元数据接口提供。
  pub struct Catalog { pub tables: Vec<Table> }
  pub struct Table { pub name: String, pub columns: Vec<Column> }
  pub struct Column { pub name: String, #[serde(rename = "type")] pub data_type: String, pub nullable: bool }
  ```
- 类型来源 = **调用方在请求体里声明**。

### 路径 D（不产生可编译 catalog）：外部目录 provider 同步

- Gravitino / Unity 的同步结果写 `metric.external_observations` / `metric.external_refs`
  （`crates/metric-catalog/external.sql:121-144`、`:149-176`），**不写 `metric.source_versions`**。
- 字段类型按**原生类型原样**记录，不做后端标签映射：
  `crates/metric-catalog/src/provider.rs:526-532`
  ```rust
  json!({"name":field.name,"nullable":field.nullable,
      "position":field.position,"type":field.native_type})
  ```
  `Field` 定义在 `provider.rs:279-285`（`native_type: String`，无 `mapped` 字段）。
- `metric.source_versions` 的全部 INSERT 点只有三处：`crates/metric-catalog/src/store.rs:115`、
  `crates/metric-catalog/src/store/registration.rs:246`、`crates/metric-catalog/src/store/registry.rs:200`。
  外部同步不在其中。
- 结论：外部目录发现的对象**不能**直接作为 metric view 的 `catalog.tables`；
  要变成源必须再走路径 B（`/v1/catalog/tables` 登记）或路径 A（部署配置声明）。
  「外部发现 + 声明类型」两套机制**都存在**，但只有路径 B 是「发现后映射」。

**小结（回答「类型是调用方声明还是从远端目录发现，两者是否都存在」）**：
两者都存在。路径 A/C 是调用方声明，路径 B 是从远端 Doris 目录发现并映射；路径 D 的外部 provider
同步只留原生类型、不进入编译用 catalog。

---

## 1.4 catalog / 编译器接受哪些类型标签（逐行核实）

### 1.4.1 白名单本体

`crates/metric-compiler/src/sql.rs:37-46` 定义枚举：

```rust
/// 请求支持的标量类型标签。
pub(crate) enum ScalarType {
    Utf8,
    Int64,
    Boolean,
    Date,
    Timestamp,
    Decimal(u8, i8),
}
```

`crates/metric-compiler/src/sql.rs:54-70` 是唯一的标签解析入口 `ScalarType::from_tag`：

```rust
54  pub(crate) fn from_tag(tag: &str) -> Option<Self> {
55      match tag {
56          "utf8" => Some(Self::Utf8),
57          "int64" => Some(Self::Int64),
58          "boolean" => Some(Self::Boolean),
59          "date" => Some(Self::Date),
60          "timestamp" => Some(Self::Timestamp),
61          _ => {
62              let (precision, scale) = tag
63                  .strip_prefix("decimal(")?
64                  .strip_suffix(')')?
65                  .split_once(',')?;
66              let decimal = Self::decimal(precision.parse().ok()?, scale.parse().ok()?)?;
67              (decimal.tag() == tag).then_some(decimal)
68          }
69      }
70  }
```

`crates/metric-compiler/src/sql.rs:48-52` 给出 decimal 的取值域：

```rust
49  fn decimal(precision: u8, scale: i8) -> Option<Self> {
50      ((1..=38).contains(&precision) && (0..=precision as i8).contains(&scale))
51          .then_some(Self::Decimal(precision, scale))
52  }
```

`crates/metric-compiler/src/sql.rs:86-95` 的 `tag()` 是规范化回写（第 67 行用它做往返校验）：

```rust
93  Self::Decimal(precision, scale) => format!("decimal({precision},{scale})"),
```

### 1.4.2 完整接受清单与格式要求

**完整接受清单（6 类，无第 7 类）**

| 标签（精确字符串） | 含义 | Arrow 类型（`sql.rs:97-106`） |
|---|---|---|
| `utf8` | 文本 | `DataType::Utf8` |
| `int64` | 64 位整数 | `DataType::Int64` |
| `boolean` | 布尔 | `DataType::Boolean` |
| `date` | 日期 | `DataType::Date32` |
| `timestamp` | 微秒 UTC 时间戳 | `DataType::Timestamp(Microsecond, Some("UTC"))` |
| `decimal(p,s)` | 定点 | `DataType::Decimal128(p, s)` |

**格式要求（逐条，均由 `from_tag` 的 `match` + 往返校验强制）**

1. **大小写敏感、全小写**：`match tag` 是精确字符串比较，`"UTF8"` / `"Int64"` / `"DECIMAL(8,2)"` 全部落到
   `_` 分支后失败。既有测试断言：`crates/metric-compiler/tests/sql_source/decimal_semantics.rs:106`
   把 `"DECIMAL(8,2)"` 列入拒绝清单。
2. **decimal 必须恰好是 `decimal(` + `p` + `,` + `s` + `)`**：`strip_prefix("decimal(")`、
   `strip_suffix(')')`、`split_once(',')` 三步都必须成功。
3. **无空白**：`"decimal(8, 2)"` 会被 `precision.parse()` 失败拒绝（`" 2".parse::<i8>()` 失败）。
   既有断言：`decimal_semantics.rs:101`。
4. **无前导零、无符号**：`"decimal(08,2)"`、`"decimal(8,02)"`、`"decimal(+8,2)"`、`"decimal(8,+2)"`
   都能通过 `parse()`，但第 67 行 `(decimal.tag() == tag)` 失败（规范形式是 `decimal(8,2)`）。
   既有断言：`decimal_semantics.rs:102-105`。
5. **精度与小数位范围**：`1 ≤ p ≤ 38`，`0 ≤ s ≤ p`。既有断言：
   `decimal_semantics.rs:96-100`（`decimal`、`decimal(0,0)`、`decimal(39,0)`、`decimal(8,-1)`、`decimal(2,3)`）。
6. **参数个数必须恰好 2**：`"decimal(8)"`、`"decimal(8,2,0)"` 失败（`split_once(',')` / `strip_suffix` 不匹配）。
   既有断言：`decimal_semantics.rs:107-108`。
7. **不允许尾随内容**：`"decimal(8,2)x"` 失败（`strip_suffix(')')` 不匹配）。既有断言：`decimal_semantics.rs:109`。

**既有拒绝清单（`crates/metric-compiler/tests/sql_source/decimal_semantics.rs:95-117`，逐条断言
`UNSUPPORTED_TYPE` / `catalog` / `/catalog/tables/0/columns/0/type`）**：

```
"decimal", "decimal(0,0)", "decimal(39,0)", "decimal(8,-1)", "decimal(2,3)",
"decimal(8, 2)", "decimal(08,2)", "decimal(8,02)", "decimal(+8,2)", "decimal(8,+2)",
"DECIMAL(8,2)", "decimal(8)", "decimal(8,2,0)", "decimal(8,2)x"
```

同类断言（其它标签）：`crates/metric-compiler/tests/sql_source/temporal_types.rs:60-69`
把 `"datetime"`、`"timestamp(3)"`、`"Date"`、`"timestamptz"` 全部断言为
`UNSUPPORTED_TYPE` / `catalog` / `/catalog/tables/0/columns/1/type`。

### 1.4.3 DOUBLE / FLOAT / REAL / DOUBLE PRECISION 各自落到哪个错误

四者**都不在白名单**，且都不是 `decimal(` 前缀，因此在 `sql.rs:61-68` 的 `_` 分支里
`tag.strip_prefix("decimal(")?` 立即返回 `None`（第 63 行的 `?`）。

调用点 `crates/metric-compiler/src/definition.rs:149-156`：

```rust
149  let data_type = ScalarType::from_tag(&column.data_type).ok_or_else(|| {
150      CompileError::new(
151          ErrorCode::UnsupportedType,
152          Stage::Catalog,
153          format!("{path}/type"),
154          format!("不支持的类型标签{}", column.data_type),
155      )
156  })?;
```

`path` 由 `definition.rs:136` 构造为 `format!("{columns_path}/{position}")`，`columns_path`
由 `definition.rs:121` 构造为 `format!("{table_path}/columns")`，`table_path` 由 `definition.rs:114`
构造为 `format!("/catalog/tables/{index}")`。

**四个标签的错误完全相同（无区分）**：

| 声明的 `type` | 错误码 | 阶段 | path | HTTP（`/v1/compile`） |
|---|---|---|---|---|
| `DOUBLE` | `UNSUPPORTED_TYPE` | `catalog` | `/catalog/tables/{表索引}/columns/{列索引}/type` | 422 |
| `FLOAT` | `UNSUPPORTED_TYPE` | `catalog` | 同上 | 422 |
| `REAL` | `UNSUPPORTED_TYPE` | `catalog` | 同上 | 422 |
| `DOUBLE PRECISION` | `UNSUPPORTED_TYPE` | `catalog` | 同上 | 422 |

HTTP 状态码映射：`crates/metric-api/src/lib.rs:152-159`
（`ErrorCode::InvalidRequest → 400`；`InternalError → 500`；**其余一律 422**）。
错误码文本：`crates/metric-compiler/src/lib.rs:66`（`Self::UnsupportedType => "UNSUPPORTED_TYPE"`）；
阶段文本：`crates/metric-compiler/src/lib.rs:91`（`Self::Catalog => "catalog"`）。

**既有端到端断言（`double`）**：`crates/metric-api/tests/compile.rs:90-97`
```rust
90  let mut input = fixture();
91  input["catalog"]["tables"][0]["columns"][0]["type"] = json!("double");
92  error(
93      &post(&app, input.to_string(), media, 422).await?,
94      "UNSUPPORTED_TYPE",
95      "catalog",
96      "/catalog/tables/0/columns/0/type",
97  );
```
**既有端到端断言（`float8`，interop assess 入口）**：`crates/metric-api/tests/assess.rs:172-180`。

规格同向声明：`specs/001-semantic-compile/spec.md:78`
「每列 type 支持 `utf8`、`int64`、`boolean`、[009 固定精度 decimal(p,s)] 和 [024 date、timestamp 与业务日期转换]。
该表任一列类型不支持即拒绝，**包括浮点和未指定精度的 decimal**。」
`specs/001-semantic-compile/spec.md:124` 错误表：被引用表的类型标签不支持 → 422 / `UNSUPPORTED_TYPE` / `catalog`。

### 1.4.4 附带事实：`from_data_type` 也不接受浮点

`crates/metric-compiler/src/sql.rs:72-84`：从 Arrow `DataType` 反查标签时只接受
`Utf8` / `Int64` / `Boolean` / `Date32` / `Timestamp(Microsecond, Some("UTC"))` / `Decimal128(p,s)`，
其余 `_ => None`。即后端在**两个方向**上都不承认浮点。

### 1.4.5 附带事实：聚合函数对类型的限制

`crates/metric-compiler/src/definition.rs:217-257`（`AggregateSignature::bind`，第 219-249 行是
`match (self, input.data_type)`）：`SUM` / `AVG` / `MIN` / `MAX` 只接受 `ScalarType::Int64` 或
`ScalarType::Decimal(..)`；其它一律 `ErrorCode::TypeError`（`definition.rs:239-249`），
message 形如 `{NAME}只接受int64或Decimal表达式，实际为{tag}`。
`COUNT` / `COUNT(DISTINCT)` 不限类型（`definition.rs:220`、`:299-300`）。
`specs/009-decimal-semantics/spec.md:18` 明确「暂不接受行级 Decimal 算术、浮点、隐式混型、**通用 CAST**
和自由定型的小数字面量」。

---

## 1.5 「声明类型与真实库列类型不符」的校验——**有，但只在执行期**

### 1.5.1 编译期：没有任何远端核对

- 生产编译入口 `crates/metric-compiler/src/lib.rs:289-292`：
  ```rust
  /// 生产编译入口：只规划schema，不扫描数据。
  pub fn compile(request: &CompileRequest) -> Result<CompiledQuery, CompileError> {
      validate_model(request.into())?.compile(&request.query)
  }
  ```
  `ValidatedModel::compile`（`lib.rs:282-286`）注入的是 `SchemaOnlySource`
  （`crates/metric-compiler/src/source.rs:15-31`），其 `scan` 直接报错（`source.rs:43-54`），
  证明编译路径不接触任何数据库。
- 唯一「声明 vs 实际 schema」的编译期比较在 `crates/metric-compiler/src/planner.rs:118-125`：
  ```rust
  118  if source.schema() != *schema {
  119      return Err(CompileError::new(
  120          ErrorCode::InvalidRequest,
  121          Stage::Request,
  122          format!("/catalog/tables/{index}/columns"),
  123          "源表提供器的schema与catalog声明不一致",
  124      ));
  125  }
  ```
  但生产 `compile()` 传入的 provider 就是用 catalog 自己构造的 `SchemaOnlySource`
  （`lib.rs:283-285`），因此该比较在生产路径上恒真；只有 `compile_with_source` /
  `compile_with_sources`（`lib.rs:297-318`，测试/oracle 用）才会触发。
  既有断言：`crates/metric-compiler/tests/sql_source/decimal_semantics.rs:88-94`
  （provider 声明 `decimal(38,8)` 而 catalog 声明 `decimal(38,9)` → `INVALID_REQUEST` / `request` /
  `/catalog/tables/0/columns`）。
- `metric-doris` 侧调用的是 `compile(request)`（`crates/metric-doris/src/policy.rs:271`、`:313`），
  不注入真实 provider。

### 1.5.2 执行期：Doris 侧有三重核对

**(1) 请求 catalog vs 绑定列（每次执行）**

- 独立/内置模型路径：`crates/metric-doris/src/policy.rs:304-312`
  ```rust
  304  let [table] = request.catalog.tables.as_slice() else {
  305      return Err(DENIED);
  306  };
  307  if table.name != self.logical {
  308      return Err(DENIED);
  309  }
  310  if table.columns != self.columns {
  311      return Err(Error::Schema);
  312  }
  ```
- 登记来源路径：`crates/metric-doris/src/policy.rs:265-270`
  ```rust
  265  let [table] = request.catalog.tables.as_slice() else {
  266      return Err(DENIED);
  267  };
  268  if table.columns != self.columns {
  269      return Err(Error::Schema);
  270  }
  ```
- `self.columns` 的来源：内置模型 = `Model::approved()` 的逻辑列
  （`policy.rs:92`、`:114`）；登记来源 = 部署配置里的 `RegisteredBinding.contract.columns`
  经 `crates/metric-doris/src/registered.rs:100-104` 转成 `Column`。
- `DENIED` 常量：`policy.rs:15` = `Error::Rejected(Reason::ReadBlocked)`。
- 触发时机：`prepare` / `prepare_dynamic` / `prepare_registered`（`policy.rs:236-297`），
  由 `execute*` 每次调用（`policy.rs:173-224`），以及 `preflight*`（`policy.rs:156-167`、`:203-214`）。

**(2) 物理表 `DESC` vs 绑定列（每次执行 + 发布预检）**

`crates/metric-doris/src/policy.rs:338-383`（`fn verify`），在 `run` 中被调用
（`policy.rs:226-234`：`self.reader.run(&plan, candidate, control, |connection| self.verify(connection))`）：

```rust
376  let columns = connection
377      .query::<Row, _>(format!("DESC `internal`.`readonly_lab`.`{}`", self.table))
378      .map_err(|_| DENIED)?
379      .iter()
380      .map(describe)
381      .collect::<Result<Vec<_>, _>>()?;
382  check_table(model, &columns, &self.columns)
```

`describe`（`policy.rs:390-407`）把 Doris 原生类型映射成标签，**只认四种**：

```rust
394  data_type: match kind.as_str() {
395      "bigint" => "int64".into(),
396      "datetime(6)" => "timestamp".into(),
397      "date" => kind,
398      decimal if decimal.starts_with("decimal(") => kind,
399      _ => return Err(Error::Schema),
400  },
```

→ **物理列是 `double` / `float` / `real` / `double precision` 时，`describe` 直接 `Error::Schema`
（`policy.rs:399`）**，根本走不到比较。

`check_table`（`policy.rs:432-443`）：

```rust
432  pub(super) fn check_table(
433      model: &str,
434      actual: &[Column],
435      expected: &[Column],
436  ) -> Result<(), Error> {
437      match model {
438          "DUP" if actual == expected => Ok(()),
439          "DUP" => Err(Error::Schema),
440          "UNI" | "AGG" => Err(Error::Rejected(Reason::DataLoss)),
441          _ => Err(Error::Rejected(Reason::MissingSourceFact)),
442      }
443  }
```

**(3) 物理表身份（登记来源）**

`crates/metric-doris/src/policy.rs:352-365` 查 `information_schema.metadata_name_ids`，
再 `state.check_identity(*database_id, *table_id)`（`policy.rs:364`）→
`crates/metric-doris/src/registered.rs:133-139`：ID 不一致 → `Error::Schema`
（注释：「物理身份漂移：同名重建或换表后旧绑定不再适用」）。

**(4) 部署配置 vs 目录库存（启动期）**

`crates/metric-catalog/src/store/registration.rs:42-85`（`Directory::check_registered`）：
`stored != entry.contract` → `Error::Binding`（`registration.rs:79-81`）；
摘要不符 → `Error::Unavailable`（`registration.rs:75-77`）。
调用点：`crates/metric-server/src/binding.rs:188-191`，失败被折叠为 `Error::Configuration`。

**(5) 登记刷新时的身份/版本冲突**

`crates/metric-catalog/src/store/registration.rs:202-243`：
`connection` / `path` / `database_id` / `table_id` 任一变化 → `Error::Conflict`（`:217-222`）；
`expected_version` 不匹配 → `Error::Conflict`（`:205-207`）；
合同文本变化 → `changed = true` → **追加新版本** `version + 1`（`:223-230`），旧版本行保留。

### 1.5.3 失配时的错误码与状态码（完整映射）

Doris 错误 → 目录错误：`crates/metric-api/src/catalog/managed.rs:152-159`
```rust
152  fn classify(error: DorisError) -> Error {
153      match error {
154          DorisError::InvalidRequest | DorisError::Rejected(_) | DorisError::Schema => Error::Policy,
155          DorisError::Timeout => Error::Timeout,
156          DorisError::Cancelled => Error::Cancelled,
157          DorisError::RowLimit | DorisError::ByteLimit => Error::TooLarge,
158          _ => Error::Backend,
159      }
160  }
```

目录错误 → HTTP：`crates/metric-api/src/catalog.rs:98-120`
```rust
100  Error::Invalid => (StatusCode::BAD_REQUEST, "INVALID_REQUEST"),
101  Error::InvalidSql => (StatusCode::BAD_REQUEST, "INVALID_SQL"),
102  Error::InvalidQuery => (StatusCode::UNPROCESSABLE_ENTITY, "INVALID_QUERY"),
103  Error::DdlSyntax(_) => (StatusCode::BAD_REQUEST, "INVALID_DDL"),
104  Error::RetirementBlocked { .. } => (StatusCode::CONFLICT, "RETIREMENT_BLOCKED"),
105  Error::Unauthorized => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
106  Error::Forbidden => (StatusCode::FORBIDDEN, "FORBIDDEN"),
107  Error::NotFound => (StatusCode::NOT_FOUND, "NOT_FOUND"),
108  Error::Conflict => (StatusCode::CONFLICT, "CONFLICT"),
109  Error::Cancelled => (StatusCode::CONFLICT, "CANCELLED"),
110  Error::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "RESOURCE_LIMIT"),
111  Error::Model => (StatusCode::UNPROCESSABLE_ENTITY, "INVALID_MODEL"),
112  Error::Policy => (StatusCode::UNPROCESSABLE_ENTITY, "POLICY_BLOCKED"),
113  Error::Binding => (StatusCode::UNPROCESSABLE_ENTITY, "BINDING_MISMATCH"),
114  Error::Breaking => (StatusCode::UNPROCESSABLE_ENTITY, "BREAKING_CHANGE"),
115  Error::Review => (StatusCode::UNPROCESSABLE_ENTITY, "REVIEW_REQUIRED"),
116  Error::Backend => (StatusCode::BAD_GATEWAY, "BACKEND_FAILED"),
117  Error::Timeout => (StatusCode::GATEWAY_TIMEOUT, "TIMEOUT"),
118  Error::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "CATALOG_UNAVAILABLE"),
```

**汇总表（声明类型与真实库列类型不符）**

| 失配点 | 内部错误 | 目录错误 | HTTP | 机器码 | 触发时机 |
|---|---|---|---|---|---|
| 物理列是 `double`/`float`/`real`（`policy.rs:399`） | `DorisError::Schema` | `Error::Policy` | 422 | `POLICY_BLOCKED` | 每次执行 + 发布预检 |
| 物理列与绑定列不同（`policy.rs:439`） | `DorisError::Schema` | `Error::Policy` | 422 | `POLICY_BLOCKED` | 同上 |
| 表模型是 `UNI`/`AGG`（`policy.rs:440`） | `Rejected(DataLoss)` | `Error::Policy` | 422 | `POLICY_BLOCKED` | 同上 |
| 表模型未知（`policy.rs:441`） | `Rejected(MissingSourceFact)` | `Error::Policy` | 422 | `POLICY_BLOCKED` | 同上 |
| 请求 catalog 列 ≠ 绑定列（`policy.rs:269`/`:310`） | `DorisError::Schema` | `Error::Policy` | 422 | `POLICY_BLOCKED` | 每次执行 |
| 物理表 ID 漂移（`registered.rs:137`） | `DorisError::Schema` | `Error::Policy` | 422 | `POLICY_BLOCKED` | 每次执行 |
| catalog 表数 ≠ 1（`policy.rs:265`/`:304`） | `Rejected(ReadBlocked)` | `Error::Policy` | 422 | `POLICY_BLOCKED` | 每次执行 |
| 部署配置合同 ≠ 目录库存（`registration.rs:80`） | — | `Error::Binding` | 422 | `BINDING_MISMATCH` | 启动期（被折叠为 `Configuration`） |
| 登记刷新身份/版本冲突（`registration.rs:206`/`:221`） | — | `Error::Conflict` | 409 | `CONFLICT` | `POST /v1/catalog/tables` |
| 快照校验失败（`store.rs:217`） | — | `Error::Unavailable` | **503** | `CATALOG_UNAVAILABLE` | 读 revision |

**关键结论**：**「声明类型与真实库列类型不符」在编译期不校验，只在执行期校验；失配一律 422
`POLICY_BLOCKED`（不是 503）。503 `CATALOG_UNAVAILABLE` 只来自目录层不可用/快照校验失败
（`store.rs:201`、`:203`、`:208`、`:217`、`:220`；`snapshot.rs:230`）。**

### 1.5.4 附带事实：登记来源的 `bigint_v1` 许可**只接受 bigint 列**

`crates/metric-doris/src/registered.rs:71-120`（`RegisteredBinding::validate`）：

```rust
90   for column in &self.contract.columns {
91       if column.native_type != "bigint"
92           || column.mapped != "int64"
93           || column.precision.is_some()
94           || column.scale.is_some()
95           || !valid_identifier(&column.name)
96           || !names.insert(column.name.as_str())
97       {
98           return Err(Error::Configuration);
99       }
```

`crates/metric-doris/src/registered.rs:11`：`pub const POLICY: &str = "bigint_v1";`，
第 73 行还要求 `self.policy == POLICY`。

生产装配点：`crates/metric-server/src/binding.rs:208-215`（`bind_registered(RegisteredBinding {...})`），
`Error::Configuration` 会让受管服务启动失败（`binding.rs:226-239` 把 `managed_with_discovery`
的失败统一折叠为 `Error::Configuration`）。

**推论**：即使源表 DDL 改成 `decimal(18,2)`，当前 `bigint_v1` 登记来源绑定**仍会在启动期被拒**，
需要新的登记许可策略。这是路径 (a) 的一项额外硬成本。

### 1.5.5 附带事实：登记**不拒绝** `unsupported` 类型

`crates/metric-cli/tests/catalog/governance/registration.rs:317-341`（`#[ignore]` 集成测试，
需要临时 PostgreSQL + Doris 4.1.3）：

```rust
317  let create = "CREATE TABLE sale_detail (id bigint NOT NULL, Cost decimal(10,2), score float)
...
340  assert_eq!(columns[2]["native_type"], "float");
341  assert_eq!(columns[2]["type"], "unsupported");
```

即：含 `float` 列的 Doris 表**可以成功登记**（返回 200、`status: "unbound"`），
`type` 被写成 `"unsupported"`；拒绝发生在后续建模编译（`from_tag("unsupported")` → `None`
→ `UNSUPPORTED_TYPE`）。
规格同向：`specs/054-doris-metadata-discovery/spec.md:11`
「无法映射的类型标为 `unsupported`」、`:14`「H5402 保守映射 Doris 类型，保留未知类型」。
单测：`crates/metric-doris/src/metadata.rs:145-156`（`mapping("float") == ("unsupported", None, None)`、
`mapping("decimal(50,1)") == ("unsupported", Some(50), Some(1))`）。

---

## 2. 后端侧取得 decimal 的三条路径与代价

前置事实（适用于三条路径）：**后端今天没有 `sales.orders` 源**（§1.2），所以「后端源列是 DOUBLE」
这一前提不成立；无论走哪条路径，源列类型都必须先被**声明**（§1.3 路径 A/C）或**发现后映射**
（§1.3 路径 B）成后端标签，而 DOUBLE / FLOAT / REAL / DOUBLE PRECISION 一律被
`ScalarType::from_tag` 拒（§1.4.3）。因此「后端侧取得 decimal」= 让 `catalog.tables[].columns[].type`
成为 `decimal(p,s)`，且物理列与之相符（§1.5.2）。

### 路径 (a)：改源 DDL 列类型

**A-1 源表由谁建**

- 后端仓库内**没有** `sales.orders` 的建表或迁移（§1.2）。
- 后端源表的物理位置固定为 `internal.readonly_lab.<table>`
  （`crates/metric-doris/src/policy.rs:282`、`:321`；`crates/metric-doris/src/registered.rs:76-79`
  强制 `catalog == "internal"`、`database == "readonly_lab"`）。
- 仓库内唯一「建 Doris 源表」的地方是**验收/自检脚本**，不是生产迁移：
  - `scripts/acceptance/lab.py:218-239`（`table_ddl` / `init_doris`；列定义在 `lab.py:31-34`，
    已用 `amount DECIMAL(12,2) NULL`）；
  - `scripts/check_database_network.py:143-155`（`CREATE TABLE sales_detail (... amount DECIMAL(12,3) NULL ...)`）。
- 平台侧的 `sales.orders` 是**另一个库**：DuckDB，见 `src/genie/backends/seed.py:66-79`
  （`CREATE SCHEMA sales` / `CREATE TABLE sales.orders (...)`，`:76-79`），
  与后端的 `internal.readonly_lab` 无关。
- **谁负责执行 DDL：仓库内无迁移脚本、无 owner 声明 → 未核实**（属 Doris 库所有者 / 数据平台职责范围，
  仓库内无证据）。

**A-2 改列类型对既有 revision / 快照的影响**

| 机制 | file:line | 结论 |
|---|---|---|
| 快照冻结 catalog | `crates/metric-catalog/src/snapshot.rs:70-83`（`Snapshot { ..., pub catalog: Catalog, ... }`）；`:176-198`（`prepare_with` 构造） | 快照把 `catalog.tables`（含每列 `type`）**内联冻结** |
| 读回不重查目录 | `crates/metric-catalog/src/store.rs:203`（`serde_json::from_str::<Snapshot>(text)`）、`:217`（`snapshot.validate()`） | `restore` 只用**冻结的** catalog 重编译，**不重新解析源表** |
| 上游链接校验 | `crates/metric-catalog/src/store/graph.rs:80-124`（`verify_links`） | 只校验上游**模型** revision 的查询 schema，不校验源表 |
| 冻结校验失败 | `crates/metric-catalog/src/store.rs:200-201`（checksum）、`:208`、`:217`、`:220`；`snapshot.rs:226-231`（`format`/`compiler` 不符） | 才会 503 `CATALOG_UNAVAILABLE` |
| 快照 `COMPILER` 常量 | `crates/metric-catalog/src/snapshot.rs:11-12`（`const COMPILER: &str = concat!("metric-compiler/", env!("CARGO_PKG_VERSION"), "/038")`） | 改源类型**不需要** bump 它；bump 才会让全部既有快照 503（`docs/agent/specs/2026-12-26-cross-layer-http-contract-draft.md:50` 已记录该因果） |

→ **既有 revision 的 restore / validate 不会因改源 DDL 而失配，也不会因此触发 503。**

**A-3 但会失配的地方（真实代价）**

1. **同一 source `version` 换类型 → 写新 revision 直接 409。**
   `crates/metric-catalog/src/store.rs:106-132`（`pin_sources`）：
   ```rust
   113  "INSERT INTO metric.source_versions (workspace,source_id,version,table_contract)
   114   VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
   ...
   128  if stored.try_get::<_, &str>(0)? != contract {
   129      return Err(Error::Conflict);
   130  }
   ```
   即 `(workspace, source_id, version)` 已有行且合同不同 → `Error::Conflict` → **409 `CONFLICT`**
   （`crates/metric-api/src/catalog.rs:108`）。`check` 路径同样检查：
   `crates/metric-catalog/src/store/graph.rs:191-201`。
   → 改类型**必须同时把 source `version` 加一**（部署配置路径 A）或走登记刷新（路径 B）。
2. **登记刷新会自动加版本**（不需要手工加）：
   `crates/metric-catalog/src/store/registration.rs:223-230`
   （`let changed = previous != raw; (source, version + changed, changed)`），旧版本行保留。
   但 `connection` / `path` / `database_id` / `table_id` 任一变化（如同名重建）→ 409（`:217-222`）。
3. **已发布 revision 的执行会在运行期失配 → 422 `POLICY_BLOCKED`。**
   `crates/metric-doris/src/policy.rs:376-382` 每次执行都 `DESC` 物理表并与绑定的 `self.columns` 比较；
   物理列类型变了 → `check_table` `Error::Schema`（`policy.rs:439`）或 `describe` `Error::Schema`
   （`policy.rs:399`）→ `Error::Policy` → **422 `POLICY_BLOCKED`**
   （`crates/metric-api/src/catalog/managed.rs:154` + `crates/metric-api/src/catalog.rs:112`）。
   同名重建还会触发 `registered.rs:133-139` 的身份漂移 `Error::Schema`。
   → **改源 DDL 会让已发布 revision 的查询在重绑/重发布之前持续 422。**
4. **`bigint_v1` 登记许可拒绝 decimal 列**（§1.5.4）：
   `crates/metric-doris/src/registered.rs:91-98` 要求每列 `native_type == "bigint"` 且
   `mapped == "int64"` 且 `precision`/`scale` 均为 `None`，否则 `Error::Configuration`
   → 受管服务启动失败（`crates/metric-server/src/binding.rs:208-215`、`:226-239`）。
   → **路径 (a) 之外还必须新增一个接受 decimal 的登记许可策略**，否则服务起不来。
5. **发布会被判 Breaking（不可豁免）。**
   `crates/metric-catalog/src/change.rs:125-136`：
   ```rust
   125  for (key, column) in &before.fields {
   126      match after.fields.get(key) {
   127          None => report.record(key, Verdict::Breaking, "removed"),
   128          Some(next) if column != next => {
   129              report.record(key, Verdict::Breaking, "contract_changed")
   130          }
   ```
   `Column` 含 `data_type`（`crates/metric-compiler/src/contract.rs:122-129`），所以源列类型变化导致
   度量输出标签变化（例如 `SUM` 从 `int64` 变 `decimal(28,2)`）→ `contract_changed` → `Breaking`。
   `crates/metric-catalog/src/change.rs:50-56`：
   ```rust
   51  match self.verdict {
   52      Verdict::Breaking => Err(Error::Breaking),
   53      Verdict::Review if !reviewed => Err(Error::Review),
   54      _ => Ok(()),
   55  }
   ```
   **Breaking 无法用 `reviewed` 豁免** → 发布返回 422 `BREAKING_CHANGE`
   （`crates/metric-api/src/catalog.rs:114`；调用点 `crates/metric-catalog/src/store/managed/publish.rs:174-176`）。
   另外 `change.rs:117-121`（`source_changed` → `Review`）与 `:158-160`、`:174-180`
   （查询 schema 变化 → `Breaking`）。
   → **同一个模型名下无法发布「金额列从 int64 变 decimal」的新 revision**（revision 可以写入，
   `session.write` 不调 `compare`；但 `publish` 会被 422 `BREAKING_CHANGE` 挡住）。
   需要新模型名，或接受既有 revision 停在旧类型。

**A-4 路径 (a) 代价汇总**：源 DDL 变更（责任人未核实）+ source `version` 加一 + 新登记许可策略
（`bigint_v1` 不接受 decimal）+ 已发布 revision 在重绑前持续 422 + 同名模型发布被 422 `BREAKING_CHANGE`
硬挡。既有 revision 的 restore 不受影响、不触发 503。

### 路径 (b)：在 source SQL 侧 CAST

**B-1 source 是表名还是 SQL？——两者都支持**

`crates/metric-compiler/src/sql.rs:206-257`（`parse_source`）：

```rust
206  pub(crate) enum Source {
207      Table(Vec<String>),
208      Query(Box<Query>),
209  }
...
225      if let Ok(name) = parser.parse_object_name(false)
226          && parser.peek_token_ref().token == Token::EOF
227          && let Some(parts) = table_parts(&name)
228      {
229          return Ok(Source::Table(parts));
230      }
...
245      if statements.len() == 1
246          && let Some(Statement::Query(query)) = statements.pop()
247      {
248          check_source_tokens(parser, path)?;
249          return Ok(Source::Query(query));
250      }
251      Err(CompileError::new(
252          ErrorCode::UnsupportedSyntax,
253          Stage::Definition,
254          path,
255          "SQL来源只接受一条SELECT语句",
256      ))
```

分派点：`crates/metric-compiler/src/definition.rs:343-346`
```rust
343  let input = match sql::parse_source(&view.source, SOURCE_PATH)? {
344      sql::Source::Table(parts) => bind_table(&parts, request.catalog)?,
345      sql::Source::Query(mut query) => sql_source::bind(&mut query, request.catalog)?,
346  };
```
`source` 在定义体里是**一个 YAML 标量文本**：`crates/metric-compiler/src/metric_view.rs:29-34`
（`MetricView { source: String, filter, dimensions, measures }`）、`:220`
（`"source" => source = Some(required_text(self.next()?, &path)?)`）。
允许的顶层键只有五个：`metric_view.rs:209`（`["version","source","filter","dimensions","measures"]`），
`version` 只接受 `"0.1"`（`metric_view.rs:20`、`:216-218`）。

**B-2 快照里 `sources[].sql` / `queries[].sql` 的角色**

- 快照的 `sources[]` **没有 `sql` 字段**：`crates/metric-catalog/src/snapshot.rs:26-39`
  ```rust
  pub(super) struct Reference {
      pub id: String,
      pub version: i64,
      pub relation: Option<String>,
      pub upstream: Option<Upstream>,
  }
  ```
  它是「源对象引用」（id + version + 可选三段 relation + 可选上游模型），**不是 source SQL**。
- `queries[].sql` 是**消费查询**（针对 metric view 的 SELECT），不是 source SQL：
  `crates/metric-catalog/src/snapshot.rs:55-60`（`Query { name, sql }`）、
  `:62-68`（`Registered { name, sql, schema }`）、`:189-197`（`prepare_with` 填入）、
  `:263-280`（`validate` 用 `model.compile(&query.sql)` 编译并回填 `schema`）。
- **source SQL 本身只存在于定义体文本里**：`snapshot.metric_view.definition`
  （`snapshot.rs:79`，类型 `MetricViewInput` = `{name, definition}`，
  `crates/metric-compiler/src/contract.rs:90-95`），后端把它当**不透明文本**保存
  （`docs/agent/specs/2026-12-26-cross-layer-http-contract-draft.md:50` 已记录该事实）。

**B-3 CAST 是否被允许？——不允许（投影与 WHERE 两侧都被拒）**

投影侧，`crates/metric-compiler/src/sql_source.rs:443-456`：

```rust
443  fn projection(item: &SelectItem) -> Result<Projection<'_>, CompileError> {
444      let (expr, alias) = match item {
445          SelectItem::UnnamedExpr(expr) => (expr, None),
446          SelectItem::ExprWithAlias { expr, alias } => (expr, Some(alias)),
447          _ => return Err(unsupported("SQL来源只支持显式列投影")),
448      };
449      let (_, column) =
450          sql::source_reference(expr).ok_or_else(|| unsupported("SQL来源只能投影输入列"))?;
```

`sql::source_reference`（`crates/metric-compiler/src/sql.rs:697-709`）只认
`AstExpr::Identifier` 与两段 `AstExpr::CompoundIdentifier`，**`AstExpr::Cast` 落到 `_ => None`**：

```rust
697  pub(crate) fn source_reference(expr: &AstExpr) -> Option<(Option<&Ident>, &Ident)> {
698      let valid = |ident: &Ident| matches!(ident.quote_style, None | Some('"'));
699      match expr {
700          AstExpr::Identifier(column) if valid(column) => Some((None, column)),
701          AstExpr::CompoundIdentifier(parts) => match parts.as_slice() {
702              [qualifier, column] if valid(qualifier) && valid(column) => {
703                  Some((Some(qualifier), column))
704              }
705              _ => None,
706          },
707          _ => None,
708      }
709  }
```

→ `SELECT CAST(amount AS DECIMAL(18,2)) AS amount FROM ...` 在 `sql_source.rs:450` 被拒：
`UNSUPPORTED_SYNTAX` / `definition` / `/metric_view/definition/source`
（`unsupported` 定义在 `sql_source.rs:217-224`）。

WHERE 侧，`crates/metric-compiler/src/sql_source.rs:575-581` 用
`sql::supported_source_predicate`（`crates/metric-compiler/src/sql.rs:730-749`）白名单：
只允许 `AND`/`OR`/`NOT`、列与字面量比较、`IS [NOT] NULL`，`_ => false`。
`CAST(...)` 表达式 → `false` → `unsupported("SQL来源的WHERE谓词超出支持范围")`。

`ON` 侧，`crates/metric-compiler/src/sql_source.rs:327-332`（`join_key`）同样要求
`sql::source_reference` 成功。

规格同向：`specs/002-sql-source/spec.md:50`「`SELECT` 仅投影列，可取别名」；
`:53`「其余语法均拒绝，包括外层括号包裹的查询、星号、**计算列**、聚合、MEASURE、SELECT DISTINCT……」。

**B-4 与「不做来源侧 CAST」裁决的关系**

「不做来源侧 CAST」出自 ADR-010 决策 5，**只在分支
`origin/jimmylu/docs-adr-010-duckdb-semantic-rules`（`d681c30`）的
`docs/decisions/010-duckdb-semantic-rules.md:58`**，`origin/main` 上无此决策（§0.2）。
当前后端实现**在语法层面就已经禁止**来源侧 CAST（`sql_source.rs:450`、`sql.rs:730-749`），
所以走路径 (b) 需要：
1. **显式豁免 ADR-010 决策 5 第 58 行的「不做来源侧 CAST」**；
2. **修改后端白名单**，精确落点为：
   - `crates/metric-compiler/src/sql_source.rs:443-456`（`projection`：放开计算列投影）；
   - `crates/metric-compiler/src/sql.rs:697-709`（`source_reference`：目前是投影/ON/谓词共用的
     「纯列引用」判定，放开会影响 `sql_source.rs:449`、`sql_source.rs:328`、
     `sql.rs:743-746` 三处语义，需拆分成「投影允许表达式」与「ON/谓词仍只允许列引用」）；
   - `crates/metric-compiler/src/sql_source.rs:626-657`（`SelectSpec::bind`：`let column = scope.column(item.expr)?`
     目前要求投影表达式解析成已有列；放开后必须新增表达式类型推导，输出
     `Field`/`BoundColumn` 的 `data_type` 与 `nullable`）；
   - `crates/metric-compiler/src/sql_source.rs:173-175`（`frame` 的一致性断言
     `frame.schema().fields() != self.schema.fields()` → `CompileError::internal`）。
3. 规格与测试同步：`specs/002-sql-source/spec.md:50`、`:53`、`:57-71` 错误表，
   `crates/metric-compiler/tests/sql_source/*.rs`。

**B-5 路径 (b) 的副作用（逐条核实）**

| 副作用 | file:line | 说明 |
|---|---|---|
| 口径表达式与类型耦合 | `crates/metric-compiler/src/lineage.rs:52`（`graph.expressions.insert("source".into(), view.source)`） | source SQL 全文进血缘表达式；CAST 里的 `DECIMAL(18,2)` 会成为**口径文本的一部分**，与「精度交给源列类型而不是运行时转换」（决策 5 原文）直接冲突 |
| 血缘列级边会变 | `crates/metric-compiler/src/sql_source/lineage.rs:56-80`（`for (target, expr) in projections.chain(...)` → `expr.column_refs()`） | 目前投影是纯列引用，`column_refs()` 直接给出源列；引入 CAST 后仍能取到 `column_refs()`，但 `sql_source.rs:630` 的 `scope.column(item.expr)` 与 `lineage.rs:65` 的 `expr.column_refs()` 需保持一致 |
| 快照 | `crates/metric-catalog/src/snapshot.rs:79`、`:183-186` | `definition` 是不透明文本，source SQL 变化即产生新 revision；**不触发 503**（`COMPILER` 不变） |
| 发布范围比较 | `crates/metric-catalog/src/change.rs:117-121` | `self.sources != candidate.sources \|\| before.expressions["source"] != after.expressions["source"]` → `source/rows` = `Review`（`source_changed`）→ 未 `reviewed` 时 422 `REVIEW_REQUIRED`（`change.rs:53`） |
| 输出类型标签变化 | `crates/metric-catalog/src/change.rs:125-136` | 若 CAST 改变了度量输出标签 → `Breaking` → 422 `BREAKING_CHANGE`（不可豁免） |
| 审计可见性 | `crates/metric-catalog/src/store/managed/publish.rs:174-176` | 发布前的 `compare` 报告会把 `source_changed` 记进 `changes`，**审计可见**；但精度语义藏在 SQL 文本里，没有独立字段位（`docs/decisions/010-duckdb-semantic-rules.md:61` 分支版：格式字段位「不含精度与舍入」） |
| 执行面仍被单表策略挡 | `crates/metric-doris/src/policy.rs:304-306` | source SQL 侧 JOIN 需要 catalog 两张表 → Doris 执行直接 `DENIED`（见 §4.1）；本路径若只需单表则不受此限 |
| 编译期不核对物理列 | §1.5.1 | CAST 后声明类型与物理 DOUBLE 的差异**在编译期不可见**，只会在执行期由 `policy.rs:376-382` 的 `DESC` 比较暴露（且 `describe` 对 `double` 直接 `Error::Schema`，`policy.rs:399`）——即**物理列必须同时改成 decimal**，CAST 不能替代 DDL 变更 |

**B-6 路径 (b) 结论**：**当前不可行**（语法层被拒），且即便放开也**不能替代源 DDL 变更**
（执行期 `DESC` 仍会因物理 `double` 列报 `Error::Schema`）。它把精度语义写进口径文本，
与决策 5 的理由正面冲突，且发布范围比较会把它判为 `Review`/`Breaking`。

### 路径 (c)：在度量表达式内 CAST

**C-1 度量 expr 的语法与校验边界**

- 定义体里度量是 `name` + `expr` 的 YAML 标量对：`crates/metric-compiler/src/metric_view.rs:22-26`
  （`NamedExpr { name, expr }`）、`:158-197`（`items`）、`:184-195`。
- 解析：`crates/metric-compiler/src/definition.rs:312-334`（`parse_field`），
  第 328 行 `let expr = sql::parse_field(&field.expr, &path)?;`
  → `crates/metric-compiler/src/sql/row.rs:69-71`
  ```rust
  69  pub(crate) fn parse_field(sql: &str, path: &str) -> Result<AstExpr, CompileError> {
  70      super::parse_expression_with_dialect(sql, Stage::Definition, path, &RowExpressionDialect)
  71  }
  ```
  **解析阶段是「任意 SQL 表达式文本」**（PG 方言 + 深度/尺寸预算：
  `crates/metric-compiler/src/sql.rs:31-35`，`MAX_SQL_BYTES = 16 KiB`、`MAX_AST_DEPTH = 64`）。
- **绑定阶段是受限语法**（这是真正的边界）：
  - 维度 / 行级表达式：`crates/metric-compiler/src/sql/row.rs:346-375`（`bind_row`）
    ```rust
    354      let (expr, data_type) = match expr {
    355          AstExpr::Nested(inner) => return bind_row(inner, scope, schema),
    356          AstExpr::BinaryOp { .. } | AstExpr::UnaryOp { .. } if numeric_literal(expr).is_none() => {
    357              bind_arithmetic(expr, scope)?
    358          }
    359          AstExpr::Function(_) => bind_function(expr, scope)?,
    360          AstExpr::Cast { .. } => bind_date(expr, scope)?,
    361          AstExpr::Case { operand: None, conditions, else_result, .. } => bind_case(...)?,
    367          _ => return Err(scope.unsupported(expr)),
    368      };
    ```
  - `bind_date`（`crates/metric-compiler/src/sql/row.rs:79-117`）**只接受 CAST 到 DATE**：
    ```rust
    80      let AstExpr::Cast {
    81          kind: CastKind::Cast,
    82          expr: input,
    83          data_type: AstType::Date,
    84          array: false,
    85          format: None,
    86      } = expr
    87      else {
    88          return Err(scope.unsupported(expr));
    89      };
    ```
  - `bind_result`（`row.rs:315-344`）第 329 行同样 `AstExpr::Cast { .. } => bind_date(expr, scope)?`。
  - 度量表达式：`crates/metric-compiler/src/definition/derived.rs:161`
    → `crates/metric-compiler/src/definition/scalar.rs:19-39`（`bind_measure`）、
    `:54-155`（`Measure::value`）。`Measure::value` 的 `match` 只处理
    `BinaryOp` / `Function` / `Case`，第 **147 行**：
    ```rust
    147              _ => return Err(invalid()),
    ```
    `invalid` 即 `unsupported(self.scope.path, expr)`（`scalar.rs:65`）→
    `crates/metric-compiler/src/definition.rs:54-60`
    ```rust
    54  fn unsupported(path: &str, expr: &AstExpr) -> CompileError {
    55      error(
    56          ErrorCode::UnsupportedSyntax,
    57          path,
    58          format!("不支持的语法: {expr}"),
    59      )
    60  }
    ```
  - 聚合参数走 `bind_aggregate`（`definition.rs:259-304`）→ `sql::bind_row(value, scope, schema)`
    （`definition.rs:303`）→ 同样只有 `bind_date`。
  - 度量必须含聚合：`scalar.rs:31-37`
    ```rust
    31      if !result
    32          .expr
    33          .exists(|node| Ok(matches!(node, Expr::AggregateFunction(_))))
    ...
    36          return Err(unsupported(scope.path, expr));
    ```

**C-2 `definition.rs:219-249` 附近的 int64/Decimal 限制到底是什么**

`crates/metric-compiler/src/definition.rs:217-257`（`impl AggregateSignature { fn bind }`），
第 219-249 行是「聚合签名 × 输入类型」的完整矩阵：

```rust
219          let (expr, data_type, nullable) = match (self, input.data_type) {
220              (Self::Count(build), _) => (build(input.expr), ScalarType::Int64, false),
221              (Self::Average, ScalarType::Int64) => average(input.expr, 19, 0),
222              (Self::Average, ScalarType::Decimal(precision, scale)) => {
223                  average(input.expr, precision, scale)
224              }
225              (Self::Sum, ScalarType::Int64) => {
226                  (checked_int64_sum(input.expr), ScalarType::Int64, true)
227              }
228              (Self::Sum, ScalarType::Decimal(precision, scale)) => {
229                  let result = ScalarType::Decimal((precision + 10).min(38), scale);
230                  (
231                      checked_sum(input.expr, scale, result.data_type()),
232                      result,
233                      true,
234                  )
235              }
236              (Self::Extremum(build), ScalarType::Int64 | ScalarType::Decimal(..)) => {
237                  (build(input.expr), input.data_type, true)
238              }
239              _ => {
240                  return Err(error(
241                      ErrorCode::TypeError,
242                      path,
243                      format!(
244                          "{}只接受int64或Decimal表达式，实际为{}",
245                          name.to_ascii_uppercase(),
246                          input.data_type.tag()
247                      ),
248                  ));
249              }
250          };
```

即：**`SUM` / `AVG` / `MIN` / `MAX` 只接受 `ScalarType::Int64` 或 `ScalarType::Decimal(..)`**；
其它类型（含任何浮点标签）→ `TYPE_ERROR` / `definition`。
`COUNT` / `COUNT(DISTINCT)` 不限类型（`:220`、`:299-300`）。
`AVG` 的结果类型由 `quotient_type`（`definition.rs:205-208`）与 `average`（`:210-215`）决定；
`SUM` 的结果类型是 `decimal(min(p+10,38), s)`（`:229`）。
这与 ADR-010 决策 5 影响条目（分支版 `docs/decisions/010-duckdb-semantic-rules.md:73`）
引用的 `definition.rs:219-249` 完全一致。

**C-3 `CAST(... AS DECIMAL(18,2))` 在度量表达式里是否被允许？——不允许**

- 度量顶层：`scalar.rs:147` 的 `_ => return Err(invalid())` →
  `UNSUPPORTED_SYNTAX` / `definition` / `/metric_view/definition/measures/{i}/expr`。
- 聚合参数内（`SUM(CAST(amount AS DECIMAL(18,2)))`）：`definition.rs:303` → `row.rs:360` →
  `bind_date`（`row.rs:79-117`）因 `data_type` 不是 `AstType::Date` 而在第 88 行
  `return Err(scope.unsupported(expr))` → `UNSUPPORTED_SYNTAX` / `definition`。
- `ROUND` / `COALESCE` 参数内：`scalar.rs:103-118` 走 `self.value(input)` / `self.common(args)`
  → 同样落到 `scalar.rs:147`。
- 类型推导：**不存在**。后端没有「表达式 → `ScalarType`」的通用推导器；`ScalarType` 只来自
  (i) `from_tag`（catalog 声明，`sql.rs:54-70`）、(ii) `from_data_type`（Arrow 反查，`sql.rs:72-84`）、
  (iii) 聚合签名矩阵（`definition.rs:219-249`）、(iv) 算术规则（`row.rs:268-313`、
  `definition/composite.rs`）。要支持 CAST 必须新增一条推导规则。

**C-4 既有测试 / fixture 覆盖（含行号）**

| 资产 | file:line | 内容 |
|---|---|---|
| fixture | `crates/metric-cli/tests/fixtures/decimal_semantics.json:1-16` | `payments(amount decimal(22,3)?)`；source 为 `SELECT amount AS net FROM payments`；度量 `SUM/MIN/MAX(net)` |
| fixture | `crates/metric-cli/tests/fixtures/decimal_arithmetic.json:1-17` | `payments(amount decimal(12,3)?, quantity int64)`；source 为 `SELECT amount, quantity FROM payments`；度量 `SUM(amount * quantity)`、`SUM(quantity * amount - 0.01)` |
| fixture | `crates/metric-cli/tests/fixtures/decimal_ratios.json:1-18` | `sales(bucket int64, amount decimal(12,3)?, cost decimal(12,3)?)`；度量 `(SUM(amount) - SUM(cost)) / SUM(amount)` |
| 单测 | `crates/metric-compiler/tests/sql_source/decimal_semantics.rs:75-119` | 精度边界、**非法标签全清单**（`:95-117`）、provider schema 不符（`:88-94`） |
| 单测 | `crates/metric-compiler/tests/sql_source/decimal_semantics.rs:121-170` | 两类 source 的精确聚合；输出 schema 断言 `total:decimal(32,3)` / `low:decimal(22,3)` / `priced:int64` / `prices:int64`（`:153-159`） |
| 单测 | `crates/metric-compiler/tests/sql_source/decimal_arithmetic.rs:14-62` | 行级 Decimal 算术与输出标签（`:42-60`：`decimal(33,3)`、`decimal(24,4)`、`decimal(24,5)`、`decimal(34,6)`、`decimal(24,3)`、`decimal(23,4)`、`decimal(38,3)`） |
| 单测 | `crates/metric-compiler/tests/sql_source/decimal_arithmetic.rs:100-122` | `rejects_invalid_decimal_operations`：`amount / 1`、`1 % amount`、`amount + TRUE`、`amount - '1'`、`amount * 1e2`、`amount * .1`、超精度字面量、`COALESCE(amount + 1, 0)` 全部 `TYPE_ERROR` / `definition` / `/metric_view/definition/measures/0/expr` |
| 单测 | `crates/metric-compiler/tests/sql_source/decimal_ratios.rs`（189 行） | Decimal 比率 |
| **CAST 被拒的既有断言** | `crates/metric-compiler/tests/sql_source/temporal_types.rs:82` | `("CAST(occurred_at AS TEXT)", UnsupportedSyntax)` → `definition` / `/metric_view/definition/dimensions/0/expr`（断言在 `:91-96`） |
| **CAST 被拒的既有断言** | `crates/metric-compiler/tests/sql_source/computed_dimensions.rs:160` | `"CASE WHEN net > 0 THEN CAST(net AS TEXT) END"` → `UnsupportedSyntax`（断言在 `:166-171`） |
| 规格 | `specs/009-decimal-semantics/spec.md:7`、`:18` | 标签格式；「暂不接受行级 Decimal 算术、浮点、隐式混型、**通用 CAST** 和自由定型的小数字面量」 |

→ **没有任何 fixture 或单测覆盖「度量表达式内 CAST 到 DECIMAL」**，因为该写法被拒；
反向覆盖（CAST 到非 DATE 被拒）存在两处（上表最后两行）。

**C-5 输出 schema 的类型标签会是什么**

- 当前：不存在（编译失败）。
- 若将来放开，标签由 `ScalarType::tag()`（`crates/metric-compiler/src/sql.rs:86-95`）生成，
  形如 `decimal(18,2)`；再经聚合签名矩阵放大：`SUM` → `decimal(min(18+10,38), 2) = decimal(28,2)`
  （`definition.rs:229`）；`AVG` → `quotient_type`（`definition.rs:205-208`，
  `extra = (38-18).min(4) = 4` → `decimal(22,6)`）；`MIN`/`MAX` → `decimal(18,2)`（`definition.rs:236-238`）。
- 输出 schema 的装配：`crates/metric-compiler/src/lib.rs:196-198`（`output_schema()`）与
  `crates/metric-compiler/src/planner.rs:310`（`plan.schema().fields()`）。
- 血缘会把推导出的标签写进 `graph.fields`：`crates/metric-compiler/src/lineage.rs:75-82`
  ```rust
  75              graph.fields.insert(
  76                  path.clone(),
  77                  Column {
  78                      name: raw.name,
  79                      data_type: value.data_type.tag(),
  80                      nullable: value.nullable,
  81                  },
  82              );
  ```
  并把度量 expr 原文写进 `graph.expressions`（`lineage.rs:74`）。

**C-6 路径 (c) 结论**：**当前不可行**（`scalar.rs:147` + `row.rs:88`）。要放开必须新增
「CAST → ScalarType」推导规则，并同步 `specs/009-decimal-semantics/spec.md:18` 与
`specs/001-semantic-compile/spec.md:78` 的类型白名单叙述。副作用：精度语义进入**度量 expr 文本**
（`lineage.rs:74`），发布范围比较按 `expression_changed` → `Review`（`change.rs:131-133`），
若输出标签变化则 `Breaking`（`change.rs:128-130`）；且**同样不能替代源 DDL 变更**
（执行期 `policy.rs:399` 仍会因物理 `double` 列报 `Error::Schema`）。

---

## 2.4 推荐路径与理由

**推荐：路径 (a)「改源 DDL 列类型 + 源 version 加一 + 新登记许可策略」，并且在 ADR-010 决策 5
补一条「后端侧取得 decimal 的路径 = 源列类型本身，不新增 CAST 语法」。**

理由（逐条对应任务给的四条判据）：

1. **不动既有 revision**：快照把 `catalog.tables` 内联冻结（`crates/metric-catalog/src/snapshot.rs:81`、
   `:176-198`），`restore` 只用冻结 catalog 重编译（`crates/metric-catalog/src/store.rs:203`、`:217`），
   不重新解析源表；`verify_links` 只校验上游模型（`crates/metric-catalog/src/store/graph.rs:80-124`）。
   → 改源 DDL **不会**让既有 revision 的 restore/validate 失配。
2. **不触发 503**：503 `CATALOG_UNAVAILABLE` 只来自 checksum / workspace / actor 不符
   （`store.rs:200-208`）、快照 `validate` 失败（`store.rs:217`）、`format`/`compiler` 常量不符
   （`snapshot.rs:226-231`）与目录不可用（`catalog.rs:118`、`:249`）。改源类型不触碰任何一条。
   代价是**执行期 422 `POLICY_BLOCKED`**（`policy.rs:399`/`:439` → `managed.rs:154` → `catalog.rs:112`）
   与**发布期 422 `BREAKING_CHANGE`**（`change.rs:128-130`、`:52`）——都是 422，不是 503。
3. **口径与类型解耦**：路径 (a) 把精度交给源列类型，度量 expr 保持 `SUM(amount)` 形态，
   与 ADR-010 决策 5（分支版 `:58`「把精度交给源列类型而不是运行时转换」）同向；
   路径 (b)/(c) 都会把 `DECIMAL(18,2)` 写进口径文本（`lineage.rs:52` / `lineage.rs:74`），
   正是决策 5 要避免的耦合。
4. **审计与发布范围可见性**：路径 (a) 的类型变化体现在**结构化字段**上——
   `Column.data_type`（`crates/metric-compiler/src/contract.rs:122-129`）进快照、进
   `graph.fields`（`lineage.rs:75-82`）、进 `change.rs:125-136` 的 `contract_changed` 判定、
   进 `metric.source_versions.table_contract`（`store.rs:115`、`:128`）；路径 (b)/(c) 的精度语义
   只藏在 SQL 文本里，`change.rs:117-121` / `:131-133` 只能给 `Review`，无法机器判定「精度语义变了」。

**路径 (a) 必须同时落实的清单（缺一不可）**

| # | 事项 | 依据 file:line |
|---|---|---|
| 1 | 源表 DDL 改为 `decimal(18,2)`（执行人**未核实**） | 物理表在 `internal.readonly_lab`（`policy.rs:282`、`:321`；`registered.rs:76-79`） |
| 2 | 源 `version` 加一（否则 409） | `store.rs:113-131`、`graph.rs:191-201` |
| 3 | 登记刷新（`POST /v1/catalog/tables`）让 `type` 映射为 `decimal(18,2)` | `metadata.rs:28-44`、`registration.rs:223-249` |
| 4 | **新增接受 decimal 的登记许可策略**（`bigint_v1` 只接受 bigint） | `registered.rs:11`、`:90-99`；装配 `metric-server/src/binding.rs:208-215` |
| 5 | 新建模型名或接受既有模型停在旧类型（`Breaking` 不可豁免） | `change.rs:50-56`、`:125-136`；`publish.rs:174-176` |
| 6 | 重绑 + 重发布（新 binding version） | `policy.rs:376-382`（`verify`）、`managed.rs:291-321`（`publish` + `preflight*`） |

**明确不推荐路径 (b)/(c)**：两者当前都被语法层拒绝（`sql_source.rs:450`、`sql.rs:730-749`；
`scalar.rs:147`、`row.rs:88`），且**都不能替代源 DDL 变更**——执行期
`policy.rs:390-407` 的 `describe` 对物理 `double` 列直接 `Error::Schema`（`policy.rs:399`）。
若仍要选一条作为过渡，路径 (b) 比 (c) 略优（source SQL 全文进血缘 `lineage.rs:52`，
`change.rs:117-121` 会标 `source_changed`），但两者都需显式豁免决策 5 第 58 行并改动后端白名单。

---

## 3. 若后端源列已是 Decimal —— **不适用**

后端仓库内**没有** `sales.orders` 源（§1.2），因此「后端源列已是 Decimal」这一前提在
`origin/main` 上**不成立**，无法给出对应的 file:line。

仓库内**确实存在** decimal 源列的例子，但都不是 `sales.orders`：

| 例 | file:line | 类型 |
|---|---|---|
| 验收实验表 | `scripts/acceptance/lab.py:32-33`（`amount DECIMAL(12,2) NULL`）、`:221`（DDL） | 物理 `DECIMAL(12,2)` |
| 网络自检表 | `scripts/check_database_network.py:148`（`amount DECIMAL(12,3) NULL`） | 物理 `DECIMAL(12,3)`；声明侧 `scripts/check_database_network.py:156` 用 fixture 的 `columns` |
| 编译器 fixture | `crates/metric-cli/tests/fixtures/decimal_semantics.json:11`（`decimal(22,3)`）、`decimal_arithmetic.json:11`（`decimal(12,3)`）、`decimal_ratios.json:12-13`（`decimal(12,3)`） | 声明侧 `decimal(p,s)` |
| Doris 模型 | `crates/metric-doris/src/models/period_sales.json:10-16`、`store_sales.json:10-16` | 声明侧标签 |

→ **ADR-010 决策 5 需要补「后端侧取得 decimal 的路径」**，因为后端今天既没有该源，
也没有任何「DOUBLE → decimal」的后端侧转换路径（`from_tag` 直接拒浮点，`sql.rs:54-70`；
`describe` 直接拒浮点，`policy.rs:399`；`mapping` 标 `unsupported`，`metadata.rs:45-51`）。

---

## 4. 两条相关事实核实

### 4.1 「catalog 恰好一张表」与 JOIN 限制——**仍然成立**

**(1) catalog 恰好一张表（Doris 执行面）——成立**

- 独立/内置模型路径：`crates/metric-doris/src/policy.rs:304-306`
  ```rust
  304  let [table] = request.catalog.tables.as_slice() else {
  305      return Err(DENIED);
  306  };
  ```
  `DENIED` = `Error::Rejected(Reason::ReadBlocked)`（`policy.rs:15`）。
- 登记来源路径：`crates/metric-doris/src/policy.rs:265-267`，同一写法。
- 动态许可另要求 `scans == 1`：`crates/metric-doris/src/policy.rs:36-58`
  （`let mut scans = 0; ... scans == 1 && aggregate`）。
- 登记许可 `bigint_v1` 同样要求 `scans == 1`：`crates/metric-doris/src/registered.rs:157-169`。
- 既有跨层文档已记录同一事实：`docs/agent/specs/2026-12-26-cross-layer-http-contract-draft.md:21`
  「执行面限制：catalog 恰好一张表（`crates/metric-doris/src/policy.rs:299-312`）、动态许可要求
  `scans == 1`（`policy.rs:24-59`）、消费查询拒 JOIN（`crates/metric-compiler/src/query.rs:273-278`）」。
  行号区间 `299-312` 与本次核实的 `304-306`（`prepare_with` 内）一致；
  `265-267`（`prepare_registered` 内）是本次补充核实的第二处。

**(2) 消费查询拒 JOIN——成立**

`crates/metric-compiler/src/query.rs:266-281`（`check_shape`）：

```rust
273      let [from] = select.from.as_slice() else {
274          return Err(unsupported("FROM必须恰好是一个关系"));
275      };
276      if !from.joins.is_empty() {
277          return Err(unsupported("JOIN"));
278      }
279      if sql::plain_table(&from.relation).is_none_or(|(name, _)| single_ident(name).is_none()) {
280          return Err(unsupported("FROM关系"));
281      }
```

**(3) 需要补充的 nuance：source SQL 侧的 JOIN 在编译器里是允许的**

- `crates/metric-compiler/src/sql_source.rs:562-566`（`SelectSpec::branch`）：
  ```rust
  562  let join = match from.joins.as_slice() {
  563      [] => None,
  564      [join] => Some(JoinSpec::parse(join, depth, joined)?),
  565      _ => return Err(unsupported("SQL来源最多支持一次JOIN")),
  566  };
  ```
- `crates/metric-compiler/src/sql_source.rs:334-367`（`JoinSpec::parse`）：只支持
  `INNER JOIN` / `LEFT [OUTER] JOIN`（`:343-347`）、单个等值 `ON`（`:348-355`）、
  两端来自不同表（`:358-360`）；展开后最多一次 JOIN（`:336-339`、`sql_source.rs:126-141`）。
- **但在 Doris 执行面上不可达**：source SQL JOIN 需要 `catalog.tables` 有两张表，
  而 `policy.rs:304-306` / `:265-267` 要求恰好一张表 → `DENIED`。
- 规格同向：`specs/002-sql-source/spec.md:47`（来源可 JOIN）、
  `:53`（「消费查询仍不支持 JOIN」）。
- 编译器本身不限制表数：`crates/metric-compiler/src/definition.rs:94-112`
  （`bind_table` 按全名逐段匹配恰好一张表，多表各自匹配）、
  `crates/metric-catalog/src/snapshot.rs:228`（`sources.len() != catalog.tables.len()` → `Error::Unavailable`）
  与 `:251-253`（`referenced_tables().len() != sources.len()` → `Error::Model`）。

**结论**：任务给的两条评估**仍然成立**；补充一条——「JOIN」限制只在**消费查询**层，
source SQL 层允许一次 JOIN，但在 Doris 执行面上因「catalog 恰好一张表」而不可达。

### 4.2 平台侧种子类型 vs 后端类型标签——是否需要写进 ADR-010

**平台侧事实**

- 建表：`src/genie/backends/seed.py:75-79`
  ```python
  75        con.execute("""
  76            CREATE TABLE sales.orders (
  77                id INTEGER, customer_id INTEGER, product_id INTEGER,
  78                amount DOUBLE, discount DOUBLE, order_date DATE
  79            )""")
  ```
  → `amount` / `discount` 在平台 DuckDB 上是 **DOUBLE**（`seed.py:78`）。
  同文件 `src/genie/backends/seed.py:73`：`sales.products.unit_price DOUBLE`。
- 平台列类型对外暴露的是 **DuckDB 原生类型字符串**，没有映射到后端标签：
  `src/genie/backends/duckdb_backend.py:10-15`（`SELECT ... data_type ... FROM duckdb_columns()`）、
  `:67-70`（`ColumnMeta(name=column, data_type=dtype, ...)`）、
  `src/genie/backends/base.py:13-17`（`ColumnMeta { name, data_type: str, comment }`）。
- 平台**不调用后端**：`git grep -n "v1/compile\|v1/assets\|v1/catalog\|metric-api\|METRIC_API\|8090\|8443" origin/main -- src/genie/ config/`
  只命中平台自己的路由前缀 `src/genie/api/routers/catalog.py:15`（`prefix="/api/v1/catalog"`）。
  即**今天不存在「平台把 `sales.orders` 的 catalog 交给后端」这条链路**。
- 平台侧表结构事实另有记录：`docs/agent/evals/eval-set-replan-facts.md:154`
  「`sales.orders(id INTEGER, customer_id INTEGER, product_id INTEGER, amount DOUBLE, discount DOUBLE, order_date DATE)`。
  与 `src/genie/backends/seed.py:29-51` 一致。」（该文档的 seed 行号区间与当前 `origin/main`
  的 `seed.py:66-79` 不同，属文档陈旧，不影响类型结论。）

**后端侧事实**

- 后端类型标签白名单**不含**任何浮点（§1.4.2）；`DOUBLE` → `UNSUPPORTED_TYPE` / `catalog` /
  `/catalog/tables/{i}/columns/{j}/type` / HTTP 422（§1.4.3；既有断言
  `crates/metric-api/tests/compile.rs:90-97`）。
- 后端 Doris 元数据发现把 `float` 标为 `unsupported`（`crates/metric-doris/src/metadata.rs:49`、`:153`）。
- 后端执行期 `DESC` 对 `double` 直接 `Error::Schema`（`crates/metric-doris/src/policy.rs:399`）。

**回答「是否意味着『同一列在平台 DuckDB 与后端 catalog 里类型不同』这一事实需要写进 ADR-010」**

需要写，但**措辞必须精确**——不是「同一列在两处类型不同」，而是：

> 平台 DuckDB 的 `sales.orders.amount` / `discount` 是 `DOUBLE`
> （`src/genie/backends/seed.py:78`），而后端 catalog 的类型标签白名单**根本不接受浮点**
> （`crates/metric-compiler/src/sql.rs:54-70`；`DOUBLE` → `UNSUPPORTED_TYPE`/`catalog`/422，
> 既有断言 `crates/metric-api/tests/compile.rs:90-97`）。因此「同一列在平台与后端类型不同」
> 在今天**尚未发生**（后端没有该源、平台也不调用后端），但一旦平台把该表交给后端，
> 差异不是「标签写法不同」，而是**后端无法表示平台侧的类型**——必须先改源列类型
> （DuckDB 侧 `DECIMAL(18,2)` + 后端 `decimal(18,2)`），否则编译期 422 `UNSUPPORTED_TYPE`。

同时需要写进 ADR-010 的还有一条**不对称**：平台侧的 `DOUBLE` 过渡期偏离已被决策 5 记录
（分支版 `docs/decisions/010-duckdb-semantic-rules.md:62-63`：「平台侧 seed DDL 暂不改」），
但**后端侧没有对应的「过渡期接受 DOUBLE」机制**——后端是硬拒，不是软偏离。

---

## 5. 未核实项（不推测）

| # | 未核实项 | 原因 |
|---|---|---|
| 1 | 某个**已部署实例**的 `metric.source_versions` / `metric.revisions` 里是否已登记 `sales.orders` | revision 与源合同存放在运行期 PostgreSQL（`crates/metric-catalog/src/store.rs:188`、`schema.sql:7`），仓库内无数据 |
| 2 | 生产 `catalog.json`（`METRIC_CATALOG_CONFIG_FILE`，`deploy/compose.yaml:22`）里 `sources[]` 的实际内容 | 部署密钥，仓库内只有 `.env.example` 与 compose 引用，无实际文件 |
| 3 | 生产 `managed.json`（`METRIC_MANAGED_CONFIG_FILE`，`deploy/compose.yaml:23`）里 `registered[]` 的实际策略与 `contract.columns` | 同上 |
| 4 | 源表 DDL 的**执行责任人**（谁建 `internal.readonly_lab.*`） | 仓库内无迁移脚本、无 owner 声明；`scripts/acceptance/lab.py` 与 `scripts/check_database_network.py` 只是验收/自检脚本 |
| 5 | 生产 Doris 上是否已存在 `sales.orders` 或等价表 | 仓库内无连接信息、无 DDL |
| 6 | ADR-010 决策 5 的**会签状态**与最终定稿 | 分支版 `:81-83` 写「会签人待补。本 ADR 未会签前不作为实现或排期依据」；`origin/main` 上无决策 5 |
| 7 | 平台侧将来把 `sales.orders` 交给后端时的**具体接口与字段映射** | 跨层合同 v0.1 仍是草案（`docs/agent/specs/2026-12-26-cross-layer-http-contract-draft.md`，100 行），未定稿 |
| 8 | `crates/metric-compiler/src/backend/emitter.rs` 在 decimal 源列下的 Doris SQL 形态是否已覆盖 `decimal(18,2)` | 本次未展开核实 emitter 的 decimal 分支；仅核实 `doris_execution_parity.rs:126` 断言 `AVG(CAST(v0 AS DECIMAL(38,7)))` 存在 |
| 9 | `metric-interop`（`/v1/interop/assess`）对外部格式 decimal 的完整支持矩阵 | 仅核实其本地 catalog 校验同样拒 `float8`（`crates/metric-api/tests/assess.rs:172-180`），未逐条核实 `rules.rs` 全部规则 |

---

## 6. 结论速览

1. **后端今天没有 `sales.orders` 源**：`crates/` 下 34 处命中全在测试模块/夹具（§1.1）；
   仓库内无该表 DDL/迁移/种子（§1.2）。因此 `sales.orders.amount` 在后端**既不是 DOUBLE 也不是 Decimal**。
2. **登记时列类型既有「调用方声明」也有「远端发现」**（§1.3）：部署配置（`metric-catalog/src/lib.rs:99-106`、
   `:265-276`；`snapshot.rs:169-175`）与编译请求内联（`contract.rs:97-129`）是声明；
   Doris `DESC` 登记（`metadata.rs:27-52`、`:99-142` → `registration.rs:244-249` → `references.rs:42-58`）
   是发现后映射；外部 provider 同步只留原生类型、不进编译 catalog（`provider.rs:526-532`）。
3. **类型标签白名单只有 6 类**：`utf8` / `int64` / `boolean` / `date` / `timestamp` / `decimal(p,s)`
   （`sql.rs:37-46`、`:54-70`），全小写、无空白、无前导零/符号、`1 ≤ p ≤ 38`、`0 ≤ s ≤ p`、
   恰好两个参数（§1.4.2；拒绝清单 `decimal_semantics.rs:95-117`）。
   **`DOUBLE` / `FLOAT` / `REAL` / `DOUBLE PRECISION` 四者错误完全相同**：
   `UNSUPPORTED_TYPE` / `catalog` / `/catalog/tables/{i}/columns/{j}/type` / HTTP 422
   （`definition.rs:149-156`；`metric-api/src/lib.rs:152-159`；既有断言 `metric-api/tests/compile.rs:90-97`）。
4. **「声明 vs 真实列类型」的校验只在执行期**（§1.5）：`policy.rs:390-407` 的 `describe` 对浮点直接
   `Error::Schema`（`:399`）、`check_table`（`:432-443`）、`registered.rs:133-139` 身份漂移；
   全部映射为 **422 `POLICY_BLOCKED`**（`managed.rs:154` + `catalog.rs:112`）。503 只来自目录层不可用/快照校验失败。
5. **三条路径**：(a) 改源 DDL —— 可行但需 source `version` 加一（否则 409，`store.rs:113-131`）、
   新登记许可策略（`bigint_v1` 拒 decimal，`registered.rs:90-99`）、既有模型发布被 422 `BREAKING_CHANGE`
   硬挡（`change.rs:52`、`:128-130`）；**既有 revision 的 restore 不失配、不触发 503**。
   (b) source SQL 侧 CAST —— **当前被拒**（`sql_source.rs:443-456`、`sql.rs:697-709`、`sql.rs:730-749`），
   且需显式豁免决策 5 第 58 行。 (c) 度量表达式内 CAST —— **当前被拒**（`scalar.rs:147`、
   `row.rs:88`/`bind_date`），无既有 fixture 覆盖，反向覆盖两处（`temporal_types.rs:82`、
   `computed_dimensions.rs:160`）。
6. **推荐路径 (a)**，并在 ADR-010 决策 5 补「后端侧取得 decimal 的路径 = 源列类型本身，不新增 CAST 语法」（§2.4）。
7. **两条相关事实**：「catalog 恰好一张表」（`policy.rs:304-306`、`:265-267`）与「消费查询拒 JOIN」
   （`query.rs:273-278`）**仍然成立**；补充：source SQL 侧允许一次 JOIN（`sql_source.rs:562-566`、
   `:334-367`）但在 Doris 执行面上不可达（§4.1）。平台 `sales.orders.amount` / `discount` 是
   **DOUBLE**（`src/genie/backends/seed.py:78`），后端**无法表示**该类型——需写进 ADR-010，
   措辞为「后端无法表示平台侧类型」而非「两处类型不同」（§4.2）。
