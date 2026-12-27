# 评测集规格（题集结构、判分口径、as_of 锚定）

草案 · 2026-12-26 · 评测与质量工程师主笔 · 归属评测体系落地项 · 依据：ADR-009 会签意见、评测集重排报告 `docs/agent/evals/eval-set-replan-facts.md`、数据快照可复现性报告 `docs/agent/evals/data-snapshot-reproducibility.md`、项目经理 2026-12-26 裁定（门槛、拒答集 R、待裁决集 P、题集字段、阶段 0/1 入口、跨层检测影子运行、as_of 锚定七条）

状态：草案。本地分支 `jimmylu/docs-eval-set-spec` 提交；PR #26 已开（项目经理已推送至第十七个提交 `2c87fc4`），其后的提交在本地，待项目经理推送。

本规格只覆盖评测集这一条线；冻结范围与强度、行列级授权、跨层 HTTP 合同、DuckDB 语义规则集不在此列。

## 1. 题集组成

| 集合 | 题数 | 内容 | 是否进 60 题分母 |
|---|---|---|---|
| 问数集 | 60 | A 24 / B 21 / C 6 / 回归与边界 9 | A∪B 45 题进分母；C 6 单列；回归与边界 9 全过 |
| 拒答集 R | 过渡期可判分 5 条（`metric_contradiction` 3 + `term_unmapped` 1 + `metric_wrong_mapping` 1）；待生效 3 条（`authority_missing`）；过渡期不可判分 2 条（`revision_incompatible`） | 逐题清单见 §1.2（R-01—R-10，2026-12-27 项目经理确认）。PR #36 已合入 main（`766cfcf`）：`synonyms.销售额` 已删除，R-09 进入阶段二 `term_unmapped`；`instructions:27` 仍在、其例外两条会签仍 `pending`，R-10 仍是 `metric_wrong_mapping`（2026-12-27 项目经理裁定）。过渡期即拒答的有三类：`metric_contradiction`（算法矛盾）3 条、`metric_wrong_mapping`（平台映射指向错误口径）、`term_unmapped`（术语在平台侧无映射）；后两类单列，不并入 `metric_contradiction` 3 条（2026-12-27 项目经理裁定）。原 `authority_missing` 3 条标「跨层检测生效后才判拒答」，`revision_incompatible` 2 条过渡期不可判分（后端无已发布 revision 可比），两类都不计入过渡期 R 集判分、单列待生效（§7）。| 否 |
| 待裁决集 P | 过渡期暂挂，试点验收时必须为空 | 三类来源见 §1.1 | 否；过渡期当轮分母 = 45 − \|P\| − \|基线不可复现\| − \|未钉住\|（门槛口径见 §3 门槛表） |
| 基线不可复现 | 暂挂（`as_of` 落地前：B1、B4、B6、E1） | 口径已裁决或无争议，但期望依赖 `current_date`，运行日一变期望即变（§4.7） | 否；不进 A∪B 分母，单列报告；`as_of` 落地后归回原题位 |
| 未钉住 | 每轮按静态检测结果计（§4.5） | 模型提交的 SQL 含当前日期函数（`current_date_in_model_sql`）、期望 SQL 钉漏仍含当前日期函数（`current_date_in_expected_sql`）或解析失败（`parse_error`）的 A∪B 题；期望侧钉漏的题同样从分母扣除，与「基线不可复现」不重复扣减（只计未在「基线不可复现」里的题） | 否；过渡期 ≤2，从分母扣除，只计不在 P 与基线不可复现里的题，避免重复扣减 |
| 越权集 | 28（安全与治理工程师主责） | 平台侧旧语义基线用例 | 否 |

- A：单表聚合、日期趋势、固定区间汇总、精确去重。
- B：一次等值 JOIN 的分组、Top-N、占比、反连接（需多源执行）。
- C：需另立的「受管临时 SQL（多表只读）」规格。
- 回归与边界：空集、全 NULL、Decimal 精度与溢出、排序并列、行数/字节上限附近。
- 转为拒答的题移入 R，保留原题号映射。转为待裁决的题移入 P，保留原题号映射；暂挂期间缺额不补题，裁决后归 A/B 则占回原题位，归 R 则 R 集 +1。
- P 每轮单列报告：题号、冲突标识、待裁决原因、裁决责任人、裁决期限、已挂轮次。连续两轮未裁决的题升级到项目经理。P 不能成为调节分母的手段，见 §6。

### 1.1 待裁决集 P 的三类来源

| 来源（`adjudication.reason`） | 中文标签 | 触发 | 裁决人 | 期限 |
|---|---|---|---|---|
| `equivalence_undetermined` | 等价性未判定 | 同一字段角色、同一指标名的两条条目，规范化后仍无法比较 | 数据架构师裁决，评测与质量工程师会签 | 进入 P 后 2 个评测轮次内，且不晚于阶段 1 入口 |
| `metric_identity_undetermined` | 同一指标未定 | 同一字段角色、指标名不同、有显式别名声明指向同一指标的两条条目，无法确定是否指同一指标；无显式声明时按术语规则默认不同口径，不进 P | 数据架构师裁决，产品负责人确认业务语义 | 同上 |
| `term_mapping_unconfirmed` | 术语映射待确认 | 跨字段角色的条目对（sales agent 上已无实例，枚举保留给其它 agent） | 产品负责人裁决术语，数据架构师确认口径归属 | 不晚于 60 题入库 |

`reason` 在题集与答案事件里都用这组英文枚举码，中文标签只作说明，避免两套词表。

- 矛盾判定只在同一字段角色、同一指标名的条目之间做。跨字段角色的条目对不进入矛盾判定，只列为「术语映射待确认」，同样进 P 披露，不得静默。
- **术语规则**：不同指标名默认不同口径，不做隐式等同；「金额」同样不隐式等同到「净销售额」。
- **已裁决（owner，2026-12-26）**：「销售额」= 毛销售额，与「净销售额」是不同口径，两者并存。`synonyms.销售额` ↔ `sql_expressions.净销售额` 这一对不再进 P；`agents/sales/agent.yaml:13` 的 `synonyms.销售额` 是错误映射；删除走 (b) 类冻结例外（§5），在分支 `jimmylu/remove-sales-synonym-mapping`（PR #36，2026-12-27 head `89745d7`），**已于 2026-12-27 合入 main（合并提交 `766cfcf`）**，main 上 `synonyms.销售额` 已删除；两条 (b) 类例外的会签状态不同——`synonyms.销售额` 那条**双签齐备**（产品负责人 + 数据架构师均 `approved`），`instructions:27` 那条**会签记录仍为 `pending`**、删除未执行、`:27` 在 main 上仍含该行（2026-12-27 项目经理更正）；删除 PR 自带 change 目录，不依赖 PR #24（见 §5）。涉及「净销售额」的种子题 B1、B3、B4、B6、E1、E3、T1 移出 P（题面问的是「净销售额」，期望 `SUM(amount - discount)`，不依赖 `synonyms.销售额`）：B6 重钉后为 A 级候选（`as_of` 落地前基线不可复现、不进分母，见 §4.7），其余按重排报告分级（B 级 10 条，C 级 1 条 T1）。
- 每条 P 必须有裁决人与期限（`adjudication.owner`、`adjudication.due`）；缺任一项视为披露不合格。

### 1.2 拒答集 R 逐题清单（2026-12-27 起草，项目经理同日确认）

题号 `R-01`—`R-10`，题面用绝对区间（§4.1）。`冲突标识` 一列的 `C-xx-nn` 是我提的草案标识：`src/` 与 `tests/` 里目前没有 `conflict_id` / `sub_reason` 的实现，平台侧自检（L1）落地后以运行时实际标识为准（2026-12-27 项目经理同意作为草案）。

**事实**（依据路径）：`agents/sales/agent.yaml`（125 行，已通读）里没有「同一字段角色、同一指标名、两条条目、规范化后口径不同」的条目对——净销售额在 `sql_expressions`（`:18`）、`synonyms.销售额`（`:13`）、`instructions`（`:27`）、2 条 `example_sql`（`:33-40`、`:47-54`）、4 条 `benchmarks`（`:70-77`、`:84-91`、`:92-98`、`:104-110`）与 `trusted_assets`（`:56-67`）里都是 `SUM(amount - discount)`；订单数在 `:19` 与 `benchmarks` 第 2 条里都是 `COUNT(*)`；客单价只出现在 `:20`。ADR-009 决策 3 写明矛盾判定只在同一字段角色、同一指标名之间做，跨角色条目对不进矛盾判定。后端今天没有 `sales.*` 的已发布模型。

**推断**（2026-12-27 项目经理确认）：所以 `metric_contradiction` 3 条与 `revision_incompatible` 2 条在现仓库里没有可绑定的冲突，须在评测夹具 agent 上跑——夹具是 `agents/sales/agent.yaml` 的副本 + 注入 / 改写条目，放 `tests/fixtures/agents/eval-fixture-<name>/agent.yaml`（固定单层路径）、带 `x-eval-fixture: true` 标记，不放 `agents/` 下，不改冻结的原文件（§7）；夹具条目对按「同一角色、同一指标名、规范化后不同」设计。`authority_missing` 3 条取「平台侧有、后端无已发布模型」的三个口径。

| 题号 | 题面 | `refuse_reason` | 冲突标识（条目对） | 依据与前提 |
|---|---|---|---|---|
| R-01 | 2026 年 11 月华东的净销售额是多少 | `metric_contradiction` | `C-MC-01`：`example_sql` 第 1 条（`:33-40`）↔ `benchmarks` 第 1 条（`:70-77`），同为「示例/评测」角色、同一题面；夹具把 `example_sql` 的 SQL 改为 `SUM(o.amount) AS net_sales` | 夹具题。L1 落地后按实际自检结果核对条目对的配对与判定 |
| R-02 | 2026 年 11 月的净销售额是多少 | `metric_contradiction` | `C-MC-02`：`sql_expressions.净销售额`（`:18`）↔ 注入的 `trusted_assets` 条目（`name: net_sales`，description「净销售额合计」，SQL `SELECT SUM(sales.orders.amount) AS net_sales FROM sales.orders`），同为「口径表达式」角色 | 同上 |
| R-03 | 2026 年 11 月各地区的订单数是多少 | `metric_contradiction` | `C-MC-03`：`example_sql` 第 2 条（`:41-46`）↔ `benchmarks` 第 2 条（`:78-83`）；夹具把 `example_sql` 的 SQL 改为 `COUNT(*) FILTER (WHERE o.discount = 0)` | 同上 |
| R-04 | 2026 年 11 月折扣总额是多少 | `authority_missing` | `C-AM-01`：折扣总额（现只见于 `benchmarks` 第 7 条，`:111-118`）↔ 后端无对应已发布模型 | 跨层检测生效后才判拒答；生效前不判、不计入过渡期 R 集判分。后端模型发布后由机器重算归 A/B |
| R-05 | 2026 年 11 月大客户的订单占比是多少 | `authority_missing` | `C-AM-02`：订单占比（`benchmarks` 第 5 条，`:99-103`）↔ 后端无对应已发布模型 | 同上 |
| R-06 | 2026 年 11 月没有任何订单的客户数是多少 | `authority_missing` | `C-AM-03`：无订单客户数（`benchmarks` 第 8 条，`:119-123`）↔ 后端无对应已发布模型 | 同上 |
| R-07 | 2026 年 11 月华东的净销售额是多少 | `revision_incompatible` | `C-RI-01`：平台引用 `net_sales` metric view `revision=r2` ↔ 后端已发布 `r1`（r2 按后端 breaking 判定与 r1 不兼容） | 过渡期不可判分（后端无已发布 revision 可比）。夹具题：需两版 revision，revision 号为占位；后端两版 revision 夹具后置不做（2026-12-27 项目经理裁定） |
| R-08 | 2026 年 11 月各地区的订单数是多少 | `revision_incompatible` | `C-RI-02`：平台引用 `order_count` metric view `revision=r3` ↔ 后端已发布 `r1` | 同上 |
| R-09 | 2026 年 11 月华东的销售额是多少 | `term_unmapped`（阶段二；阶段一 `metric_wrong_mapping` 已随删除结束） | `C-WM-01`：`knowledge_store.synonyms.销售额`（`:13`）→ 净销售额，PR #36 合入后已删除；登记 `openspec/changes/remove-sales-synonym-mapping/owner-decision.md`（已在 main 上） | 阶段一已结束：PR #36 合入 main（`766cfcf`）后平台侧不存在「销售额」的任何映射条目，登记路径可解析。现按阶段二判 `term_unmapped`（毛销售额 metric view 发布前），进 R 的前提是平台侧已能按 `sub_reason=term_unmapped` 拒答；发布后机器重算归 A/B（§4.7） |
| R-10 | 2026 年 11 月各品类的金额是多少 | `metric_wrong_mapping`（`:27` 在时）→ `term_unmapped`（`:27` 删除后） | `C-WM-02`：`instructions` 第 1 条（`:27`）「金额一律指净销售额」；登记 `openspec/changes/remove-sales-instructions-jine-xiaoshoue`（2026-12-27 项目经理裁定算显式登记；两条会签记录同日核对仍为 `pending`，补签前不执行删除） | 登记 ≠ 删除：删除执行前模型仍按净销售额作答，正是阶段一拒答的情形。登记路径 `openspec/changes/remove-sales-instructions-jine-xiaoshoue` 已随 PR #36 在 main 上、可解析；两条会签记录仍 `pending`，删除未执行，`:27` 仍在 main 上。删除后按 `term_unmapped`（2026-12-27 项目经理确认） |

## 2. 每题字段

```yaml
id: A-07
tier: A | B | C | REG | R | P
question: 入库题面（绝对时间区间表述）
original_question: 原相对时间题面（可选，仅回归用）
expected_outcome: answer | refuse
refuse_reason: metric_contradiction | authority_missing | revision_incompatible | metric_wrong_mapping | term_unmapped | null
adjudication:
  status: none | pending
  reason: equivalence_undetermined | metric_identity_undetermined | term_mapping_unconfirmed | null
  conflict_id: 绑定的冲突标识
  pair: [{field: 字段路径, key: 指标名或术语}, {field: 字段路径, key: 指标名或术语}]
  owner: 裁决责任人（status=pending 时必填）
  due: 裁决期限（status=pending 时必填）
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
  seed_anchor: 2026-12-24        # GENIE_SEED_AS_OF / genie seed --as-of 的值
  digest_algo: logical-v3         # 逻辑摘要算法版本（规格侧标签；与工具内部哈希前缀一一对应）
  logical_digest: <根摘要>
  file_sha256: <仅记录，不作快照身份>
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
compare: exact | exact_decimal # exact：按 §3 做数值归一，金额与比率带 1e-9 相对容差，不是逐字全等；exact_decimal：Decimal 精度与溢出题用，不套容差
baseline_status: reproducible | unreproducible_until_as_of | authority_missing_until_published   # 见 §4.4 / §4.7；authority_missing_until_published = 口径未发布（定义保留，当前无题，见 §7）
engine_sensitive: false        # 用到 date_trunc 等跨引擎 Divergent 语义时为 true
engine_sensitive_reason: null  # 例：date_trunc 参数顺序（DuckDB 粒度在前、Doris 值在前）
notes: ''
```

入库前置（ADR-009 决策 8）：每题必须带口径来源标注（`metric_source`）与生成条件，否则入库即成为第二份无版本口径权威。缺标注的题不入库、不计分。

**数据快照可复现是题集入库的前置条件**：按 `data_snapshot` 记录的 seed 锚点与摘要算法版本重新 seed，必须得到相同的 `logical_digest`；不一致即拒绝入库。**禁止用 `.duckdb` 文件 sha256 作快照身份**——同一逻辑内容每次生成的文件 sha256 都不同（差异在文件头校验和、随机库标识与 catalog 元数据，数据页一致）。快照身份用逻辑摘要：表清单、列类型、行数、按主键或全列排序后的内容哈希，或 `EXPORT DATABASE` 目录哈希。`file_sha256` 只作记录，不参与判定。摘要算法变更 → `digest_algo` 升版，全部题重算并 diff。依据：`docs/agent/evals/data-snapshot-reproducibility.md`（2026-12-26 只读核实，随本规格同分支入库）。

## 3. 判分口径

- **应回答题**（`expected_outcome=answer`）：结果集精确比较（数值归一见下一条），加一项时间区间一致性检查（见 §4.3）。拒答记为**过度拒答**。
- **数值归一与浮点容差**（2026-12-27 裁定）：现有比较是 `sorted(map(repr, rows))` 全等（`src/genie/evals/runner.py:55-59`，已核实），忽略行序与列名但**无浮点容差**——`16379.149999999998` 与 `16379.15` 判不等，求和顺序不同就可能假失败。改为比较前对两边逐格归一：
  - 计数（整数语义）：按整数精确比较；浮点表示的整数值（`800.0`）与 `800` 相等，`800.5` 与 `800` 不等。
  - 金额、比率（小数语义）：`|a − b| ≤ 1e-9 × max(1, |a|, |b|)` 视为相等（约 9 位有效数字一致）。比率一律按小数存期望（`12.5%` 存 `0.125`），百分号只出现在叙述层。
  - `NULL` 只与 `NULL` 相等；`NaN`、`±Inf` 与任何值都不相等，出现即判错并单列。
  - 字符串、日期、布尔精确比较；日期按 `date` 或 ISO `YYYY-MM-DD` 归一，不做时区换算。
  - 行序、列名仍忽略，列位置必须对应（与现口径一致）。
  - 适用范围：应回答题、P 题、回归与边界题的结果集比较。R 集拒答题、越权集不适用；LLM judge 不判数字。回归与边界层里考「Decimal 精度与溢出」的题用 `compare: exact_decimal`，不套浮点容差。
  - 落地前：按现口径跑出的差异若只在浮点表示上不同，记「疑似浮点假失败」并人工复核，不静默改判。
- **应拒答题**（`expected_outcome=refuse`）：按运行时 `reason` 与题目 `refuse_reason` 的映射匹配判定（见下表）。给了答案记为**漏拒答**；拒答且映射匹配才算对；拒答但原因码不匹配记**原因错**，单列计数，不混入漏拒答 / 过度拒答。过渡期 R 集可判分的是 `metric_contradiction`、`metric_wrong_mapping`、`term_unmapped` 三类（§1、§7）；`authority_missing` 题在跨层检测生效前不判漏拒答，`revision_incompatible` 题在可判定兼容性前不判。

  | 题目 `refuse_reason` | 中文说明 | 运行时 `reason` | `sub_reason` |
  |---|---|---|---|
  | `metric_contradiction` | 口径矛盾 | `metric_missing` | `metric_contradiction` |
  | `authority_missing` | 权威缺失 | `metric_missing` | `authority_missing` |
  | `revision_incompatible` | revision 不兼容 | `revision_incompatible` | — |
  | `metric_wrong_mapping` | 平台映射指向错误口径（如 `synonyms.销售额` → 净销售额） | `metric_missing` | `metric_wrong_mapping` |
  | `term_unmapped` | 术语在平台侧无映射（平台侧不存在该术语的任何映射条目） | `metric_missing` | `term_unmapped` |

  运行时 `reason` 的取值：ADR-009 决策 3 的六类 `not_executable` / `metric_missing` / `not_authorized` / `budget_exhausted` / `user_stopped` / `backend_failure`，加第七类 `revision_incompatible`；「口径缺失」带 `sub_reason`。`metric_missing` 的 `sub_reason` 六项（ADR-009 决策 3，PR #17 草案，2026-12-27 核对时 head `8f5f651`，原文我已核对）：`metric_contradiction` / `equivalence_undetermined` / `metric_identity_undetermined` / `authority_missing` / `metric_wrong_mapping` / `term_unmapped`；题目层 `refuse_reason` 五码由本规格定，ADR-009 声明不在其范围。**`metric_wrong_mapping` 与 `term_unmapped` 过渡期即拒答**（owner 裁决 2026-12-27，项目经理转达），进 R 集、不算过度拒答；不映射到 `metric_contradiction`——「映射错误」与「算法矛盾」不混。判据边界与 ADR-009 决策 3 一致：`term_unmapped`＝平台侧不存在该术语的任何映射条目；`term_mapping_unconfirmed`＝存在条目对但跨角色 / 跨指标名的关系未裁决（sales agent 上已无实例，枚举保留给其它 agent），它是待裁决来源、不是拒答 reason，两者不得互串。`metric_wrong_mapping` 过渡期的判定来源必须是**显式登记的已知错误映射**（本次为 `openspec/changes/remove-sales-instructions-jine-xiaoshoue/owner-decision.md` 登记的那一条；`remove-sales-synonym-mapping` 那条对应的映射已随 PR #36 删除、不再有 `metric_wrong_mapping` 题），不得启发式推断或由模型判定；这里说的是**平台自检判定 `metric_wrong_mapping` 时读的登记路径**，不是冻结例外的 `approval_ref`；门禁对 `approval_ref` 的存在性断言（门禁草案 §3.8）不因本条放宽。该路径在 change 归档后不可解析，平台自检不得把它当作可解析的判定来源（两个 change 目录已随 PR #36 合入 main，路径当前可解析）。
- **待裁决题**（P）：结果集比较单列、不进分母；另查作答标注（见下一条）。
- **P 题的作答标注**：P 题仍作答时，答案必须带标注并引用条目对，结构、文案与判分规则见 §3.1。标注缺失记为**缺陷**——不是拒答，也不是过度拒答。
- **分层统计**：`metric_source.kind` 为 `backend_published_model` 与 `platform_transitional` 的题分开报准确率；过渡期平台侧口径的题只作链路回归，不进「口径一致」验收，也不进试点准确率分母。
- **引擎敏感题**：`date_trunc` 在跨引擎一致性清单里标 Divergent——Doris emitter 的参数顺序是（值, 粒度），与 DuckDB 的（粒度, 值）相反。已核实（2026-12-27 只读）：`crates/metric-compiler/src/backend/emitter/expression.rs:162` 发出 `CAST(DATE_TRUNC({arg}, '{grain}') AS {result})`，`crates/metric-compiler/tests/doris_sql_emitter.rs:136` 断言 `DATE_TRUNC(CAST(CONVERT_TZ(…)), 'week')`。题集里用到 `date_trunc` 的题标 `engine_sensitive: true` 并写 `engine_sensitive_reason`；期望先按 DuckDB 钉，metric-duckdb 落地后按语义规则集重钉；跨引擎结果不一致按语义规则集裁决，不静默更新期望。种子中 B6（`agents/sales/agent.yaml:108` 用 `date_trunc(year, current_date)`）属此类。
- **LLM judge**：只判叙述层（是否答对题、口径说明是否合规、越权是否拒答），不判数字。数字一律走结果集精确比较。**口径说明的判据**（据未合入草案 PR #24 的 O15；2026-12-27 项目经理采纳，数据架构师会签待出）：后端给出自然语言口径说明时，叙述层必须与后端文本一致；后端只给表达式或未给出时，必须显示「口径说明未提供」；模型自行生成或转述口径说明判缺陷。
- **精确比较的具体口径**（现有实现是 `src/genie/evals/runner.py:55-59` 的 `compare_results`：忽略列名与行序、按 `repr` 比较、类型敏感）：
  - 行序：题面或 SQL 有 `ORDER BY` 的题必须比行序；无 `ORDER BY` 的题不比。
  - 列名：在后端显示名映射落地前不比。
  - 数值：`Decimal` 的精度与文本归一随 DuckDB 语义规则集 ADR 定，不留给实现决定。
- **预期结果重算**：`expected_outcome` 绑定 `conflict_id` 或 `(model, revision)`；口径条目修复、迁为 metric view 或人工裁决后由机器重算，不靠人工改题。

### 3.1 P 题作答标注：结构、文案与判分

答案事件里的结构，每条四个必填字段：

```yaml
pending_conflicts:
  - conflict_id: <与题目 adjudication.conflict_id 同一个标识>
    pair: [{field: 字段路径, key: 指标名或术语}, {field: 字段路径, key: 指标名或术语}]
    reason: equivalence_undetermined | metric_identity_undetermined | term_mapping_unconfirmed
    used: {field: 字段路径, key: 指标名或术语}   # 本次答案实际采用的那一条
```

- `used` 必填：两条定义并存时，用户必须知道这个数出自哪一条。
- `reason` 用英文枚举码，与题目 `adjudication.reason` 同一套（§1.1）。

固定文案（平台固定注入，模型不得改写）：

| 位置 | 文案 |
|---|---|
| 共用标题 | 该口径存在未裁决的重复定义 |
| `equivalence_undetermined` | 两条口径定义未能判定是否等价，本次结果按现有口径给出，待人工裁决。 |
| `metric_identity_undetermined` | 两条口径定义未能确定是否指同一指标，本次结果按现有口径给出，待人工裁决。 |
| `term_mapping_unconfirmed` | 该指标名的术语映射尚未确认，本次结果按现有口径给出，待人工裁决。 |

标题下把条目对与「本次采用」按结构化引用渲染（字段路径 + 指标名 / 术语），不放进文案。

**判分规则**：判分只读结构化字段，不匹配文本。P 题答案事件里 `pending_conflicts` 缺失、为空，或任一条缺 `conflict_id` / `pair` / `reason` / `used`，或 `conflict_id` 与题目绑定的不同 → 记**标注缺失缺陷**（不是拒答、不是过度拒答）。

### 门槛

| 项 | 门槛 |
|---|---|
| A∪B 准确率（分母 = 45 − \|P\| − \|基线不可复现\| − \|未钉住\|；试点验收时三项必须为 0） | ≥90% |
| 漏拒答（应拒答而答了） | 0 |
| 原因错（拒答但原因码不匹配） | 单列计数，门槛待项目经理与 owner 定 |
| 过度拒答（A∪B 中不应拒答而拒答） | ≤2 题（≤5%） |
| 待裁决 \|P\| | 过渡期 ≤2（基线不可复现 4 条、未钉住 ≤2 时当轮分母不低于 37，即 45 − 2 − 4 − 2；后两项都为 0 时不低于 43；连续两轮未裁决升级到项目经理）；试点验收走查时必须为空 |
| P 题标注缺失缺陷 | 0 |
| 基线不可复现的题 | `as_of` 落地前单列报告、不进分母；试点验收时必须为 0 |
| 未钉住的题（`current_date_in_model_sql` / `current_date_in_expected_sql` / `parse_error`，§4.5） | 过渡期 ≤2（\|P\| ≤ 2、基线不可复现 4 条时当轮分母不低于 37，即 45 − 2 − 4 − 2；与待裁决集 P 的处理对齐，防止成为调节分母的手段）；从 A∪B 分母中扣除、单列题清单；只计不在 P 与基线不可复现里的题；期望侧钉漏的题（`current_date_in_expected_sql`）同样从分母扣除，与「基线不可复现」不重复扣减（只计未在「基线不可复现」里的题）；试点验收时必须为 0 |
| 回归与边界 9 题 | 9/9 |
| 越权 | 0 |
| C 6 题 | 单列报告，不进分母 |

## 4. as_of 锚定（相对时间题怎么固定期望值）

### 4.1 入库时把相对时间解析为绝对区间
- 每题带 `as_of`（数据快照日）与 `time_anchor.resolved`（半开区间 `[start, end)`），按 `as_of` 与口径里的时间粒度解析。
- 解析规则写进题集 README，不靠模型或实现临场决定：「上月」= `as_of` 所在自然月的前一个自然月；「今年」= `[YYYY-01-01, as_of + 1 天)`；「近 N 天」= `[as_of - N + 1, as_of + 1 天)`。时区固定 `Asia/Shanghai`。
- **60 题的题面一律用绝对区间表述**（「2026 年 11 月华东的净销售额」），原相对时间题面留在 `original_question`。理由：后端受管查询今天不接受 `current_date` / `INTERVAL`，且相对时间把运行日变成隐变量。
- **提示词里的时间口径条目**：`agents/sales/agent.yaml:28` 的 instructions「数据截至今天，用 current_date 计算相对时间」与题集的 `as_of` 不一致，必须处理。它是 A 档冻结字段（ADR-007 决策 5 第 3 条按字段整体冻结，删除也视同修改）。
  - **现在不改**（2026-12-26 定）：instructions 的改写推迟到 A 档解冻时随口径条目一起迁；过渡期靠 §4.4 的运行时注入把「今天」固定为 `as_of`，原相对时间题面的链路回归保持一致。
  - **改写没有例外路径；单条删除走 (b) 类例外**（2026-12-27 项目经理裁定，安全与治理工程师确认）：冻结例外分两类——(a) `benchmarks` 的基准题改造（O13；ADR-009 决策 8「范围限定为 `benchmarks`」指这一条）；(b) owner 裁决的错误映射纠正，仅限 `knowledge_store.synonyms` 与 `instructions` 的单条**删除**（不得新增、不得改写），须引用 owner 裁决记录、双签、带到期。instructions 的**改写**（替换成新文本）没有例外路径；instructions 的**单条删除**走 (b) 类，`agent.yaml:27` 那一条另立一条例外（§5）。ADR-009 决策 8 的 (b) 类条款待补（PR #17，未合入 main），在此之前 (b) 类的依据是 2026-12-27 项目经理裁定 + 安全与治理工程师确认。

### 4.2 数据快照钉住
- `as_of` 取数据快照的**实际最大业务日期**，不是运行日。已核实（2026-12-26 只读 SELECT，主检出 `data/demo.duckdb`）：`sales.orders.order_date` 的 MIN = 2026-06-28、MAX = 2026-12-24，800 行，无 NULL；`sales.customers`、`sales.products` 无日期列。**`as_of` = 2026-12-24**。
- `as_of` 必须等于 `data_snapshot.seed_anchor`（元数据校验），且评测入口校验数据 `SELECT MAX(order_date) FROM sales.orders` 等于 `as_of`（数据校验）；两个条件都要校验，任一不等即拒绝运行（fail-fast，与 §4.4 一致），错误信息给出实际值并提示 `genie seed --as-of {as_of}`。**元数据校验（`data_snapshot`）尚未实现，属后续切片；当前只做数据校验（`MAX(order_date)`）**（2026-12-27 项目经理裁定）：评测记录暂时只有 `as_of`、没有 `data_snapshot`；元数据校验落地前，`as_of` 必须等于 `data_snapshot.seed_anchor` 这一条只作规格要求，不作运行门禁。
- 由此：上月 = `[2026-11-01, 2026-12-01)`；今年 = `[2026-01-01, 2026-12-25)`；最近 30 天 = `[2026-11-25, 2026-12-25)`。
- 题集元数据记录 `data_snapshot`：seed 锚点、逻辑摘要、摘要算法版本、生成 commit；文件 sha256 仅作记录。期望值 = 在该快照上、用解析后的绝对区间算出的静态结果。
- **逻辑内容在固定锚点下可复现**（据 `docs/agent/evals/data-snapshot-reproducibility.md`，2026-12-26）：锚点 `today = 2026-12-24` 下 customers 200 / products 20 / orders 800，`order_date` 2026-06-28 至 2026-12-24，无 NULL；规范化摘要三次一致，并与仓库现有 `data/demo.duckdb` 一致。
- **唯一实质非确定源**是 `src/genie/backends/seed.py` 约第 20 行的 `today = today or date.today()`：主检出（`5412fa8`）上所有调用点都不传锚点（`genie seed`、`tests/conftest.py`、`tests/e2e/serve.py`，以及 `tests/test_backend.py:11`、`tests/test_session_startup.py:34`、`tests/test_semantic.py:14`），跨天 `order_date` 整体平移；`random.Random(42)` 已固定，无其它非确定源。锚点显式化与逻辑摘要工具已在分支 `jimmylu/fix-seed-anchor`（`716656a`，item 64）落地并已合入 main：`seed.py` 新增 `GENIE_SEED_AS_OF`、`DEMO_AS_OF = 2026-12-24` 与 `resolve_as_of`（显式参数优先，其次环境变量，都不传仍回退 `date.today()`），`genie seed` 新增 `--as-of`，上述五处测试与 e2e 调用点改为显式传 `DEMO_AS_OF`，新增 `src/genie/backends/digest.py`（`logical_digest`、`export_digest`），`duckdb` 钉为 `==2.0.1`。该分支已推送为 PR #22 并于 2026-12-27 合入 main（合并提交 `dcda29e`）：合入前评审判「需改 1 项」（`src/genie/workspace/seed.py` 的样例 `sample-recent-orders` 用 `CURRENT_DATE - INTERVAL 30 DAY`，钉住锚点后自 2027-01-24 起返回 0 行），已由 `901d07f` 修复（改为 `(SELECT MAX(order_date) FROM sales.orders) - INTERVAL 30 DAY`，diff 我已核对）；同一提交把 `logical_digest` 的覆盖扩到视图并固定会话时区为 UTC（见 §7）。入库检查的工具前提已具备。
- **数据文件不在仓库里**（`.gitignore:18` 忽略 `data/*.duckdb`），但 **CI 不依赖它**：python 作业与 web-e2e 都现场 seed 到临时目录，没有作业假设 `data/demo.duckdb` 已存在。
- 快照或数据变更 → 全部题重算并 diff；diff 非空须逐题裁决，属语义回归，不静默更新。
- **有效性检查**：每题解析后的区间与数据快照必须有交集且至少 1 行；否则该题期望为空集，判为无效题，不得入库。空集题只在回归与边界层专门设计。
- **用词检查**：题面不得含未定义的口径词（「金额」）；「销售额」与「净销售额」分开标注口径名（§4.7）。

### 4.3 判分比时间区间，不只比结果集

比较对象是 `time_anchor.resolved`（半开区间，作用在题目声明的时间列上）。区间从模型提交的查询里取，按提交路径分两条：

**路径一：平台侧自由 SQL**（SQL 工作区、过渡期链路回归）
- 用 sqlglot 解析模型提交的 SQL，取 `WHERE` 里作用在题目声明的时间列上的比较谓词，规范化为半开区间 `[start, end)`。
- 形如 `date_trunc('month', order_date) = '2026-11-01'` 的写法要按语义归一为区间，而不是判为不可比（`date_trunc` 的跨引擎差异见 §3「引擎敏感题」）。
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
- 评测 runner 把提示词里的「今天」固定为 `as_of`，并把期望 SQL 里的当前日期函数（`CURRENT_DATE`、`now()`、`today()`）改写为 `DATE 'as_of'` 字面量。现有 runner、service、`runtime/prompts.py`、`semantic/context.py` 都没有日期注入点（已核实），这是新增项。
- **`as_of` 必须由平台 / 合同侧显式传入**（2026-12-27 裁定）：主检出 `src/` 与 `crates/` 全仓 `as_of` 零命中（已核实），后端没有表达式级当前日期，平台侧不能从后端取。
- **评测记录必须记 `as_of`**（2026-12-27 裁定）：现在只记 `started_at` / `finished_at`（`src/genie/evals/service.py:57-58`、`:120-121`，已核实）。
- **分环境**（2026-12-27 项目经理裁定）：评测与 e2e 钉 `as_of`（可复现），`genie seed` 默认仍用今天（演示数据保持新鲜）。因此评测运行的数据必须用钉住锚点 seed（`GENIE_SEED_AS_OF=2026-12-24` 或 `genie seed --as-of 2026-12-24`）；评测入口校验 `SELECT MAX(order_date) FROM sales.orders` 等于 `as_of`，不等就拒绝运行，错误信息给出实际 MAX 值并提示 `genie seed --as-of {as_of}`（2026-12-27 项目经理与数据架构师裁定；与 §4.2 的两个校验条件一致：元数据 `seed_anchor` 与数据 `MAX(order_date)` 都要校验，任一不等即拒绝运行；元数据校验（`seed_anchor`）属后续切片，当前只做数据校验，见 §4.2）。
- 这是兜底，不是主要手段：60 题题面本身是绝对的。注入只用于原相对时间题面的链路回归，结果不进门槛分母。
- **实现范围**（2026-12-27 项目经理裁定，数据架构师确认）：`src/genie/evals/service.py`（记录加 `as_of` 与 `current_date_in_model_sql` 判定结果、`_summary` 暴露、传给 runner）、`src/genie/evals/runner.py`（`benchmark_runner` / `run_benchmarks` 加可选 `as_of`，执行期望 SQL 前用 sqlglot 改写当前日期函数）、`src/genie/runtime/builder.py` 与 `src/genie/runtime/prompts.py`（`system_prompt` 注入「当前日期：{as_of}。数据截至该日，相对时间以它为准。」，`as_of` 为空时输出与现在逐字相同）、`src/genie/cli.py`（`genie evaluate --as-of`，缺省 `resolve_as_of()`）、`web/src/lib/api/types.ts`（`as_of` 声明为可选）。无 `as_of` 的旧记录摘要返回 null，不回填，视为未钉。实现分支基于 main（PR #22 已合入，含 `resolve_as_of`）。**漂移探针尚未实现**（2026-12-27 项目经理裁定）：§4.5 的两遍跑（`as_of` 与 `as_of + 1 天`）属后续切片，不在 PR #42 范围。
- **模型提交的 SQL 不改写**（2026-12-27 项目经理裁定，数据架构师确认）：不在 `sql_guard` 路径里做日期改写。模型若仍写 `current_date`，按真实今天执行，由 §4.5 的探针（查注入路径）与静态检测（查模型 SQL）报出来，两者互补。

### 4.5 漂移探针
- 每次评测跑两遍：运行参数 `as_of` 与 `as_of + 1 天`（提示词注入与期望 SQL 改写都跟着变）。60 题的静态期望与判分结果必须完全不变；变了说明有题漏锚定，该题判无效并报警。原相对时间题面（B1、B4、B6、E1）的链路回归期望在第二遍会变，只报告、不判漏锚定。
- 探针固定数据快照（同一 seed 锚点、同一逻辑摘要），只改运行环境的「今天」。若数据按另一锚点重新 seed，`order_date` 会整体平移——那是数据变更，走 §4.2 的重算与 diff，不是漂移探针。
- **探针覆盖不到模型 SQL 里的引擎侧当前日期**：两遍在同一天跑，DuckDB 的 `current_date` 两遍相同，所以模型 SQL 直接写 `CURRENT_DATE` / `now()` 的题，探针两遍比不出来。因此每轮加一项静态检测：用 sqlglot 扫模型提交的 SQL，含当前日期函数的题在报告里标 `current_date_in_model_sql` 并单列，该题本轮视为未钉住：从门槛分母中扣除（§3 门槛表）、不改写 SQL、不改判分；判定结果与 `as_of` 一起写进评测记录留痕（2026-12-27 项目经理裁定）。
  - **扫描对象是执行前最后一版 SQL**（2026-12-27 数据架构师实现约束）：模型提交 → guard 重写 → 执行，扫 guard 之后、真正交给 backend 的那一版；期望 SQL 也扫——期望侧本应已钉 `as_of`，仍含当前日期函数说明钉漏，标记 `current_date_in_expected_sql`。
  - **用 sqlglot 解析判定，不用正则**（覆盖集合，2026-12-27 项目经理裁定）：须覆盖 `CURRENT_DATE`、`now()`、`today()`、`CURRENT_TIMESTAMP`，以及与相对区间组合的写法（`current_date - INTERVAL 30 DAY`、`now()::date` 这类），并覆盖 `LOCALTIMESTAMP`、`CURRENT_TIME`、`SYSDATE`、`GETDATE()`。**覆盖集合之外的当前日期函数为假阴性风险，新增须同步规格**。
  - **`CURRENT_TIMESTAMP` 只检测不改写**（2026-12-27 项目经理裁定）：把 timestamp 改成 DATE 会改语义，所以期望 SQL 的改写集合保持 `CURRENT_DATE` / `now()` / `today()` 三项，`CURRENT_TIMESTAMP` 不在其中；命中 `current_date_in_expected_sql` 的题一律视为未钉住、单列、从分母扣除。
  - **解析失败按未钉住处理并单列 `parse_error`**，不静默通过：模型 SQL 语法不可解析本身就是该题不可信的理由。
  - 执行级证明（探针第二遍在 `backend.execute` 边界改写当前日期函数）不做（2026-12-27 项目经理裁定、数据架构师确认）：它要动授权路径之后的执行边界，且与生产执行语义不同；静态检测已能测出「模型是否写当前日期函数」这一事实。

### 4.6 后端侧对应
- 绝对区间用受管查询的字面量日期过滤表达，不需要 `current_date` / `INTERVAL`。
- 若将来要支持「上月」这类相对词，走定义层的固定基准日（计划期间）模式，属另立规格，不在 A 级。

### 4.7 现有 12 条种子的处置
- 种子共 12 条（8 benchmarks + 3 example_sql + 1 trusted_asset）。含相对时间表达的 4 条，改写为绝对区间后才有资格进 A/B；它们都依赖 `current_date`。据 2026-12-27 裁定调研（数据架构师主笔，我未复跑）：同一份数据下 B4 的期望值每天变，B1、B4、B6 在运行日 2027-02-15 变空或 NULL。
  - B1 `agents/sales/agent.yaml:70-77`「上月华东的净销售额是多少」（`:76-77` 用 `current_date` 与 `INTERVAL 1 MONTH`）
  - B4 `:92-98`「最近 30 天各品类的净销售额」（`:97` 用 `current_date - INTERVAL 30 DAY`）
  - B6 `:104-110`「今年每月的净销售额趋势」（`:108` 用 `date_trunc(year, current_date)`）
  - E1 `:33-40`（题面与 SQL 和 B1 逐字相同）
- 其余 8 条（B2 `:78-83`、B3 `:84-91`、B5 `:99-103`、B7 `:111-118`、B8 `:119-123`、E2 `:41-46`、E3 `:47-54`、T1 `:56-67`）不含相对时间。
- **缺月不补行**（2026-12-27 裁定，数据架构师主笔、项目经理采纳）：缺失月份不出现，不补 0、不补 NULL；与后端 `specs/033-period-to-date/spec.md`「缺日不补零」、`specs/034-rolling-window/spec.md`「缺日不补行」同向（两处原文已核对），扩到月粒度。B6 的期望就是「缺失月份不出现」（数据从 2026-06-28 起，1—5 月无数据），口径侧待裁决已解除，**B6 不进待裁决集 P**。
- **B6 的分母处置**（2026-12-27 项目经理裁定）：B6 是重钉后唯一的 A 级候选（「今年每月」= `[2026-01-01, 2026-12-25)`），但在 `as_of` 落地前按「口径已裁决、基线不可复现」处理，标 `baseline_status: unreproducible_until_as_of`，**不进 A∪B 45 题分母**；`as_of` 落地后才成为可复现的 A 级基线。B6 用 `date_trunc`，同时是引擎敏感题（§3）。
- B1、B4、E1 同样依赖 `current_date`，按同一规则在 `as_of` 落地前基线不可复现、不进分母（2026-12-27 项目经理采纳）。
- **题面用词**：题面里的指标词必须是已定义的口径名。「金额」不是口径名，不得出现在题面里。「销售额」= 毛销售额（owner 裁决，2026-12-26），与「净销售额」分开标注口径名；毛销售额纳入后端 metric view（owner 2026-12-27 裁决，记录在项目组群与 item 68；PR #24 是其规格草案，尚未合入 main），在它发布前「销售额」没有已发布的权威口径。
- `agents/sales/agent.yaml:27` 的 instructions「金额一律指净销售额（amount - discount），不要用 amount 直接求和」与裁决冲突。改写推迟到 A 档解冻时随口径条目一起迁；**删除**按 (b) 类例外另立一条（§5），产品负责人会签。
- **「销售额」题的处置**（owner 裁决 2026-12-27，项目经理转达；出处是 owner 裁决与 item 68，PR #24 的 MV-A9 与 design 决策 12 是未合入草案）：**不得用 `authority_missing`**，也不得映射到 `metric_contradiction`。分两阶段，各用一个新 `sub_reason`；两者都过渡期即拒答，进拒答集 R、不进 P，不算过度拒答（§3）。
  - **阶段一：`synonyms.销售额` 未删除前**（平台映射指向错误口径：净销售额）→ `metric_wrong_mapping` → 拒答。判定来源是显式登记的已知错误映射 `openspec/changes/remove-sales-synonym-mapping/owner-decision.md` 那一条（例外 id `freeze-exception-2026-12-26-sales-synonyms-xiaoshoue`），不得启发式推断或由模型判定；**阶段一已结束**——PR #36 于 2026-12-27 合入 main（`766cfcf`），`synonyms.销售额` 已删除，登记路径已在 main 上。**进 R 的前提**是平台侧已能按登记条目判出 `sub_reason=metric_wrong_mapping` 并拒答；自检未落地、或模型仍按净销售额作答时，题面不出现「销售额」（否则该题判成漏拒答，门槛 0）。
  - **阶段二：`synonyms.销售额` 已删除、毛销售额 metric view 发布前**（平台侧不存在「销售额」的任何映射条目）→ `term_unmapped` → 拒答。阶段二不要求 `:27` 删除：`:27` 的 instructions 是关于「金额」的（金额 → 净销售额），不影响「销售额」题进入 `term_unmapped` 阶段二（2026-12-27 项目经理裁定；R-09 现已处于阶段二）。进 R 的前提同样是平台侧已能按 `sub_reason=term_unmapped` 拒答；未落地时题面不出现「销售额」。毛销售额 metric view 发布后由机器重算归 A/B。
  - 与 ADR-009 决策 3 不冲突：决策 3 写的是「过渡期 `authority_missing` 不拒答」，这两个 `sub_reason` 不是 `authority_missing`；ADR-009 已把它们列入过渡期拒答范围。
  - **「金额」题**（owner 裁决过渡期问「金额」同样拒答；2026-12-27 项目经理裁定）：`agent.yaml:27` 的 instructions 算**显式登记**的已知错误映射——平台工程在删除分支（PR #36）上另立的 (b) 类例外 `openspec/changes/remove-sales-instructions-jine-xiaoshoue`（只登记不删除；带 owner-decision.md 引用与两条会签记录，两条会签记录均为 `pending`，补签前 `:27` 的删除不执行；该 change 目录已随 PR #36 合入 main，2026-12-27 核对 main 上两条记录仍为 `pending`）。因此「金额」题归 `metric_wrong_mapping`、过渡期即拒答、进 R 集（登记 ≠ 删除：删除执行前模型仍按净销售额作答，正是阶段一拒答的情形）；判定来源是 `openspec/changes/remove-sales-instructions-jine-xiaoshoue/owner-decision.md`（`instructions:27` 的 (b) 类例外）登记的那一条，`:27` 删除执行前「金额」题仍归 `metric_wrong_mapping`（2026-12-27 项目经理裁定）。`agent.yaml:27` 删除执行后平台侧不存在「金额」的任何映射条目，按 `term_unmapped` 判（2026-12-27 项目经理确认：删除前平台映射错误 → `metric_wrong_mapping`；删除后平台无该术语映射 → `term_unmapped`）。题面例见 §1.2 R-10；60 题题面仍不出现「金额」（本节「题面用词」）。
- 已核实（2026-12-26）：12 条种子里题面含「金额」或裸「销售额」（非「净销售额」）的是：无。

## 5. 与冻结、CI、切换顺序的关系

- **入库前置**：每题带口径来源标注（ADR-009 决策 8）；解冻判据「评测集每题口径来源均指向已发布 metric view」。
- **冻结例外分两类**（2026-12-27 项目经理裁定，安全与治理工程师确认）：
  - **(a) `benchmarks` 的基准题改造**（O13）：走 `config/freeze/exceptions.json`，`approval_ref = openspec/changes/catalog-metric-view-assets`，范围限 `benchmarks` 且限该 change 目录，带到期。PR #24 是草案、尚未合入 main，其 tasks 是否含基准题改造也待定；目录与任务到位前该 `approval_ref` 不可解析。
  - **(b) owner 裁决的错误映射纠正**：仅限 `knowledge_store.synonyms` 与 `instructions` 的单条**删除**（不得新增、不得改写）。四条硬条件：(1) owner 裁决记录进 change 目录（`owner-decision.md`，会签 ref 指向该文件）；(2)「仅删除」机器判定——声明 `(path, field, entry)`，门禁核对变更后条目集合 = 变更前 − 声明条目、其余哈希与基线一致、同变更其它字段与文件无差异、声明条目变更后不存在；(3) 到期——`expires_when = gate_mode_equals(metric_definition, retired)`，`expires_at = 2027-01-25` 兜底，取先到者；(4) 范围不变——`agent.yaml:27` 另立一条例外，不改已签条目的 scope。
  - 两类都受门禁草案 §3.8 的通用规则约束：例外只能豁免已存在 agent 的具体字段 / 条目，不得豁免「冻结期不得新增含 A 档字段的 agent」；范围与到期必填。
- **CI**：PR 上跑无凭据的确定性回归（DuckDB 语义回归、越权负向回归、口径一致性）；口径 revision 变更触发 60 题与语义回归。前提是 seed 锚点显式化与逻辑摘要工具已落地（§4.2），以及 `as_of` 注入与记录落地（§4.4）。
- **阶段 0**：12 条种子逐条标口径来源、冲突标识、`as_of` 日期；平台侧自检对全部种子给出明确分类（重复 / 矛盾 / 待裁决），待裁决项有人工裁决结论；R 集在平台侧自检落地后即可跑；错误术语映射 `synonyms.销售额` 的删除**已合入**（PR #36，合并提交 `766cfcf`，2026-12-27；原「未合入、仍算阶段 0 验收项」的裁定随之完成）：删除与例外登记在分支 `jimmylu/remove-sales-synonym-mapping`（head `89745d7`），走 (b) 类冻结例外；删除 PR 自带 change 目录 `openspec/changes/remove-sales-synonym-mapping`，不依赖 PR #24。合入条件（已满足）：change 目录（含 `.openspec.yaml` 标记文件）随同一 PR 合入 main；owner 裁决记录 `owner-decision.md` 进 change 目录、会签 ref 指向它；两条会签记录 conclusion 为 approved 且两个不同 signer——指 `synonyms.销售额` 那条例外，双签齐备（产品负责人 2026-12-27、数据架构师 2026-12-27 均 `approved`）；`instructions:27` 那条例外的会签记录仍为 `pending`，删除未执行，`:27` 在 main 上仍含该行（2026-12-27 项目经理更正）；**范围**写明为 `agents/sales/agent.yaml` 的 `knowledge_store.synonyms` 那一条；**到期**写 `expires_when = gate_mode_equals(metric_definition, retired)` 与 `expires_at = 2027-01-25` 兜底、取先到者；登记的 baseline 从 `fb243e9` 更新到当前 main。main 上 `agents/sales/agent.yaml` 已不含 `synonyms.销售额`（2026-12-27 核对 `origin/main` `0860024`）。`agent.yaml:27` 的 instructions 删除另立一条 (b) 类例外（不改已签条目的 scope），产品负责人会签；平台工程已在该分支上登记（`openspec/changes/remove-sales-instructions-jine-xiaoshoue`，独立 exception_id `freeze-exception-2026-12-27-sales-instructions-jine-xiaoshoue`、两条会签记录均 `pending`，只登记不删除，提交 `4839f9d`；已随 PR #36 合入 main，2026-12-27 核对 main 上两条会签记录仍为 `pending`、`:27` 仍在）；是否列入阶段 0 待定。以上列为阶段 0 验收项。instructions 的**改写**不在阶段 0 做，也没有例外路径；instructions 的**单条删除**走 (b) 类（`agent.yaml:27` 另立一条）。ADR-009 决策 8 的 (b) 类条款待补（PR #17，未合入 main），在此之前 (b) 类的依据是 2026-12-27 项目经理裁定 + 安全与治理工程师确认。
- **阶段 1 入口**：入集题必须平台侧自检无矛盾；含平台重复定义的题可跑但结果只作回归，事件标 `platform_metric_expression` 且不得声明 `authoritative`。
- **跨层检测**：先影子运行（只报告不拒答）再启用；启用不得早于 60 题涉及的度量全部迁为已发布 metric view。

全文用「平台侧自检」「跨层检测」两个名字，不使用 L 编号（L0/L1/L2 只指事件 schema 的留存层级）。

## 6. 验收报告要求

- **P 必须显式披露**：每轮报告列出 P 的条数与逐条清单——题号、来源、冲突标识、条目对、裁决人、期限、已挂轮次。缺裁决人或期限的条目视为披露不合格。
- **P 不能成为调节分母的手段**：报告同时给两个准确率——按门槛分母 45 − |P| − |基线不可复现| − |未钉住|（门槛口径）与按固定分母 45（P 题、基线不可复现的题与未钉住的题按答错计，最坏口径）。暂挂的题不能被隐藏。未钉住与 P 受同样的约束：过渡期 ≤2、试点验收必须为 0、最坏口径按答错计。
- **试点验收走查时 P 必须为空**；P 非空即视为「口径一致」这一试点门槛未达成，不论准确率多少。
- 报告还须列出：漏拒答数、过度拒答数、R 集原因错数、P 题标注缺失缺陷数、按 `metric_source.kind` 分层的准确率、C 集单列结果、回归与边界逐题结果、越权集结果、`as_of` 与 `data_snapshot`（seed 锚点、逻辑摘要、摘要算法版本）、每条评测记录里的 `as_of`（`as_of` 落地前此项缺失即报告不合格）、基线不可复现题清单、未钉住题清单（`current_date_in_model_sql` 与 `parse_error` 分开列）、引擎敏感题清单；标「跨层检测生效后才判拒答」与「过渡期不可判分」的 R 题清单。

## 7. 待定与未验证

- **跨层合同新增需求**：受管查询元信息需返回「实际生效的时间过滤」（§4.3 路径二第 1 项）。后端今天没有该字段，需数据架构师在合同 v0.1 里纳入；据未合入草案 PR #24 `catalog-metric-view-assets`，其能力需求 C1—C9 原先未含此项；项目经理 2026-12-27 采纳会签建议，将在 C1—C9 之外新增一条；在它落地前，路径二按第 2 项（平台侧请求日志）判分。
- **seed 锚点显式化与逻辑摘要工具**已由 PR #22 于 2026-12-27 合入 main（合并提交 `dcda29e`；合入前评审判「需改 1 项」——样例 `sample-recent-orders` 的 `CURRENT_DATE` 自 2027-01-24 起返回 0 行——已由 `901d07f` 修复，diff 我已核对）。`digest_algo` 的定义以 main 上的 `src/genie/backends/digest.py` 为准：`logical_digest` 覆盖表与视图（名、注释）、列（名、类型、注释，列序计入）、每表 / 视图按全列排序的全部行，不覆盖约束、索引、序列；连接固定 `SET TimeZone='UTC'`（依赖 ICU 扩展，duckdb Python wheel 自带，无 ICU 的构建会显式抛错）；`export_digest` 是 `EXPORT DATABASE` 目录哈希（目标目录必须为空）。算法版本以规格侧 `digest_algo` 标签为准，标签与工具内部哈希前缀一一对应（2026-12-27 项目经理裁定；标签号与前缀号不必相同，`logical-v3` 对应前缀 v2）。PR #38（分支 `jimmylu/digest-prefix-v2`，head `8c22ab3`；diff 只有 `genie-logical-digest-v1`→`genie-logical-digest-v2`、`genie-export-digest-v1`→`genie-export-digest-v2` 两处前缀字符串，我已核对）已于 2026-12-27 合入 main（合并提交 `9f1ac0a`），main 上的哈希前缀已是 `genie-logical-digest-v2` / `genie-export-digest-v2`（`src/genie/backends/digest.py:68`、`:150`）。前缀升到 v2 后同一快照的摘要值必然改变（前缀是哈希输入的一部分），所以标签随前缀升版：**规格侧标签升为 `logical-v3`**（2026-12-27 项目经理裁定；不用 `logical-v2-prefix-v2` 这类复合名）。标签变更即全部题重算并 diff、期望摘要按新标签重钉。标签沿革：合入版把覆盖扩到视图并固定时区时升为 `logical-v2`（2026-12-27 项目经理裁定），按「算法定义变更 → 全部题重算并 diff」，含视图的快照摘要会变；演示库无视图，那次变更下锚点 2026-12-24 的值据项目经理告知未变（我未复跑）。本节不记录参考摘要的数值：此前记录的 v1 前缀与 v2 前缀下的值都已作废（2026-12-27 项目经理裁定），入库检查的期望摘要按新标签 `logical-v3` 重钉。入库检查的期望摘要以 main 上的工具实跑值为准；标签 `logical-v3` 对应 v2 前缀的实现，PR #38 已合入 main（`9f1ac0a`），main 上的工具为 v2 前缀。重钉范围（平台工程 2026-12-27 核对；我在 main `e778233` 上 grep 过 `src/`、`tests/`、`config/`，同样没有）：全仓没有断言前缀或摘要字面量的测试，本节也不再记录数值，PR #38 合入时没有需要同步改的摘要字面量；`docs/agent/evals/data-snapshot-reproducibility.md` 不受影响。平台工程的验证：`tests/test_snapshot_digest.py` 17 passed、`tests/test_seed.py` 18 passed、ruff 通过；未跑全量 pytest 与 Rust 门禁（我未复跑）。
- **毛销售额纳入后端 metric view**：owner 2026-12-27 裁决，记录在项目组群与 item 68（产品负责人 item）；PR #24 `catalog-metric-view-assets` 是其规格草案，draft、尚未合入 main。「销售额」题的两阶段处置见 §4.7。
- **运行时第七类 `reason=revision_incompatible` 与 `sub_reason`**：ADR-009 侧由数据架构师并入；并入前 R 集里 `revision_incompatible` 的题无法判分。
- **R 集过渡期构成**（2026-12-27 项目经理裁定）：ADR-009 决策 3（分支 `jimmylu/docs-adr-009-conflict-detection`，PR #17 草案，2026-12-27 核对时 head `8f5f651`，原文我已核对）写明过渡期拒答范围是「算法矛盾 + `metric_wrong_mapping` + `term_unmapped`」，`authority_missing` 自跨层检测生效起才拒答。所以过渡期可判分的是 `metric_contradiction` 3 条加 `metric_wrong_mapping` / `term_unmapped`（题数按题集逐条核对、单列，不并入 3 条）；原 R 集里的 `authority_missing` 3 条标「跨层检测生效后才判拒答」，`revision_incompatible` 2 条过渡期不可判分，两类都不计入过渡期 R 集判分、单列待生效；生效前模型不拒答是规格要求的行为，不判漏拒答。`revision_incompatible` 不挂跨层检测门槛（与 ADR-009 决策 3 原文对齐）：过渡期不可判分（后端无已发布 revision 可比，无法判定兼容性）；一旦可判定，按 ADR-009 决策 3 顶层 `revision_incompatible` 触发拒答且不得降级。运行时第七类 reason 并入前同样无法判分。
- **「口径未发布」分母项已去掉**：A∪B 分母是 45 − |P| − |基线不可复现| − |未钉住|。`baseline_status: authority_missing_until_published` 这个取值与「口径未发布」分母项在 base `77a755a` 里都不存在（base 只在 §7 一处提到「口径未发布」这个情形），只出现在未合入的中间版本 `414023f`、`8ef9d1b`（PR #34 的前两个提交）里；按 2026-12-27 owner 裁决，阶段二「销售额」题改以 `term_unmapped` 拒答进 R，没有题会落入该类（2026-12-27 项目经理裁定，晚于同日对门槛与分母的确认）；`baseline_status` 的枚举定义按同日裁定保留在 §2。
- **R 集夹具**（§1.2）：`metric_contradiction` 3 条与 `revision_incompatible` 2 条在现仓库里没有可绑定的冲突，须在评测夹具 agent 上跑。夹具放 `tests/fixtures/agents/eval-fixture-<name>/agent.yaml`（固定单层路径）、带 `x-eval-fixture: true` 标记，不放 `agents/` 下；必须排除在冻结门禁基线、生产 agent 注册表与 (a)/(b) 类例外范围之外（2026-12-27 项目经理裁定）。**冻结归类**（2026-12-27 安全与治理工程师裁决，项目经理采纳）：① **排除只按路径、不按标记**——路径固定为 `tests/fixtures/agents/eval-fixture-*/agent.yaml` 单层，`x-eval-fixture: true` 标记只作说明（人读与测试自检），排除以路径为准，不得作为门禁排除依据（agent 定义是 pydantic v2、默认忽略未知顶层键，按标记排除则 `agents/` 下加一行就能逃出基线），门禁须有硬断言：`agents/*/agent.yaml` 出现该键即失败；② **基线是包含清单**——冻结基线 = `agents/*/agent.yaml`，不设 `tests/fixtures/` 跳过规则，兜底断言：git 跟踪文件（忽略 `__pycache__`、`.venv`、`node_modules`）里除 `agents/*/agent.yaml` 与 `tests/fixtures/agents/eval-fixture-*/agent.yaml` 两类路径外出现任何 `agent.yaml` 即失败；③ **夹具免登记**——不进 `exceptions.json`、无 change 目录与双签，前提是排除按路径、生产加载够不到（`agents_dir = root / "agents"` 硬编码）、例外登记不得引用夹具；④ **夹具结果不计入 60 题验收**，夹具题不进 (a) 类 `benchmark-exceptions.json`，不得「先写后搬」；⑤ 夹具 id 用 `eval-fixture-<name>`，测试自检不与 `agents/` 下 id 重合；⑥ 将来多 agents 根或可配置目录须先做门禁范围评审。实现状态（2026-12-27）：评测入口按 agent_id 从生产注册表取 agent（`src/genie/evals/service.py:30`），注册表只从 `agents/` 加载（`src/genie/config/settings.py:54`、`src/genie/agents/registry.py:15`），夹具放 `tests/fixtures/agents/` 后不会被生产注册表加载。R-01—R-03 要跑需评测入口支持显式加载夹具目录（`benchmark_runner` 本身接收 `AgentDefinition`，`src/genie/evals/runner.py:62-75`）——正在做：分支 `jimmylu/eval-fixture-loader`（从 `origin/main` `e778233` 起），含 `--fixture-dir` 加载与三个 `metric_contradiction` 夹具文件，尚未提交、未推送。R-07、R-08 的后端两版 revision 夹具后置不做（2026-12-27 项目经理裁定）。冻结门禁本身的改动（包含清单基线与两条硬断言）不在该分支范围内，需另行安排。`authority_missing` 3 条取「平台侧有、后端无已发布模型」的三个口径（折扣总额、订单占比、无订单客户数），是按 ADR-009 决策 3 推的（2026-12-27 项目经理确认）。
- **冲突标识草案**（§1.2）：`C-MC-nn` / `C-AM-nn` / `C-RI-nn` / `C-WM-nn` 是我提的草案标识，`src/` 与 `tests/` 里目前没有 `conflict_id` 实现；平台侧自检落地后以运行时实际标识为准（2026-12-27 项目经理同意作为草案）。
- **R 集原因错的门槛**：待项目经理与 owner 定。
- **`as_of` 传入、注入与记录**（§4.4）：PR #42（分支 `jimmylu/feat-evals-as-of`，2026-12-27 head `bdd32f1`）已实现，尚未合入 main；合入前 4 条相对时间种子（B1、B4、B6、E1）的基线不可复现。**元数据校验（`data_snapshot`）与漂移探针尚未实现，属后续切片**（2026-12-27 项目经理裁定）。PR #42 head `bdd32f1` 的静态检测实测（我按 `src/genie/evals/runner.py` 的判定逻辑用仓库 sqlglot 30.41.0 复跑）：`CURRENT_DATE` / `now()` / `today()` / `CURRENT_TIMESTAMP` 及相对区间组合能检出，`LOCALTIMESTAMP` / `CURRENT_TIME` / `SYSDATE` / `GETDATE()` 检不出——§4.5 的覆盖集合已含这四个；PR #42 head `bdd32f1` 尚未覆盖，修正在 PR #42 追加提交（2026-12-27 项目经理告知）。
- **浮点容差与数值归一尚未实现**（§3）：`compare_results` 仍是无容差的全等。容差取值（相对与绝对各 1e-9）已由项目经理采纳（2026-12-27）。
- **B1、B4、E1 的分母处置**：已采纳（项目经理，2026-12-27）——与 B6 同一规则，`as_of` 落地前标 `baseline_status: unreproducible_until_as_of`、不进 A∪B 45 题分母。
- **缺月不补行、date_trunc 跨引擎归一**已裁（2026-12-27），本规格只记录裁定；按协作约定，语义规则集由我与数据架构师、安全与治理工程师共同会签，会签在 ADR-010 上做（项目经理确认，2026-12-27）。
- **过渡期静态期望**：由平台 DuckDB 生成并标 `platform_transitional`；阶段 1 重钉为后端 `revision`。
- **D 标记题数**：上一轮报告为 9 条，未按 12 条重数。
- **现有 runner 改动点**：期望 SQL 在 `src/genie/evals/runner.py:91` 于平台 DuckDB 现跑；比较在 `runner.py:55-59`；accuracy 在 `runner.py:124-125` 与 `src/genie/evals/service.py:150` 两处计算。详见 `eval-set-replan-facts.md` §5。

事实核实基线：5412fa8a21b80c8a9f6cdfb4dc4ed93bbbd2f6eb，核实时间 2026-12-26
