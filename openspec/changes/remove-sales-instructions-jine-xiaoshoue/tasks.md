# Tasks

## 1. 例外登记（本次）

- [x] 1.1 建本 change 目录（`.openspec.yaml`、`proposal.md`、`owner-decision.md`、`tasks.md`、`approvals/`）。
- [x] 1.2 在 `config/freeze/exceptions.json` 登记独立例外
  `freeze-exception-2026-12-27-sales-instructions-jine-xiaoshoue`：声明 `(path, field, entry)` 三元组
  （`agents/sales/agent.yaml` / `instructions` / 基线第 27 行），`removed_value_sha256`，
  `approval_ref` 指向本目录 `owner-decision.md`，
  `expires_when = gate_mode_equals(<口径门禁 key>, retired)` + `expires_at = 2027-01-25` 取先到者，
  `audit.mode = repository_change`（`change_ref` 待执行删除后回填）。
- [x] 1.3 建两条待签会签记录 `approvals/product-owner.yaml` 与 `approvals/data-architect.yaml`：
  `role` 与 `signer` 两个独立字段，`signer` / `date` 留空、`conclusion: pending`，`ref` 指向本目录
  `owner-decision.md`，不代签。

## 2. 待办（不得从待办里消失）

- [ ] 2.1 产品负责人与数据架构师各自落笔 `signer` / `date` 并把 `conclusion` 改为 `approved` 或 `rejected`。
- [ ] 2.2 双签齐备后由项目经理 / owner 放行，再执行 `agents/sales/agent.yaml` 第 27 行的删除
  （只删不改写），并回填该条 `audit.change_ref` 与 `pr_ref`。

## Workflow follow-up

- 全部任务完成后运行 verify，再归档变更。
