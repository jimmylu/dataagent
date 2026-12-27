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

## 指纹口径补录（数据架构师 2026-12-27 裁定；已于本条目双签时确认，两条口径独立复算与登记值一致）

本条目的两个指纹按下列口径计算，**双签时已确认这两条**（产品负责人与数据架构师 2026-12-27 的会签记录均注明两条口径已独立复算、与登记值一致）（本目录 `approvals/` 两条记录已双签齐备：产品负责人与数据架构师，均 2026-12-27，`conclusion: approved`；本条目为**只登记、不执行删除**，`execution_state = not-executed`、`change_ref` 为 null，删除动作在另行放行后执行，执行时由门禁按 `delete_only_machine_check` 与指纹校验）：

1. **`sequence_sha256` 的拼接分隔符**（数据架构师 2026-12-27 裁定）：输入＝按原顺序的规范化行序列
   （行尾先统一为 `\n` 再拆行、条目内不含换行、不含空行、重复行不去重）；**条目间用单个 `\n`（U+000A）拼接**，
   无首尾分隔符、无尾随换行；**UTF-8 无 BOM**；对拼接结果的字节取 sha256、小写十六进制；
   **零条目取空串的 sha256 = `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`**。
   按该规则实算：删除前基线（4 行）`21d3f4f0aa21be975af204ee13d8e85309129229d427bbaa0d61ac1157ffd849`
   （与登记值一致）、执行删除后（3 行）`220a18ce340feb7ca3525cefed3c8ebbaf7b63bfd464603d6843d10cf52d780d`。
2. **条目文本＝`instructions` 块内的原始行、保留 `- ` 前缀**（门禁草案 §3.2 边界 ⑥）：`instructions` 在 YAML 里是
   `|` 块标量，解析后每行含 `- ` 前缀；`removed_value_sha256` 与 `sequence_sha256` 都按「含 `- ` 前缀、
   每行去首尾空白」计算。**门禁实现若按 YAML 列表解析（丢掉 `- ` 前缀）会静默失配**：
   `removed_value_sha256` 变成 `6e26c0608ae0bb9b9597d0a1d4d5a62c5218c0884375792087ae9957a6892295`、
   `sequence_sha256` 基线变成 `21fdf51735325f49524c2d58a24753b28001ed7ea20bfe3c679699c2771bf06e`、
   删除后变成 `7fa24629e32ed9b436ce39ba52442941ed3e33cda25c81dd68ad6cc3f7be07a3`——与登记值不符，必须判失败。
   首尾空白只允许 ASCII 空白；行内/行尾出现非 ASCII 空白或不可见字符按「修改」处理并要求人工确认，不得靠 strip 吸收。
