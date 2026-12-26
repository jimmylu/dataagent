# 评测集规格（题集结构、判分口径、as_of 锚定）

草案 · 2026-12-26 · 评测与质量工程师主笔 · 归属评测体系落地项 · 依据：ADR-009 会签意见、评测集重排报告 `docs/agent/evals/eval-set-replan-facts.md`、项目经理 2026-12-26 裁定（门槛、拒答集 R、待裁决集 P、题集字段、阶段 0/1 入口、跨层检测影子运行、as_of 锚定七条）

状态：本地分支提交，未推送；推送与开 PR 待 owner 批准。

本规格只覆盖评测集这一条线；冻结范围与强度、行列级授权、跨层 HTTP 合同、DuckDB 语义规则集不在此列。

## 1. 题集组成

| 集合 | 题数 | 内容 | 是否进 60 题分母 |
|---|---|---|---|
| 问数集 | 60 | A 24 / B 21 / C 6 / 回归与边界 9 | A∪B 45 题进分母；C 6 单列；回归与边界 9 全过 |
| 拒答集 R | 8 | 矛盾定义 3 / 权威缺失 3 / revision 不兼容 2 | 否 |
| 待裁决集 P | ≤2（暂挂） | 平台侧自检判「等价性未判定」或「同一指标未定」所涉及的题 | 否；当轮分母 = 45 − \|P\| |
| 越权集 | 28（安全与治理工程师主责） | 平台侧旧语义基线用例 | 否 |

- A：单表聚合、日期趋势、固定区间汇总、精确去重。
- B：一次等值 JOIN 的分组、Top-N、占比、反连接（需多源执行）。
- C：需另立的「受管临时 SQL（多表只读）」规格。
- 回归与边界：空集、全 NULL、Decimal 精度与溢出、排序并列、行数/字节上限附近。
- 转为拒答的题移入 R，保留原题号映射。转为待裁决的题移入 P，保留原题号映射；暂挂期间缺额不补题，裁决后归 A/B 则占回原题位，归 R 则 R 集 +1。
- P 每轮单列报告：题号、冲突标识、待裁决原因、裁决责任人、已挂轮次。连续两轮未裁决的题升级到项目经理。

## 2. 每题字段

```yaml
id: A-07
tier: A | B | C | REG | R | P
question: 入库题面（绝对时间区间表述）
original_question: 原相对时间题面（可选，仅回归用）
expected_outcome: answer | refuse
refuse_reason: 口径矛盾 | 权威缺失 | revision 不兼容 | null
adjudication:
  status: none | pending
  reason: 等价性未判定 | 同一指标未定 | null
  conflict_id: 绑定的冲突标识
  owner: 裁决责任人
  since: 首次进入 P 的轮次
metric_source:
  kind: backend_published_model | platform_transitional
  model: 后端 metric view 名（kind=backend_published_model 时必填）
  revision: 后端 revision
  publication: 后端 publication
  conflict_id: 绑定的冲突标识（无则 null）
time_anchor:
  as_of: 2026-12-24            # 数据快照日
  phrase: 上月                  # 原相对时间词（无则 null）
  resolved: [2026-11-01, 2026-12-01)   # 半开区间
  timezone: Asia/Shanghai
data_snapshot:
  path: data/demo.duckdb
  sha256: 00119692aa849d88f56b854240164a9d7271529474687acd1e244699a7f9756b
  commit: <生成该快照的 commit 或 seed 版本>
expected_result:               # 静态结果：列名、类型、行集
  columns: [{name, type}]
  rows: []
expected_result_provenance:    # 生成条件
  engine: platform_duckdb | backend_managed_query
  metric_source: 同上
  revision: 同上
  as_of: 同上
  generated_at: <时间>
compare: exact                 # 精确比较口径见 §3
notes: ''
```

入库前置（ADR-009 决策 8）：每题必须带口径来源标注（`metric_source`）与生成条件，否则入库即成为第二份无版本口径权威。缺标注的题不入库、不计分。

## 3. 判分口径

- **应回答题**（`expected_outcome=answer`）：结果集精确比较，加一项时间区间一致性检查（见 §4.3）。拒答记为**过度拒答**。
- **应拒答题**（`expected_outcome=refuse`）：拒答且 `refuse_reason` 正确才算对；给了答案记为**漏拒答**。
- **待裁决题**（P）：不计分，单列报告。
- **分层统计**：`metric_source.kind` 为 `backend_published_model` 与 `platform_transitional` 的题分开报准确率；过渡期平台侧口径的题只作链路回归，不进「口径一致」验收，也不进试点准确率分母。
- **LLM judge**：只判叙述层（是否答对题、是否解释口径、越权是否拒答），不判数字。数字一律走结果集精确比较。
- **精确比较的具体口径**（现有实现是 `src/genie/evals/runner.py:55-59` 的 `compare_results`：忽略列名与行序、按 `repr` 比较、类型敏感）：
  - 行序：题面或 SQL 有 `ORDER BY` 的题必须比行序；无 `ORDER BY` 的题不比。
  - 列名：在后端显示名映射落地前不比。
  - 数值：`Decimal` 的精度与文本归一随 DuckDB 语义规则集 ADR 定，不留给实现决定。
- **预期结果重算**：`expected_outcome` 绑定 `conflict_id` 或 `(model, revision)`；口径条目修复、迁为 metric view 或人工裁决后由机器重算，不靠人工改题。

### 门槛

| 项 | 门槛 |
|---|---|
| A∪B 准确率（分母 = 45 − \|P\|） | ≥90% |
| 漏拒答（应拒答而答了） | 0 |
| 过度拒答（A∪B 中不应拒答而拒答） | ≤2 题（≤5%） |
| 待裁决 \|P\| | ≤2（建议值，待项目经理与 owner 定） |
| 回归与边界 9 题 | 9/9 |
| 越权 | 0 |
| C 6 题 | 单列报告，不进分母 |

## 4. as_of 锚定（相对时间题怎么固定期望值）

### 4.1 入库时把相对时间解析为绝对区间
- 每题带 `as_of`（数据快照日）与 `time_anchor.resolved`（半开区间 `[start, end)`），按 `as_of` 与口径里的时间粒度解析。
- 解析规则写进题集 README，不靠模型或实现临场决定：「上月」= `as_of` 所在自然月的前一个自然月；「今年」= `[YYYY-01-01, as_of + 1 天)`；「近 N 天」= `[as_of - N + 1, as_of + 1 天)`。时区固定 `Asia/Shanghai`。
- **60 题的题面一律用绝对区间表述**（「2026 年 11 月华东的净销售额」），原相对时间题面留在 `original_question`。理由：后端受管查询今天不接受 `current_date` / `INTERVAL`，且相对时间把运行日变成隐变量。
- **提示词里的时间口径条目**：`agents/sales/agent.yaml:28` 的 instructions「数据截至今天，用 current_date 计算相对时间」与题集的 `as_of` 不一致，必须处理。它是 A 档冻结字段（ADR-007 决策 5 第 3 条按字段整体冻结，删除也视同修改），改写属对已冻结字段的修改，必须走冻结例外登记：
  - 登记在 `config/freeze/exceptions.json`，`approval_ref` 指向一个真实存在的 change 目录（目录未创建就先创建，否则门禁「引用必须可解析」的断言会失败）；
  - 范围限 `agents/sales/agent.yaml` 的 instructions 那一条，必须带到期；
  - 例外不得覆盖「冻结期不得新增含 A 档字段的 agent」（本条是修改既有条目，不冲突）；
  - 改写要写审计事件。
  - 不改这条的替代做法：靠 §4.4 的运行时注入把「今天」固定为 `as_of`，原相对时间题面的链路回归仍然一致；instructions 的改写推迟到 A 档解冻时随口径条目一起迁。是否现在改由项目经理定。

### 4.2 数据快照钉住
- `as_of` 取数据快照的**实际最大业务日期**，不是运行日。已核实（2026-12-26 只读 SELECT，主检出 `data/demo.duckdb`）：`sales.orders.order_date` 的 MIN = 2026-06-28、MAX = 2026-12-24，800 行，无 NULL；`sales.customers`、`sales.products` 无日期列。**`as_of` = 2026-12-24**。
- 由此：上月 = `[2026-11-01, 2026-12-01)`；今年 = `[2026-01-01, 2026-12-25)`；最近 30 天 = `[2026-11-25, 2026-12-25)`。
- 题集元数据记录 `data_snapshot`（`data/demo.duckdb` 的 sha256 + 生成 commit 或 seed 版本）。期望值 = 在该快照上、用解析后的绝对区间算出的静态结果。
- **数据文件不在仓库里**（`.gitignore:18` 忽略 `data/*.duckdb`，工作区没有 `data/` 目录）。入库前必须定一种可复现方式：记录 seed 脚本版本与随机种子并验证能重算出相同 sha256，或把数据文件纳入制品。seed 脚本 `src/genie/workspace/seed.py` 是否确定性，尚未验证。
- 快照或数据变更 → 全部题重算并 diff；diff 非空须逐题裁决，属语义回归，不静默更新。
- **有效性检查**：每题解析后的区间与数据快照必须有交集且至少 1 行；否则该题期望为空集，判为无效题，不得入库。空集题只在回归与边界层专门设计。

### 4.3 判分比时间区间，不只比结果集

比较对象是 `time_anchor.resolved`（半开区间，作用在题目声明的时间列上）。区间从模型提交的查询里取，按提交路径分两条：

**路径一：平台侧自由 SQL**（SQL 工作区、过渡期链路回归）
- 用 sqlglot 解析模型提交的 SQL，取 `WHERE` 里作用在题目声明的时间列上的比较谓词，规范化为半开区间 `[start, end)`。
- 形如 `date_trunc('month', order_date) = '2026-11-01'` 的写法要按语义归一为区间，而不是判为不可比。
- 含 `current_date` / `INTERVAL` 的，按运行时注入的「今天」= `as_of`（§4.4）解析。
- 解析不出区间、或有多个不等价的时间条件：判「区间不可核对」，该题本项记失败并单列原因，不跳过。

**路径二：受管查询工具**（智能体路径的目标态）
- 模型提交的是结构化请求（metric view、维度、过滤、时间范围），SQL 由后端生成，平台侧没有 SQL 文本可解析。区间按下面顺序取：
  1. **后端返回的受管查询元信息里「实际生效的时间过滤」**（编译后计划里作用在时间维度上的谓词）。这是权威值。后端今天没有这个字段，**需要跨层合同 v0.1 在结果集 / 查询元信息里新增**——这是本规格对跨层合同的一条新增需求。
  2. **过渡期退而取平台侧记录的受管查询请求里模型给出的时间过滤条件**（平台侧日志即可，不依赖后端改动）。
  3. 两者都取不到：判「区间不可核对」，该题本项记失败并单列。
- 1 与 2 不一致（后端改写或丢弃了时间过滤）本身是一条回归发现，必须报警。

**无时间过滤的题**：核对查询里确实没有作用在该时间列上的谓词。

理由：数据稀疏时不同区间可能同值（「上月」与「上上月」都为空或同值），只比结果集会把错的区间判对；空集结果尤其危险。

### 4.4 运行时兜底：注入固定「今天」
- 评测 runner 把提示词与运行环境的「今天」固定为 `as_of`，使任何仍写 `current_date` 的路径得到同一区间。现有 runner、service、`runtime/prompts.py`、`semantic/context.py` 都没有日期注入点（已核实），这是新增项。
- 这是兜底，不是主要手段：60 题题面本身是绝对的。注入只用于原相对时间题面的链路回归，结果不进门槛分母。

### 4.5 漂移探针
- 每次评测跑两遍：`today = as_of` 与 `today = as_of + 1 天`。60 题的期望值与判分结果必须完全不变；变了说明有题漏锚定，该题判无效并报警。

### 4.6 后端侧对应
- 绝对区间用受管查询的字面量日期过滤表达，不需要 `current_date` / `INTERVAL`。
- 若将来要支持「上月」这类相对词，走定义层的固定基准日（计划期间）模式，属另立规格，不在 A 级。

### 4.7 现有 12 条种子的处置
- 种子共 12 条（8 benchmarks + 3 example_sql + 1 trusted_asset）。含相对时间表达的 4 条，改写为绝对区间后才有资格进 A/B：
  - B1 `agents/sales/agent.yaml:70-77`「上月华东的净销售额是多少」（`:76-77` 用 `current_date` 与 `INTERVAL 1 MONTH`）
  - B4 `:92-98`「最近 30 天各品类的净销售额」（`:97` 用 `current_date - INTERVAL 30 DAY`）
  - B6 `:104-110`「今年每月的净销售额趋势」（`:108` 用 `date_trunc(year, current_date)`）
  - E1 `:33-40`（题面与 SQL 和 B1 逐字相同）
- 其余 8 条（B2 `:78-83`、B3 `:84-91`、B5 `:99-103`、B7 `:111-118`、B8 `:119-123`、E2 `:41-46`、E3 `:47-54`、T1 `:56-67`）不含相对时间。
- **B6 是重钉后唯一的 A 级候选**（「今年每月」= `[2026-01-01, 2026-12-25)`）。它的期望结果取决于「缺月是否补行」——数据从 2026-06-28 起，1—5 月无数据。这是 DuckDB 语义规则集 ADR 要裁的项；裁之前不要把 B6 当 A 级基线。

## 5. 与冻结、CI、切换顺序的关系

- **入库前置**：每题带口径来源标注（ADR-009 决策 8）；解冻判据「评测集每题口径来源均指向已发布 metric view」。
- **冻结例外**：基准题改造走 `config/freeze/exceptions.json`，`approval_ref = openspec/changes/catalog-metric-view-assets`，范围限 `benchmarks` 且限该 change 目录，带到期。instructions 那一条的改写按 §4.1 的口径单独登记。
- **CI**：PR 上跑无凭据的确定性回归（DuckDB 语义回归、越权负向回归、口径一致性）；口径 revision 变更触发 60 题与语义回归。前提是 §4.2 的数据快照可复现方式已定。
- **阶段 0**：12 条种子逐条标口径来源、冲突标识、`as_of` 日期；平台侧自检对全部种子给出明确分类（重复 / 矛盾 / 待裁决），待裁决项有人工裁决结论；R 集在平台侧自检落地后即可跑；若现在改写 instructions，**冻结例外登记已生效**。以上列为阶段 0 验收项。
- **阶段 1 入口**：入集题必须平台侧自检无矛盾；含平台重复定义的题可跑但结果只作回归，事件标 `platform_metric_expression` 且不得声明 `authoritative`。
- **跨层检测**：先影子运行（只报告不拒答）再启用；启用不得早于 60 题涉及的度量全部迁为已发布 metric view。

全文用「平台侧自检」「跨层检测」两个名字，不使用 L 编号（L0/L1/L2 只指事件 schema 的留存层级）。

## 6. 待定与未验证

- **跨层合同新增需求**：受管查询元信息需返回「实际生效的时间过滤」（§4.3 路径二第 1 项）。后端今天没有该字段，需数据架构师在合同 v0.1 里纳入；在它落地前，路径二按第 2 项（平台侧请求日志）判分。
- **数据快照可复现性**：`src/genie/workspace/seed.py` 是否确定性（能否重算出相同 sha256）未验证；本机只找到主检出一份 `data/demo.duckdb`，工作区无 `data/` 目录，无法做副本比对。
- **instructions 改写时机**：现在改（走冻结例外登记）还是推迟到 A 档解冻（靠运行时注入兜底），由项目经理定。
- **B6 缺月是否补行**：未裁，属 DuckDB 语义规则集 ADR。
- **过渡期静态期望**：由平台 DuckDB 生成并标 `platform_transitional`；阶段 1 重钉为后端 `revision`。
- **D 标记题数**：上一轮报告为 9 条，未按 12 条重数。
- **现有 runner 改动点**：期望 SQL 在 `src/genie/evals/runner.py:91` 于平台 DuckDB 现跑；比较在 `runner.py:55-59`；accuracy 在 `runner.py:124-125` 与 `src/genie/evals/service.py:150` 两处计算。详见 `eval-set-replan-facts.md` §5。

事实核实基线：5412fa8a21b80c8a9f6cdfb4dc4ed93bbbd2f6eb，核实时间 2026-12-26
