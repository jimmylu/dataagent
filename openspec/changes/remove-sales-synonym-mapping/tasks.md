# Tasks

## 1. 删除错误映射

- [x] 1.1 删除 `agents/sales/agent.yaml` 的 `knowledge_store.synonyms.销售额` 一行，只删不改写；确认 `instructions`、其他字段与其他 `agent.yaml` 未变（`git diff` 只含这一行删除）。

## 2. 冻结例外登记

- [x] 2.1 新建 `config/freeze/exceptions.json`，登记本条例外：范围限 `agents/sales/agent.yaml` 的 `synonyms.销售额`，`approval_ref` 指向本目录，`approvals` 列两条会签记录引用，注明不覆盖「冻结期不得新增含 A 档字段的 agent」。
- [x] 2.2 建两条会签记录 `approvals/product-owner.yaml` 与 `approvals/data-architect.yaml`：含 `role` / `signer` / `date` / `conclusion`，`signer` 与 `date` 留空、`conclusion: pending`，不代签。
- [x] 2.3 按裁决写审计方式 `audit.mode = repository_change` 与 `change_ref`（执行删除的提交哈希，合入后补 PR 号），并写明运行时写路径若再写该条必须拒绝并写审计事件。
- [x] 2.4 按裁决写 `expires_at = 2027-01-25`（30 天行政期限），不用 `expires_when`；注明到期前必须清理本条目或重新双签，删除动作本身已在本次提交完成。

## 3. 验证

- [x] 3.1 `uv sync --frozen` 后跑 `tests/test_runtime.py`、`tests/test_semantic.py`、`tests/test_session_loop.py`、`tests/test_api_chat.py`，再跑全量 `uv run pytest` 与 `uv run ruff check .`；确认没有断言依赖被删的 synonyms 条目。

## 已裁决（2026-12-26 项目经理）

- [x] 4.1 例外到期值：`expires_at = 2027-01-25`（30 天行政期限）。
- [x] 4.2 删除动作的审计留痕：`audit.mode = repository_change` + `change_ref`，以「例外登记 + 本目录 + 提交/PR 留痕」替代运行时审计事件。
- [x] 4.3 双签落法：两位会签人各在本目录留一条会签记录文件，条目 `approvals` 列两条引用。

## 待会签

- [ ] 5.1 产品负责人与数据架构师各自填 `signer` / `date` 并把 `conclusion` 改为 `approved` 或 `rejected`。当前两条均为 `pending`，按门禁规则（只有 `approved` 通过）本条目尚未通过会签。

## Workflow follow-up

- 全部任务完成后运行 verify，再归档变更。
