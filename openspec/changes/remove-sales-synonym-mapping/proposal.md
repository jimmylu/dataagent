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
  按 ADR-009 决策 8 走例外登记）。范围限该文件该条目，`approval_ref` 指向本目录，
  `approvals` 列本目录 `approvals/` 下两条会签记录引用，`expires_at = 2027-01-25`。
- 不动 `instructions`（第 26 行「金额一律指净销售额…」）：等 owner 对「毛销售额是否纳入后端
  metric view」的裁决，产品负责人已挂 item 68。
- 不动该文件其他字段，不动其他 `agent.yaml`，不改 `src/`，不改测试。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

无。`agent-builder` 规格没有变化；本次只改一份已发布 agent 定义的内容，并在冻结例外登记里留痕。
`.openspec.yaml` 已声明 `skip_specs: true`。

## Impact

- `agents/sales/agent.yaml`：删掉一行 synonyms 条目，提示词「业务词」段少一条。
- `config/freeze/exceptions.json`：新建（此前不存在），登记一条到期为 2027-01-25 的例外。
- `openspec/changes/remove-sales-synonym-mapping/approvals/`：两条会签记录（产品负责人、数据架构师），
  `signer` 与 `date` 留空、`conclusion: pending`，未代签。
- 提示词中的「净销售额」仍由 `knowledge_store.sql_expressions.净销售额` 提供，指标定义段不变。
- `agents/sales/agent.yaml` 的 8 条 benchmark 措辞均为「净销售额」，`src/genie/evals` 不引用 synonyms。
