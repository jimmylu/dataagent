# owner-decision：销售额 synonyms 删除例外

例外 id：`freeze-exception-2026-12-26-sales-synonyms-xiaoshoue`
范围：`agents/sales/agent.yaml` 的 `knowledge_store.synonyms.销售额`（删除）

## owner 裁决原文（2026-12-27）

Orca item 67（event e546）：

> 不同口径：销售额是毛销售额，与净销售额并存

## 产品负责人签署原文（2026-12-27，照抄）

> 例外登记双签的产品负责人一侧：我同意该删除。条件是 expires_when 写「冻结门禁退役（A/B 档整体解冻完成）」、expires_at 兜底 2027-01-25，审计按你裁定的 repository_change + change_ref。记录里 `dual_signoff.product_owner` 的「待定」可改为已签（产品负责人，2026-12-27）；数据架构师一侧由其本人签。

签署记录：`approvals/product-owner.yaml`（signer = 产品负责人 / bot-6，date = 2026-12-27，conclusion = approved）。

## 到期条件在登记条目里的写法（另写）

- `expires_when` 谓词：`gate_mode_equals(metric_definition, retired)`
- `expires_at`：2027-01-25
- 两者取先到者。

签署原文与谓词不是同一件事：原文写的是「冻结门禁退役（A/B 档整体解冻完成）」；门禁草案 §1.6 写明「解冻 ≠ 退役」（A/B 档整体解冻只是不再阻断新增/修改，退役还要 F1—F6 全部满足）。上面的谓词表达的是退役。`expires_at` 先到时两者结果相同，谓词合法。

## 登记方补录（2026-12-27，平台工程追加）

本节只补出处与事实，**不改写上面三节**（owner 裁决原文、产品负责人签署原文、到期条件）。上面三节由产品负责人本人落地（提交 `caa0c4a`），本节不覆盖它们。

### owner 裁决逐字与 Orca item 编号

- Orca item 67（标题「裁决：销售额 与 净销售额 是否同一口径」），owner 回答事件 e546，事件记录时间 2026-12-26 19:54:41 +08:00：

  > 不同口径：销售额是毛销售额，与净销售额并存

- Orca item 68（标题「裁决：毛销售额是否作为受治理指标纳入后端 metric view」），owner 回答事件 e615，事件记录时间 2026-12-26 20:19:23 +08:00：

  > 纳入：毛销售额进后端 metric view，销售额映射到它

- 裁决要点（以上两条合起来）：销售额 = 毛销售额，与净销售额并存；`synonyms.销售额` 是错误映射、**只删不改写**；毛销售额纳入后端 metric view，术语「销售额」映射到它。
- 产品侧落地（**不是 owner 原话**）：item 68 事件 e642（2026-12-27 00:55:14 +08:00）写明 `instructions:27`「同样删除，不改成『金额一律指毛销售额』……删除走同一例外登记，范围限该行」。因此 :27 另立一条 (b) 类例外、独立 change 目录 `openspec/changes/remove-sales-instructions-jine-xiaoshoue`，**不并进本条 synonyms 例外**；本次只登记、不执行删除。

### 「金额」不隐式等同「净销售额」（ADR-009 决策 1 逐字）

ADR-009 `docs/decisions/009-conflict-detection-and-version-negotiation.md`（草案，数据架构师主笔；分支 `jimmylu/docs-adr-009-conflict-detection` @ `4eda868`，PR #17，未合入 main）决策 1 末条逐字：

> **不同指标名默认不同口径、不做隐式等同**（owner 裁定 2026-12-26）：`销售额`（毛销售额）与 `净销售额` 是两个不同口径、两者并存；`金额` 也不隐式等同到 `净销售额`。

### 谓词里的门禁 key 名待与 gates.json 对齐

上面「到期条件」写的 `gate_mode_equals(metric_definition, retired)` 中，`metric_definition` 是**暂用 key 名**：`config/freeze/gates.json` 在仓库内不存在，门禁草案只写「两个 gate 各有一个 `mode` 字段」、**没有给 key 名**。key 名以 `gates.json` 的实际字段名为准，落地前必须对齐（草案第十五轮：标为待与 `gates.json` 对齐，不自造 key 名）。本文件不因对齐而改写签署原文与谓词形态。
