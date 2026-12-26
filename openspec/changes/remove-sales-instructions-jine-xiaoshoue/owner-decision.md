# owner-decision：instructions 第 27 行删除例外

例外 id：`freeze-exception-2026-12-27-sales-instructions-jine-xiaoshoue`
范围：`agents/sales/agent.yaml` 的 `instructions` 第 27 行（仅删除；**本次只登记、不执行删除**）

## owner 裁决原文（逐字引用 + Orca item 编号 + 日期）

Orca item 67（标题「裁决：销售额 与 净销售额 是否同一口径」），owner 回答事件 e546，
事件记录时间 2026-12-26 19:54:41 +08:00：

> 不同口径：销售额是毛销售额，与净销售额并存

Orca item 68（标题「裁决：毛销售额是否作为受治理指标纳入后端 metric view」），owner 回答事件 e615，
事件记录时间 2026-12-26 20:19:23 +08:00：

> 纳入：毛销售额进后端 metric view，销售额映射到它

## 产品侧落地（不是 owner 原话）

Orca item 68 事件 e642（2026-12-27 00:55:14 +08:00）写明：`instructions:27`
「同样删除，不改成『金额一律指毛销售额』……删除走同一例外登记，范围限该行」。
**本条删除的授权来自这条产品侧落地，不是 owner 原话「删除 :27」**；owner 裁决本身是
「销售额＝毛销售额、与净销售额并存」与「毛销售额纳入后端 metric view、术语『销售额』映射到它」。

## 「金额」不隐式等同「净销售额」（ADR-009 决策 1 逐字）

ADR-009 `docs/decisions/009-conflict-detection-and-version-negotiation.md`（草案，数据架构师主笔；
分支 `jimmylu/docs-adr-009-conflict-detection` @ `4eda868`，PR #17，未合入 main）决策 1 末条逐字：

> **不同指标名默认不同口径、不做隐式等同**（owner 裁定 2026-12-26）：`销售额`（毛销售额）与 `净销售额` 是两个不同口径、两者并存；`金额` 也不隐式等同到 `净销售额`。

## 到期条件在登记条目里的写法（另写）

- `expires_when` 谓词：`gate_mode_equals(<口径门禁 key>, retired)`；登记文件里暂用 key 名
  `metric_definition`，**key 名以 `config/freeze/gates.json` 的实际字段名为准、待对齐**
  （草案只写「两个 gate 各有一个 `mode` 字段」，没有给 key 名）。
- `expires_at`：2027-01-25
- 两者取先到者；每次门禁检查都求值；切到 `retired` 那一刻本条即过期，按「过期即失败」判失败并要求
  先清理条目，**不得在 `retired` 模式下静默忽略例外**。

`retired` 表达的是退役，不等于「A/B 档整体解冻完成」（门禁草案 §1.6：解冻 ≠ 退役）。

## 本次不做的事

- **不删除第 27 行**。删除动作等本目录 `approvals/` 双签齐备后由项目经理 / owner 放行。
