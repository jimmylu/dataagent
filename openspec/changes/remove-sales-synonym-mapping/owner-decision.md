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
