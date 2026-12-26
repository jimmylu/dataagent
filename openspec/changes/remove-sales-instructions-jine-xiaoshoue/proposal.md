# Proposal

## Why

owner 裁决（Orca item 67，event e546）：「销售额」＝毛销售额，与「净销售额」并存；「金额」不隐式等同
「净销售额」（ADR-009 决策 1 已逐字写入）。Orca item 68（event e615）：毛销售额纳入后端 metric view，
术语「销售额」映射到它。`agents/sales/agent.yaml` 的 `instructions` 第 27 行
「金额一律指净销售额（amount - discount），不要用 amount 直接求和。」是待修正的隐式等同。

产品侧落地（item 68 event e642，**不是 owner 原话**）：该行同样**删除**、不改成
「金额一律指毛销售额」——术语映射归后端后，平台 `instructions` 不再做术语映射。

## What Changes

- **本次不删除第 27 行**，`agents/sales/agent.yaml` 保持原样。
- 在 `config/freeze/exceptions.json` 登记一条独立 (b) 类例外
  `freeze-exception-2026-12-27-sales-instructions-jine-xiaoshoue`（`instructions` 是 A 档冻结字段，
  删除视同修改，按 ADR-009 决策 8（PR #17，未合入 main）走例外登记）。声明 `(path, field, entry)`
  三元组，`approval_ref` 指向本目录的 `owner-decision.md`，
  `expires_when = gate_mode_equals(<口径门禁 key>, retired)` 与 `expires_at = 2027-01-25` 取先到者。
- 删除动作等本目录 `approvals/` 双签齐备后，由项目经理 / owner 放行；放行后执行删除并回填该条的
  `audit.change_ref`。
- 不动该文件其他字段与其他行，不动其他 `agent.yaml`，不改 `src/`，不改测试。

## 待删条目原文（`removed_value` 原文放本文件，不放 `exceptions.json`）

- 基线 `dcda29e6c871bc8e862e8e60d95fe72269f8b61d` 的 `agents/sales/agent.yaml:27`：

  ```yaml
    - 金额一律指净销售额（amount - discount），不要用 amount 直接求和。
  ```

- 规范化行（与基线同一规范化：YAML 解析后取值 → 行尾统一 `\n` 再拆行 → 每行去首尾空白）：
  `- 金额一律指净销售额（amount - discount），不要用 amount 直接求和。`
- `removed_value_sha256`（UTF-8）：`4f3f5fbe43d7294c2f68779a435756922090ed9cca9dccb24e567284ec89ae78`
- 原文可由 `git show <baseline>:agents/sales/agent.yaml` 还原。

## 会签 signer 标识约定

- `signer` 写「`<角色名> / <该签署 bot 的 Orca home 目录名>`」：产品负责人写「产品负责人 / bot-6」
  （home 是 `/Users/jimmylu/.orca/bots/bot-6`），数据架构师写「数据架构师 / bot」
  （home 是 `/Users/jimmylu/.orca/bots/bot`）。
- `role` 与 `signer` 是两个独立字段，不合并成一个字符串（合并会让「两个不同 signer」误通过）。
- 门禁只校验 `signer` 非空且两条记录不同，**不解析 bot 编号**。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

无。`.openspec.yaml` 已声明 `skip_specs: true`。

## Impact

- `agents/sales/agent.yaml`：**本次无改动**。
- `config/freeze/exceptions.json`：新增第二条例外（只登记、未执行删除）。
- `openspec/changes/remove-sales-instructions-jine-xiaoshoue/approvals/`：两条会签记录，
  `signer` 与 `date` 留空、`conclusion: pending`，未代签。
- 提示词中的「净销售额」仍由 `knowledge_store.sql_expressions.净销售额` 提供。
