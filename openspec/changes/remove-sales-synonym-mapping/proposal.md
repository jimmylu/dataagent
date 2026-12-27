# Proposal

## Why

owner 裁决：「销售额」＝毛销售额，与「净销售额」并存。`agents/sales/agent.yaml` 的
`knowledge_store.synonyms.销售额` 把它写成「净销售额，即 sales.orders.amount - sales.orders.discount」，
等于在平台侧自建了一条口径定义。synonyms 处于过渡期冻结，平台不得自建口径定义，口径归后端语义层，
因此这条映射是错的。

## What Changes

- 删除 `agents/sales/agent.yaml` 中 `knowledge_store.synonyms` 的 `销售额` 条目。**只删不改写**：
  不改成「毛销售额，即 amount」——那同样是把口径定义写进平台。
- 在 `config/freeze/exceptions.json` 登记这条例外（synonyms 是 A 档冻结字段，删除视同修改，
  按 ADR-009 决策 8（PR #17，未合入 main）走例外登记）。范围限该文件该条目，
  声明 `(path, field, entry)` 三元组，`approval_ref` 指向本目录，`approvals` 列本目录 `approvals/`
  下两条会签记录引用，`expires_when = gate_mode_equals(<口径门禁 key>, retired)` 与
  `expires_at = 2027-01-25` 取先到者。
- `instructions`（基线第 27 行「金额一律指净销售额…」）**本次不动**：owner 对「毛销售额是否纳入
  后端 metric view」的裁决已出（Orca item 68，event e615：纳入），产品侧落地（item 68 event e642）
  是同样删除该行；该行另立一条 (b) 类例外 `openspec/changes/remove-sales-instructions-jine-xiaoshoue`，
  **只登记、不执行删除**，删除动作等双签齐备后由项目经理 / owner 放行。
- 不动该文件其他字段，不动其他 `agent.yaml`，不改 `src/`，不改测试。

## 被删条目原文（`removed_value` 原文放本文件，不放 `exceptions.json`）

- 删除前（基线 `77a755a036cc9c73f4856a40e819f0d7160a93ef`，`agents/sales/agent.yaml:13`）：

  ```yaml
      销售额: 净销售额，即 sales.orders.amount - sales.orders.discount
  ```

- 规范化取值（与基线同一规范化：YAML 解析后取值 → 去首尾空白 → 换行统一 `\n`）：
  `净销售额，即 sales.orders.amount - sales.orders.discount`
- `removed_value_sha256`（UTF-8）：`83e2cd5055a5b01aa79cded5fcb907e0a3ffc8c01062288da8ffa6815c3dcddd`
- 执行删除的提交（`audit.change_ref`）：`588dc7eef514a7cf102b17b0941a377052e3a000`
- 原文可由 `git show 77a755a036cc9c73f4856a40e819f0d7160a93ef:agents/sales/agent.yaml` 还原。

## 会签 signer 标识约定

- `signer` 写「`<角色名> / <该签署 bot 的 Orca home 目录名>`」：产品负责人写「产品负责人 / bot-6」
  （home 是 `/Users/jimmylu/.orca/bots/bot-6`），数据架构师写「数据架构师 / bot」
  （home 是 `/Users/jimmylu/.orca/bots/bot`）。
- `role` 与 `signer` 是两个独立字段，不合并成一个字符串（合并会让「两个不同 signer」误通过）。
- 门禁只校验 `signer` 非空且两条记录不同，**不解析 bot 编号**。
- 对应关系说明：`owner-decision.md` 的「产品负责人签署原文」里提到的 `dual_signoff.product_owner`
  在 `config/freeze/exceptions.json` 里的实际结构是 `approvals` 数组（两条记录，各含 `role` 与 `ref`，
  `ref` 指向本目录 `approvals/` 下的会签文件）。签署原文照抄不改，这里只说明两者的对应关系。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

无。`agent-builder` 规格没有变化；本次只改一份已发布 agent 定义的内容，并在冻结例外登记里留痕。
`.openspec.yaml` 已声明 `skip_specs: true`。

## Impact

- `agents/sales/agent.yaml`：删掉一行 synonyms 条目，提示词「业务词」段少一条。
- `config/freeze/exceptions.json`：新建（此前不存在），登记两条到期为 2027-01-25 的例外——
  本条 synonyms（已执行删除）与另立的 instructions:27（只登记、未执行删除）。
- `openspec/changes/remove-sales-synonym-mapping/approvals/`：两条会签记录。产品负责人那条已由本人签署
  （`signer: "产品负责人 / bot-6"`、`date: "2026-12-27"`、`conclusion: approved`、`ref` 指向本目录
  `owner-decision.md`）；数据架构师那条 `signer` 与 `date` 留空、`conclusion: pending`，未代签。
- `openspec/changes/remove-sales-instructions-jine-xiaoshoue/`：instructions:27 的 (b) 类例外目录
  （`.openspec.yaml`、`proposal.md`、`owner-decision.md`、`tasks.md`、`approvals/` 下两条待签记录），
  本次不删除第 27 行。
- 提示词中的「净销售额」仍由 `knowledge_store.sql_expressions.净销售额` 提供，指标定义段不变。
- `agents/sales/agent.yaml` 的 8 条 benchmark 措辞均为「净销售额」，`src/genie/evals` 不引用 synonyms。
