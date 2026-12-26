# 口径唯一性冻结门禁草案（平台侧过渡期）

> 用途：平台工程侧主笔的**规格草案**，供安全与治理工程师、项目经理、数据架构师会签。**只写文档**：不改代码、不改 workflow、不动任何外部状态。
> 基线：本工作区 `jimmylu/docs-spec-drafts-data` @ `5412fa8`（Merge PR #7）。
> 写法约定：**【事实】**＝本基线代码直接读到，给 `文件:行号`；**【推断】**＝由事实推出、未执行验证；**【待裁决】**＝需要人定；**【已裁决】**＝项目经理 2026-12-26 已定（见 §8.1）；**【已定（安全侧）】**＝安全与治理工程师 2026-12-26 已定（见 §8.2）；**【待会签】**＝仍待安全与治理工程师或数据架构师会签（见 §8.3）。
> 相关文档：`docs/decisions/007-process-and-mode-boundaries.md`（ADR-007 决策 4 过渡期条款 (a)、决策 5）、`docs/agent/security/authz-freeze-retire-draft.md`（授权冻结门禁 §5.5、退役判据 C0—C7）、`/tmp/platform-metricview-gate-report.md` 第 8 节第 5 项。
> 修订记录：2026-12-26 按**项目经理裁决**修订（裁决 7—10 与两条补充落到 §1.2、§1.4、§3.3、§3.4、§5、§8.1）。裁决 1—6 落在同批的 `docs/agent/specs/2026-12-26-cross-layer-event-schema-draft.md` §7.1。**仍待安全与治理工程师、数据架构师会签的项保留为待会签，见 §8.2、§8.3。**
> 修订记录（第二轮）：2026-12-26 吸收**安全与治理工程师对本文的要求**（门禁 mode 两条规则、不重复实现 SqlGuard 断言、基线只存哈希/只读/不从 workspace 加载、失败信息只打 key 与哈希、`approval_ref` 必须可解析、`config/freeze/exceptions.json` 与四类不允许例外、运行时 422 进审计），落到 §3.1、§3.2、§3.3、§3.5、§3.6、新增 §3.8、§6、§8.2。**仍待会签项见 §8.3。** 安全侧后续独立交付 `config/audit/event-vocabulary.json` 与 `config/freeze/authz-surface.json`，本文只引用、不代写内容。
> 修订记录（第三轮）：2026-12-26 按**项目经理第二轮 tier 裁决**修订（A + B 全部阻断、字段级默认 + `trusted_assets` 逐条判定、混合条目整条记 A + `semantic_parts`、tier 变更视为基线变更需双签），落到 §1.1、§1.2、新增 §1.5、§3.2、§3.3、§3.4、§3.6、§3.7、§3.8、新增 §8.4。**未改 `docs/PROJECT.md`**（该文件由项目经理派 worker 处理）。与安全侧一致处保持不变：`config/freeze/` 共用目录、基线只存哈希、`approval_ref` 必须可解析、`exceptions.json` 四类不允许例外、门禁 mode 两条规则。

---

## 0. 结论速览

| # | 结论 | 性质 |
|---|---|---|
| 1 | 同一「净销售额 = amount - discount」在 `agents/sales/agent.yaml` 的六类位置重复；`validate_agent` 只对后三类跑 SqlGuard，前三类无任何语义校验 | 事实 |
| 2 | 前三类（`synonyms`/`sql_expressions`/`instructions`）直接进提示词（`src/genie/semantic/context.py:61-67,89-90`），新增一条即改变生成 SQL 的语义 | 事实 |
| 3 | 冻结门禁的机器形态建议为「条目级基线快照 + 差异检查」：**新增与修改即失败，删除允许**；基线条目必须带审批引用，否则无法防止无声改基线 | 建议 |
| 4 | 基线与检查器必须落在 CI python 路径过滤内（`src/`、`tests/`、`agents/`、`config/` 四个前缀之一），否则纯文档/纯基线改动不会触发任何门禁 | 事实 + 约束 |
| 5 | 只做 git 侧基线不够：运行时经 Agent 构建器写 `agents/<id>/agent.yaml`（`src/genie/agents/store.py:97-104`）会绕过 git，必须在写路径加同一检查 | 事实 + 建议 |
| 6 | 退役判据必须可机器判定，且与安全侧授权冻结共用一个退役开关，避免出现「口径已解冻、授权仍冻结」的半冻结状态 | 建议 |
| 7 | 明确不做：不解析自然语言口径与 SQL 是否一致（属 ADR-007 决策 5 的冲突检测 ADR，归数据架构师） | 边界 |
| 8 | 已按项目经理 2026-12-26 裁决修订：C 档不阻断、P1 观察期判据、基线更新双签与 `approval_ref` 形式、A 档新增 agent 的阻断与例外、评测与冻结的关系；已裁决项见 §8.1 | 已裁决 |
| 9 | 已吸收安全与治理工程师 2026-12-26 对本文的要求：门禁 mode 改为两条规则、不重复实现 SqlGuard 断言（引用授权门禁 12 处白名单）、基线只存哈希且只读且不从 workspace 加载、失败信息只打 key 与哈希、`approval_ref` 必须可解析、例外登记 `config/freeze/exceptions.json`（带到期，四类不允许例外）、运行时 422 进审计；已定项见 §8.2 | 已定（安全侧） |
| 10 | 已按项目经理第二轮 tier 裁决修订：tier 只决定迁移义务与审批路径、**A + B 全部阻断**；字段级默认（A/B）与 `trusted_assets` 逐条判定（默认 B、含度量/聚合/派生口径/时间口径升 A）；混合条目整条记 A + `semantic_parts` 声明、门禁不解析 SQL 不自动拆、人工拆由数据架构师负责并双签；tier 变更视为基线变更需双签且在基线 diff 可见；已裁决项见 §8.4 | 已裁决 |

---

## 1. 冻结目标与边界

### 1.1 目标

过渡期内（ADR-007 决策 4 过渡期条款 (a)「冻结现状路径：不新增指标语义、不作为口径权威、仅服务本地演示」），平台侧：

1. **不得新增口径定义**：`knowledge_store.sql_expressions`、`knowledge_store.synonyms`、`instructions` 中的口径规则一律不得新增。
2. **只修 bug、不新增语义**：允许修复明显缺陷（错别字、失效引用、YAML 格式），不允许借修复之名新增或改写口径。
3. **不得放宽现有限制**：不放宽 `validate_agent` 的 SqlGuard 覆盖、不放宽只读校验、不放大 `max_rows`、不放宽策略与序列化约束。

**已裁决（项目经理，2026-12-26，第二轮 tier 裁决）**：**A + B 全部阻断**（新增=失败、修改=失败、删除=允许）；**tier 只决定迁移义务与审批路径，不决定门禁是否阻断**，冻结范围不因 tier 变化而放宽（tier 定义见 §1.2、§1.5）。

### 1.2 冻结范围与 tier（判据：是否决定数字怎么算）

**已裁决（项目经理，2026-12-26，第二轮 tier 裁决）**：tier 术语**以本草案为准**——**A 档＝指标语义**、**B 档＝示例与评测资产**、**C 档＝只记录**；判据是「**是否决定数字怎么算**」。

**tier 只决定迁移义务与审批路径，不决定门禁是否阻断**：**A + B 全部阻断**（新增=失败、修改=失败、删除=允许），**冻结范围不因 tier 变化而放宽**；C 档只记录。

| tier | 判据 | 字段级默认 | 阻断 |
|---|---|---|---|
| A（指标语义） | 条目**决定数字怎么算**：度量、聚合、派生口径、时间口径 | `knowledge_store.sql_expressions`、`knowledge_store.synonyms`、`instructions` **默认 A** | 阻断 |
| B（示例与评测资产） | 条目是示例或评测资产，本身不定义口径，但仍是口径表达 | `example_sql`、`benchmarks` **默认 B**；`trusted_assets` **逐条判定、默认 B**，**含度量/聚合/派生口径/时间口径的条目升 A** | 阻断 |
| C（只记录） | 说明性上下文与范围声明，不决定数字怎么算 | `tables`、`knowledge_store.joins`、`knowledge_store.column_values`、`name`、`description` | 不阻断、只记录（裁决 7） |

【事实】A 档三类字段当前**无任何语义校验**（`KnowledgeStore` 只是 `dict[str, str]` / `str`，`src/genie/agents/definition.py:23-28,57-66`），且直接进提示词（`src/genie/semantic/context.py:61-67,89-90`）；B 档三类已有 SqlGuard，但 SqlGuard 只管「只读 + 表范围」，不管口径，`trusted_assets` 更是可执行路径（`run_trusted_asset`）。

### 1.3 与 ADR-007 的关系

- 决策 4 过渡期条款 (a) 已经写了「冻结期内不得在平台侧新增指标定义、聚合口径或语义实现」——本门禁是该条款的**机器化**，不新增任何政策。
- 决策 5 写了「后端 metric view YAML 是口径的唯一权威；平台 knowledge store 只能补充说明性上下文」，并把冲突检测「另立 ADR」。本门禁**不触碰**冲突检测，只保证平台侧条目集合不再增长。

### 1.4 评测与冻结的关系

**已裁决（项目经理，2026-12-26，两条补充）**：

1. **冻结期内评测不得以平台侧 `sql_expressions` 作为口径依据。** 平台 knowledge store 在冻结期只是说明性上下文（ADR-007 决策 5）；评测题目、期望结果与准确率口径都不得引用或依赖 `knowledge_store.sql_expressions`。评测记录若涉及平台口径，必须标注「过渡期演示、非口径依据」。
2. **试点评测在 `metric-duckdb` 与身份透传落地后开始**（对应 §4 的 F1、F2）；在此之前不启动试点评测。
3. **冻结门禁不能替代试点验收**：门禁只保证平台侧口径条目集合不增长，不判定口径正确性、不判定结果语义；试点验收仍按既有评测与验收流程独立进行。

### 1.5 tier 声明、`semantic_parts` 与审批路径

**tier 声明（基线条目必填）**：

| 字段 | 要求 |
|---|---|
| `tier` | 必填，取值 `A` 或 `B`（C 档字段不进基线条目，只记录） |
| `tier_source` | 必填：`field-default`（字段级默认）、`per-entry`（`trusted_assets` 逐条判定）、`manual-split`（数据架构师人工拆）、`approved-change`（评审后变更） |
| `semantic_parts` | 混合条目必填，见下 |

**机器校验边界**：门禁**只校验 tier 声明存在且未被无声下调**（下调必须带可解析 `approval_ref` 并双签），**不校验语义正确性**——不解析 SQL、不判断条目是否真的决定数字怎么算。

**tier 变更视为基线变更**：需**产品负责人与数据架构师双签**，且**在基线 diff 中可见**（`tier` 与 `tier_source` 都是基线字段，改动即出现在 diff 里）。

**混合条目（一条里既有指标语义又有过滤/排序）**：

- **整条记 A 档**，`semantic_parts` **声明为主**（例如 `["select-list", "aggregate"]` 与 `["where", "order-by", "limit"]` 分列）。
- **门禁不解析 SQL、不做自动拆**。
- 允许**数据架构师在 SQL 可静态分离时人工拆**并**双签**（拆法：SELECT 列表/聚合 vs WHERE/ORDER BY/LIMIT）；**拆法由数据架构师负责**，本草案不定义拆分算法。
- 人工拆后 `tier_source: manual-split` + 可解析 `approval_ref`。

---

## 2. 现状事实（复核）

| 事实 | 依据 |
|---|---|
| 同一口径在六类位置重复：`synonyms`（`销售额: 净销售额，即 sales.orders.amount - sales.orders.discount`）、`sql_expressions`（`净销售额: SUM(sales.orders.amount - sales.orders.discount)`）、`instructions`（`金额一律指净销售额（amount - discount）`）、`example_sql`、`trusted_assets`、`benchmarks` | `agents/sales/agent.yaml:13,18,27`（前三类）；`:32-55`（`example_sql`）、`:56-68`（`trusted_assets`）、`:69-123`（`benchmarks`） |
| `validate_agent` 只对 `example_sql`、`benchmarks`、`trusted_assets` 跑 SqlGuard；`synonyms`/`sql_expressions`/`instructions` 不解析、不校验 | `src/genie/agents/definition.py:73-134`（`check()` 的三个循环） |
| 前三类直接进提示词：「业务词」「指标定义」「业务规则」三段 | `src/genie/semantic/context.py:61-67,89-90` |
| 定义可被运行时覆写：`AgentStore.create/update/_write` 写 `agents/<id>/agent.yaml`（原地覆写、原子替换），`AgentFiles.put` 用于撤销/恢复 | `src/genie/agents/store.py:66-104,118-127` |
| 构建器动作可改这些字段：`agent.update_definition`（`FIELDS` 含 `instructions` 与 `knowledge_store`）、`agent.set_knowledge`（`KNOWLEDGE` 含 `synonyms`/`sql_expressions`），先落草稿再 `agent.save` | `src/genie/actions/agents.py:30-35,87-90,217-224`；草稿在 `src/genie/agents/draft.py` |
| 默认 agents 目录就是仓库内 `agents/` | `src/genie/config/settings.py:54` |
| 平台侧唯一 Python 门禁是 `uv run ruff check .` + `uv run pytest`；CI 的 python 路径过滤只覆盖 `src/`、`tests/`、`agents/`、`config/`、`pyproject.toml`、`uv.lock`，`docs/` 与 `openspec/` 不在任何门禁内 | `.github/workflows/ci.yml:57-59`（见报告第 1.2 节） |
| 平台资产无版本：`AgentDefinition` 无 version，`AgentRegistry.put` 原地替换 | `src/genie/agents/definition.py:57-66`；`src/genie/agents/registry.py:28-31` |

---

## 3. 机器可判定的实现形态

### 3.1 落点（必须落在 python 路径过滤内）

| 组件 | 建议路径 | 理由 |
|---|---|---|
| 基线快照 | `config/freeze/metric-definitions.json` | `config/` 在 python 路径过滤内；`docs/`、`openspec/` 不在任何门禁内，放那里等于没有门禁。**安全侧要求**：基线**只存哈希**（key + `value_sha256`），不存口径明文 |
| 冻结例外登记 | `config/freeze/exceptions.json` | **安全侧要求**：例外带 `approval_ref` 与到期（`expires_at` / `expires_when`），过期即门禁失败，治理页可展示（§3.8） |
| 检查器 | `tests/test_metric_definition_freeze.py` | 随 `uv run pytest` 运行，无需改 workflow |
| 运行时写路径检查 | `src/genie/agents/`（`validate_agent` 或 `AgentStore` 写前） | 覆盖构建器与撤销/恢复路径（§3.5） |
| 门禁模式开关 | `config/freeze/gates.json` | 与安全侧授权冻结共用（§6） |

### 3.2 基线内容与规范化

基线按 **agent → 冻结字段 → 条目** 组织，条目是「可比较的最小单位」：

```json
{
  "schema": 1,
  "generated_from": "<git sha>",
  "agents": {
    "sales": {
      "knowledge_store.sql_expressions": {
        "净销售额": {
          "value_sha256": "<规范化后的 sha256>",
          "tier": "A",
          "tier_source": "field-default",
          "semantic_parts": null,
          "origin": "baseline-initial",
          "approval_ref": null
        }
      },
      "knowledge_store.synonyms": { "...": "同上（tier 默认 A）" },
      "instructions": { "lines": { "<行号无关的行内容 sha256>": { "tier": "A", "tier_source": "field-default", "origin": "baseline-initial", "approval_ref": null } } },
      "example_sql": { "<question sha256>": { "value_sha256": "<sql sha256>", "tier": "B", "tier_source": "field-default", "origin": "baseline-initial", "approval_ref": null } },
      "trusted_assets": {
        "top_customers": {
          "value_sha256": "<sql+params sha256>",
          "tier": "A",
          "tier_source": "per-entry",
          "semantic_parts": ["select-list", "aggregate"],
          "origin": "baseline-initial",
          "approval_ref": null
        }
      },
      "benchmarks": { "<question sha256>": { "value_sha256": "<expected_sql sha256>", "tier": "B", "tier_source": "field-default", "origin": "baseline-initial", "approval_ref": null } }
    }
  }
}
```

**tier 字段（第二轮 tier 裁决）**：`tier`（`A`/`B`）与 `tier_source` 是**基线条目必填**；`semantic_parts` 在混合条目上必填、声明为主（§1.5）。基线**只存哈希**（安全侧要求），因此 `tier`/`tier_source`/`semantic_parts` 是唯一可读的结构化元信息，评审时看它们与 key，不看原文。

**安全侧要求（2026-12-26）**：基线**只存哈希**（条目 key + `value_sha256`），**不存口径明文**；基线文件**对服务进程只读**；**不从 workspace 目录加载**（只能来自随代码发布的 `config/freeze/`，避免运行时目录被改写后绕过门禁）；失败信息**只打 key 与哈希**，不打口径原文（§3.6）。

**规范化规则（只做文本层面，不做语义解析）**：

- YAML 解析后取值（不比较原文件字节，因此纯格式改动不触发失败）。
- 字符串：去首尾空白、统一换行 `\n`；**不**改写标识符、字面量与大小写（改写会掩盖真实语义变化）。
- dict：按 key 排序后比较；list：保序比较（示例/基准的顺序影响提示词顺序）。
- `instructions`：按行拆成条目集合（新增一行 = 新增条目）。
- **不解析 SQL 语义**、不判断两条 SQL 是否等价（那是冲突检测 ADR 的范围）。

### 3.3 差异检查规则

| 情形 | 判定 | 理由 |
|---|---|---|
| 基线有条目、当前有同 key 且 `value_sha256` 相同 | 通过 | 未变 |
| 基线无、当前有（新增 key / 新增行 / 新增示例） | **失败** | 新增口径。**A + B 全部阻断**（第二轮 tier 裁决），tier 不改变是否阻断 |
| 基线有、当前有但 `value_sha256` 不同（修改） | **失败** | 可能是 bug 修复，也可能是改口径——机器不判断，交给评审（§3.4）。**A + B 全部阻断** |
| 基线有、当前无（删除） | 通过 | 删除是退役方向 |
| 当前 agent 不在基线里，且**含 A 档字段条目**（新 agent） | **失败** | **已裁决（裁决 10）**：冻结期不得新增含 A 档字段（`sql_expressions`/`synonyms`/`instructions`）的 agent |
| 当前 agent 不在基线里，且**只含 B 档条目** | **失败，需走基线变更审批** | **已裁决（裁决 10 + 第二轮 tier 裁决）**：不含 A 档的新增 agent 需**产品负责人批准**，且 B 档同样阻断；批准以可解析 `approval_ref` 落到基线条目并双签（§3.4），口头批准不接受 |
| 条目缺 `tier` 或 `tier_source` | **失败** | tier 声明必填（§1.5） |
| `tier` 相对字段级默认被**下调**（如 A → B）且无 `approval_ref` | **失败** | **第二轮 tier 裁决**：tier 变更视为基线变更，需双签且在基线 diff 可见；门禁只校验声明存在且未被无声下调，**不校验语义正确性** |
| `column_values` / `joins` / `tables` 变化 | 仅记录 | **已裁决（裁决 7）**：C 档不阻断，只记录 |

**「不得放宽」的附加断言**（与安全侧 `authz-freeze-retire-draft.md` §5.5 分工：那边管授权执行点，这边管口径）：

- **安全侧要求（2026-12-26）**：本门禁**不重复实现**「SqlGuard 调用点不得减少」与「`max_rows` 不得放大」——这两条**引用授权门禁**（`config/freeze/authz-surface.json`，安全侧交付）：SqlGuard 调用点集合**精确等于 12 处白名单，增减都失败**。本门禁只断言不与之冲突，不复制同一断言。
- 冻结字段不得新增写入入口（新增 `agent.*` 动作能改 `knowledge_store` / `instructions` 即失败）。

### 3.4 基线生成与更新（禁止无声改基线）

- **生成**：`uv run pytest tests/test_metric_definition_freeze.py --update-freeze-baseline`，把当前 `agents/*/agent.yaml` 写成基线，`origin` 默认 `baseline-initial`，并记录 `generated_from`（当前 HEAD sha）。
- **更新（新增或修改条目）**：必须显式带审批引用，例如 `--approve-ref ADR-008` 或 `--approve-ref openspec/changes/metric-freeze-exception`；生成的条目 `origin: "approved-change"` + `approval_ref` 非空。
- **已裁决（裁决 9）：双签与 `approval_ref` 形式**——基线更新由**产品负责人与数据架构师双签**（抄送安全与治理工程师）；`approval_ref` **必须是 ADR 编号或 openspec change 目录，不接受口头批准**。
- **机器判定「无声改基线」**（三条断言，缺一即失败）：
  1. 基线中每个 `origin != "baseline-initial"` 的条目必须有合法 `approval_ref`（`^ADR-\d{3}$` 或 `^openspec/changes/[a-z0-9-]+$`），且引用必须**可解析**（ADR 文件或 change 目录真实存在，不接受悬空引用）。
  2. 基线 `generated_from` 必须是当前 HEAD 的祖先（`git merge-base --is-ancestor`），防止基线来自未合并分支。
  3. 阶段 3 起（§5）`--update-freeze-baseline` **只允许删除**：出现新增/修改条目时命令直接失败，必须走人工评审 + 审批引用。
  4. **tier 变更视为基线变更**（第二轮 tier 裁决）：`tier` / `tier_source` 的改动必须带可解析 `approval_ref` 并由**产品负责人与数据架构师双签**，且在基线 diff 中可见；**无声下调 tier 即失败**。门禁**不校验语义正确性**（不解析 SQL）。
- **评审面**：基线文件的 diff 就是「本次新增/修改了哪些口径」的评审清单；**已裁决（裁决 9）**：评审人为**产品负责人与数据架构师双签**（抄送安全与治理工程师），在 PR 里只看这一个 diff；口头批准不接受。

### 3.5 运行时写入路径必须同样冻结

只做 git 侧基线会漏掉运行时写入：`agent.set_knowledge` / `agent.update_definition` 改草稿，`agent.save` 经 `AgentStore._write` 原地覆写 `agents/<id>/agent.yaml`（`src/genie/agents/store.py:97-104`），`AgentFiles.put` 在撤销/恢复时再写一次（`:118-127`）。部署目录里的 `agents/` 不一定在 git 管理下。

因此：**同一份基线必须随代码发布到运行时可读路径**，并在写路径（建议在 `validate_agent` 之后、`_write` 之前）执行同一套「当前条目 ⊆ 基线条目且值一致」检查，失败返回 `422 METRIC_DEFINITION_FROZEN`，错误体沿用平台统一错误体（`{"error": {"code", "message", "details"}}`，`details` 列出新增/修改的字段路径）。

**安全侧要求（2026-12-26）**：基线**对服务进程只读**，且**不从 workspace 目录加载**（只从随代码发布的 `config/freeze/` 读）；运行时 422 属拒绝类事件，必须进审计（事件 schema 草案 §4.3、安全要求 9）。

### 3.6 失败信息样例

```text
FAILED tests/test_metric_definition_freeze.py::test_no_new_metric_definitions
口径冻结门禁失败：平台侧新增或修改了 2 条口径定义（基线 config/freeze/metric-definitions.json @ 5412fa8）
  + agents/sales/agent.yaml  knowledge_store.sql_expressions["毛利率"]
      value_sha256 = 9f2c…（基线无此 key）                    [新增]
  ~ agents/sales/agent.yaml  instructions lines["<key>"]
      基线 value_sha256 = 41ab…
      当前 value_sha256 = c07d…                              [修改]
  ! agents/sales/agent.yaml  trusted_assets["top_customers"]  tier A → B（tier_source=field-default）
      缺可解析 approval_ref                                     [tier 无声下调]
过渡期内平台侧不得新增口径定义，也不得改写既有口径（ADR-007 决策 4 过渡期条款 (a)）。
处理方式：
  1) 删除新增/改回原值（推荐）；或
  2) 走评审后更新基线：uv run pytest tests/test_metric_definition_freeze.py \
       --update-freeze-baseline --approve-ref ADR-0XX
     并在 PR 中由产品负责人与数据架构师双签基线 diff。
不得通过直接编辑基线文件绕过（每条非初始条目必须带可解析的 approval_ref）。
```

**安全侧要求（2026-12-26）**：失败信息**只打 key 与哈希**，**不打口径原文**（口径文本属业务语义，且可能含敏感写法）；需要看原文时由有审计角色的人在 PR diff 或 `agent.yaml` 里看。

### 3.7 备选方案与不采用原因

| 备选 | 不采用原因 |
|---|---|
| 对 `agents/**/agent.yaml` 整文件取哈希 | 任何格式改动都会红，修 bug 也必须改基线，噪音大且会诱发「顺手改基线」 |
| 只在 CI 里 `git diff` 人工看 | 不是机器可判定；`docs/` 类改动不触发门禁的教训（报告第 8 节第 8 项）说明「靠人看」在路径过滤下会漏 |
| 只冻结 A 档、不冻 B 档 | 新增 `example_sql`/`trusted_assets` 同样是新增口径表达，且 `trusted_assets` 可执行；**第二轮 tier 裁决已定 A + B 全部阻断**，tier 只决定迁移义务与审批路径 |
| 用 SqlGuard 覆盖 `sql_expressions`/`synonyms` | SqlGuard 只判「单条只读 + 表范围」，判不了口径；且会与「不得放宽/不得收紧现有校验」的冻结原则冲突 |
| 解析自然语言判断是否与 SQL 一致 | 明确不做（§7），属冲突检测 ADR |

### 3.8 冻结例外登记（安全与治理工程师，2026-12-26）

冻结期内的例外**只能**登记在 `config/freeze/exceptions.json`，由门禁读取：

| 字段 | 要求 |
|---|---|
| `approval_ref` | 必填，**必须可解析**（ADR 文件或 openspec change 目录真实存在，不接受悬空引用）；形式沿用裁决 9（ADR 编号或 openspec change 目录，不接受口头批准） |
| 到期 | 必填：`expires_at`（绝对时间）或 `expires_when`（可机器判定的条件，如某切片落地）；**过期即门禁失败** |
| 范围 | 必填：适用哪个 agent、哪些字段、哪条规则 |
| 展示 | 治理页可展示例外清单（含到期） |

**四类不允许例外**（安全侧要求）：

1. 平台新增授权执行点；
2. 放宽 fail-closed；
3. 新增直连数据库；
4. 平台新增策略语义或口径定义。

**tier 不能用来绕过**（第二轮 tier 裁决）：把条目声明为 B 档**不构成例外**，也不改变是否阻断——A + B 全部阻断；tier 变更走的是基线变更双签路径（§3.4），不是 `exceptions.json`。

---

## 4. 退役判据（全部满足，可机器判定）

| # | 判据 | 机器判定形态（建议） | 对应 |
|---|---|---|---|
| F1 | 身份透传切片已落地 | 后端审计读出含最终用户身份字段，且存在**非 `#[ignore]`** 的验收测试断言该字段（现状：后端无最终用户身份，`actor` 是目录身份） | ADR-007 决策 4 退役条件 0、决策 3；安全侧 C0 |
| F2 | 后端 `metric-duckdb` 只读执行面通过验收并可经 HTTP 调用 | crate 存在；对应验收测试未被 `#[ignore]`；查询路由存在 | ADR-007 退役条件 1；安全侧 C1 |
| F3 | 平台所有产品面（问数、SQL 工作区、仪表盘、数据目录、Genie Code、评测、CLI）查询都走后端合同，不再直连 DuckDB | `src/genie` 生产路径对 `backends/duckdb_backend` 的引用集合为空（可用导入图或 `rg -l` 断言），仅演示/seed 路径保留 | ADR-007 退役条件 2；安全侧 C5 |
| F4 | 平台侧不再存在指标语义实现或 SQL 生成实现 | 冻结字段（A + B 档）条目集合为空：基线为空集且当前定义也为空 | ADR-007 退役条件 3；安全侧 C6 |
| F5 | 平台不再持有查询共享令牌 | `src/`、`config/`、`deploy/` 中 `METRIC_QUERY_TOKEN` 只出现在文档里 | ADR-007 决策 3；安全侧 C0 |
| F6 | 审计统一已落地，数据访问类事件只在后端产生一次 | 平台侧无 `data.*` 事件写入点（与事件 schema 草案 §4.1 的 `authoritative` 规则一致） | 安全侧 C7 |

**退役动作**（可机器判定）：`config/freeze/gates.json` 中本门禁 `mode` 切到 `retired`，检查器由「不得新增/修改」改为「冻结字段必须为空」，基线清空；再删除运行时写路径的 422 与豁免逻辑。**任一判据未满足不得退役**（与 ADR-007 决策 4(b) 的前置条件一致）。

---

## 5. 分阶段启用建议

| 阶段 | 内容 | 门禁行为 | 进入下一阶段的条件 |
|---|---|---|---|
| P0（本文） | 只写文档：冻结范围、基线结构、差异规则、失败信息、退役判据 | 无代码、无门禁 | 会签通过 |
| P1 观察 | 落基线与检查器，`config/freeze/gates.json` 的 `mode: "report"` | CI 仍绿，报告输出新增/修改条目 | **已裁决（裁决 8）**：观察期**两周或 20 个 PR，取先到者**；期间**只 report 不 block** |
| P2 阻断（git 侧） | `mode: "block"` | `uv run pytest` 红；失败信息按 §3.6 | P1 稳定 |
| P3 阻断 + 运行时 | 运行时写路径 422 `METRIC_DEFINITION_FROZEN`；`--update-freeze-baseline` 只减不增；「不得放宽」附加断言生效 | git 与运行时双阻断 | 与安全侧授权冻结门禁同批（§6） |
| P4 退役 | 判据 F1—F6 全部满足后，`mode: "retired"`，检查器改为「必须为空」 | 冻结字段必须为空 | — |

**顺序理由**：先观察再阻断，避免把过渡期内的正常 bug 修复变成阻塞；运行时阻断必须晚于 git 阻断（否则先改了线上行为却没人看得见基线 diff）。

**已裁决（裁决 8）**：P1 观察期判据是**两周或 20 个 PR，取先到者**，期间只 report 不 block；进入 P2 的条件即该判据到期（不再要求「连续 N 天无新增」）。

---

## 6. 与安全侧授权冻结门禁同批启用的接口

同批的 `docs/agent/security/authz-freeze-retire-draft.md` §5.5 提出「导出符号集合 / 调用位置集合 / 直连库 import / `config/users.yaml` 键集合不得增加」的机器门禁，§6.1 给出退役判据 C0—C7。两套门禁**同批启用**，共用下列接口：

| 接口 | 约定 |
|---|---|
| 目录 | 共用 `config/freeze/`：`metric-definitions.json`（本门禁）、`authz-surface.json`（安全侧）、`gates.json`（模式开关） |
| 检查器入口 | 同一 pytest 会话（建议 `tests/test_freeze_gates.py` 或同目录两个测试文件），一次 `uv run pytest` 同时覆盖两类冻结；不新增 workflow |
| 模式开关 | `gates.json`：两个 gate 各有一个 `mode` 字段，取值 `report`、`block`、`retired`。**安全侧要求（2026-12-26）改为两条规则**：① 口径门禁**一旦离开观察期就不得回到 `report`**（`report` 只用于两个门禁都未阻断的观察期）；② **允许两个门禁处于不同 `mode`，不要求同一个 PR 切换**——口径 `retired`（字段必须为空）与授权 `block` 并存是**允许的**（更严） |
| 审批引用 | 共用 `approval_ref` 规则（`^ADR-\d{3}$` 或 `^openspec/changes/[a-z0-9-]+$`）与「非初始条目必须带引用」的断言 |
| 基线更新命令 | 共用 `--update-<gate>-baseline` 语义；阶段 3 起两者都只减不增 |
| 失败信息模板 | 共用同一段骨架（门禁名、基线路径与 sha、条目明细、处理方式、禁止绕过提示），条目明细各自不同 |
| 退役联动 | 两者退役都依赖身份透传切片（F1/C0）；**不要求同一个 PR 切换两个 `mode`**（见模式开关第 ② 条） |

**分工边界**（避免重复断言）：安全侧管授权执行点（`src/genie/policy/` 的文件与导出、`SqlGuard`/`backend.execute` 调用位置集合、直连库 import、`config/users.yaml` 键集合）；本门禁管**口径条目集合**与**冻结字段写入入口**（§3.3 附加断言）。任何一条断言只出现在一处——**SqlGuard 调用点与 `max_rows` 的断言由授权门禁负责**（`config/freeze/authz-surface.json`，安全侧交付；调用点集合精确等于 12 处白名单，增减都失败）。

---

## 7. 明确不做的事

1. **不解析自然语言口径是否与 SQL 一致**：`instructions` 里的「金额一律指净销售额」与 `sql_expressions` 里的 `SUM(amount - discount)` 是否语义一致、是否与后端 metric view YAML 冲突——属 ADR-007 决策 5 的冲突检测 ADR，归数据架构师。
2. **不做跨层比对**：不比较平台 knowledge store 与后端 YAML。
3. **不判断「这次修改是不是真的只修 bug」**：机器只能判定「值变了」；是否属于 bug 修复由评审判断，靠 `approval_ref` 留痕。
4. **不收紧也不放宽现有 SqlGuard 覆盖**：冻结期改校验会同时踩「不得放宽」与「不得改行为」两条；收紧属另一切片。
5. **不代替资产版本化**：`AgentDefinition` 无 version 是另一件事（见事件 schema 草案 §7.1 裁决 6：平台资产版本本轮不补齐，用 `version_source: missing` 显式标注）。
6. **不改代码、不改 workflow**：本草案只定义形态；实现属后续平台切片（`openspec/changes/`）。

---

## 8. 裁决与会签

§8.1、§8.4 是项目经理 2026-12-26 的裁决与落点；§8.2 是安全与治理工程师 2026-12-26 已定项；§8.3 是**仍待会签**的项。正文里标【待裁决】且未出现在 §8.1、§8.2、§8.4 的条目同样未定，不得当作已定。

### 8.1 已裁决（项目经理，2026-12-26）

| 裁决 | 内容 | 落点 |
|---|---|---|
| 7 | C 档字段（`tables`/`joins`/`column_values`/`name`/`description`）不阻断，只记录 | §1.2 C 档行；§3.3 差异检查表最后一行 |
| 8 | P1 观察期：两周或 20 个 PR，取先到者；期间只 report 不 block | §5 P1 行与表下的判据段 |
| 9 | 基线更新审批人：产品负责人与数据架构师双签；`approval_ref` 必须是 ADR 编号或 openspec change 目录，不接受口头批准 | §3.4 新增的双签条目、机器断言第 1 条（引用必须可解析）、评审面条目 |
| 10 | 冻结期不得新增含 A 档字段（`sql_expressions`/`synonyms`/`instructions`）的 agent；不含 A 档的新增 agent 需产品负责人批准；~~B 档是否同批冻结由数据架构师定~~（**已被 §8.4 tier 裁决 1 取代：A + B 全部阻断**） | §1.2 A/B 行；§3.3 新增两行（新 agent 含 A 档 = 失败；只含 B 档 = 失败，需走基线变更审批） |
| 补充 1 | 冻结期内评测不得以平台侧 `sql_expressions` 作为口径依据 | §1.4 第 1 条 |
| 补充 2 | 试点评测在 `metric-duckdb` 与身份透传落地后开始；冻结门禁不能替代试点验收 | §1.4 第 2、3 条 |

裁决 1—6 落在同批的 `docs/agent/specs/2026-12-26-cross-layer-event-schema-draft.md` §7.1。

### 8.2 已定（安全与治理工程师，2026-12-26）

| 安全要求 | 内容 | 落点 |
|---|---|---|
| 门禁 mode 两条规则 | ① 口径门禁一旦离开观察期就**不得回到 `report`**（`report` 只用于两个门禁都未阻断的观察期）；② **允许两个门禁处于不同 `mode`**，不要求同一个 PR 切换，口径 `retired`（字段必须为空）与授权 `block` 并存是允许的（更严） | §6 模式开关行、退役联动行 |
| 不重复实现 SqlGuard 断言 | 「SqlGuard 调用点不得减少」「`max_rows` 不得放大」**不重复实现**，改为引用授权门禁（调用点集合**精确等于 12 处白名单，增减都失败**） | §3.3 附加断言、§6 分工边界 |
| 基线只存哈希、只读、不从 workspace 加载 | 基线只存 key + `value_sha256`，不存口径明文；对服务进程只读；**不从 workspace 目录加载**（只从随代码发布的 `config/freeze/` 读） | §3.1 落点表、§3.2 段首、§3.5 |
| 失败信息只打 key 与哈希 | 失败信息不打口径原文 | §3.6 失败信息样例与段末 |
| `approval_ref` 必须可解析 | 引用文件或目录必须真实存在，不接受悬空引用 | §3.4 机器断言第 1 条 |
| 冻结例外登记 | 例外登记在 `config/freeze/exceptions.json`，带 `approval_ref` 与到期（`expires_at` / `expires_when`），**过期即门禁失败**，治理页可展示；**四类不允许例外**（平台新增授权执行点、放宽 fail-closed、新增直连数据库、平台新增策略语义或口径定义） | §3.1 落点表、新增 §3.8 |
| 运行时 422 进审计 | 冻结门禁的 422 属拒绝类事件，必须进审计（事件 schema 草案 §4.3、安全要求 9） | §3.5 段末 |

安全侧后续独立交付 `config/audit/event-vocabulary.json` 与 `config/freeze/authz-surface.json`；本文只引用，**不代写内容**。

### 8.3 仍待会签

**安全与治理工程师**

1. `approval_ref` 的**校验强度**（裁决 9 已定形式：ADR 编号或 openspec change 目录；是否还要求同时引用 `openspec/changes/` 条目、是否要求双签留痕在 PR 描述里）仍待定。
2. 基线只存哈希后，评审面是否需要另附可读的口径清单（例如在 PR 描述里给出 key 与原文对照）。
3. 例外登记的 `expires_when` 允许引用哪些可机器判定的条件。

**数据架构师**

1. `instructions` 按行拆条目的粒度是否合适（行内改写会被判为「修改」，需评审）。
2. **tier 逐条判定与人工拆的判据**（第二轮 tier 裁决已定形态：字段级默认、`trusted_assets` 逐条判定默认 B 且含度量/聚合/派生口径/时间口径升 A、混合条目整条记 A + `semantic_parts` 声明、门禁不解析 SQL 不自动拆）：**具体拆法（SELECT 列表/聚合 vs WHERE/ORDER BY/LIMIT 的可静态分离判断）由数据架构师负责**。
3. 与冲突检测 ADR 的边界确认：本门禁只冻结「条目集合不增长」，不代替语义一致性判断。

### 8.4 已裁决（项目经理，2026-12-26，第二轮：tier 判据）

| tier 裁决 | 内容 | 落点 |
|---|---|---|
| 1 | **tier 只决定迁移义务与审批路径，不决定门禁是否阻断**：**A + B 全部阻断**（新增=失败、修改=失败、删除=允许），冻结范围不因 tier 变化而放宽 | §1.1 目标段末；§1.2 表头段与「阻断」列；§3.3 差异检查表前两行 |
| 2 | **字段级默认 + `trusted_assets` 逐条判定**：`sql_expressions`/`synonyms`/`instructions` 默认 A；`example_sql`/`benchmarks` 默认 B；`trusted_assets` 逐条判定、默认 B，含度量/聚合/派生口径/时间口径的条目升 A。**tier 变更视为基线变更**，需双签并在基线 diff 可见；门禁只校验 tier 声明存在且未被无声下调，不校验语义正确性 | §1.2 tier 表；§1.5；§3.2 基线示例与 tier 字段段；§3.3 tier 两行；§3.4 机器断言第 4 条 |
| 3 | **混合条目**：整条记 A 档 + `semantic_parts` 声明为主；**门禁不解析 SQL、不做自动拆**；允许数据架构师在 SQL 可静态分离时人工拆并双签（SELECT 列表/聚合 vs WHERE/ORDER BY/LIMIT），拆法由他负责 | §1.5 混合条目段；§3.2 基线示例 `trusted_assets.top_customers`；§3.8 段末（tier 不能绕过例外）；§8.3 数据架构师第 2 项 |

**tier 术语以本草案为准**：A 档＝指标语义、B 档＝示例与评测资产、C 档＝只记录，判据是「是否决定数字怎么算」（§1.2）。`docs/PROJECT.md` 只保留判据一句并引用本文件，**不在 PROJECT.md 展开 tier 术语、`semantic_parts` 与审批路径**（该句由数据架构师给定、由项目经理派 worker 修改，本轮不改 `docs/PROJECT.md`）。
