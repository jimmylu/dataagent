# Tasks

## 1. 删除错误映射

- [x] 1.1 删除 `agents/sales/agent.yaml` 的 `knowledge_store.synonyms.销售额` 一行，只删不改写；确认 `instructions`、其他字段与其他 `agent.yaml` 未变（`git diff` 只含这一行删除）。

## 2. 冻结例外登记

- [x] 2.1 新建 `config/freeze/exceptions.json`，登记本条例外：范围限 `agents/sales/agent.yaml` 的 `synonyms.销售额`，`approval_ref` 指向本目录，`approvals` 列两条会签记录引用，注明不覆盖「冻结期不得新增含 A 档字段的 agent」。
- [x] 2.2 建两条会签记录 `approvals/product-owner.yaml` 与 `approvals/data-architect.yaml`：含 `role` / `signer` / `date` / `conclusion`，`signer` 与 `date` 留空、`conclusion: pending`，不代签。
- [x] 2.3 按裁决写审计方式 `audit.mode = repository_change` 与 `change_ref`（执行删除的提交哈希，合入后补 PR 号），并写明运行时写路径若再写该条必须拒绝并写审计事件。
- [x] 2.4 到期：`expires_when = gate_mode_equals(<口径门禁 key>, retired)` + `expires_at = 2027-01-25` 兜底，取先到者；每次门禁检查都求值，切到 `retired` 那一刻本条即过期、按「过期即失败」判失败并要求先清理条目，不得在 `retired` 模式下静默忽略例外。谓词里的门禁 key 名以 `config/freeze/gates.json` 的实际字段名为准（草案只写「两个 gate 各有一个 `mode` 字段」、没给 key 名），`metric_definition` 是暂用 key 名、待对齐。

## 3. 验证

- [x] 3.1 `uv sync --frozen` 后跑 `tests/test_runtime.py`、`tests/test_semantic.py`、`tests/test_session_loop.py`、`tests/test_api_chat.py`，再跑全量 `uv run pytest` 与 `uv run ruff check .`；确认没有断言依赖被删的 synonyms 条目。

## 已裁决（2026-12-26 项目经理）

- [x] 4.1 例外到期值：`expires_at = 2027-01-25`（30 天行政期限）。
- [x] 4.2 删除动作的审计留痕：`audit.mode = repository_change` + `change_ref`，以「例外登记 + 本目录 + 提交/PR 留痕」替代运行时审计事件。
- [x] 4.3 双签落法：两位会签人各在本目录留一条会签记录文件，条目 `approvals` 列两条引用。
- [x] 4.4（2026-12-27 项目经理裁定）到期按产品负责人已签条件执行、不必重签：`expires_when = gate_mode_equals(<口径门禁 key>, retired)` + `expires_at = 2027-01-25` 兜底，取先到者；签署原文写的是「冻结门禁退役（A/B 档整体解冻完成）」，谓词表达的是退役，两者不写成同一件事（门禁草案 §1.6：解冻 ≠ 退役）。
- [x] 4.5（2026-12-27）会签记录 `ref` 必须指向本 change 目录内可解析的 `owner-decision.md`；文字引用（Orca item）不合格。

## 待会签

- [x] 5.1 产品负责人一侧已由本人签署（`signer = 产品负责人 / bot-6`、`date = 2026-12-27`、`conclusion = approved`、`ref` 指向本目录 `owner-decision.md`）。
- [ ] 5.2 数据架构师一侧待签：`signer` / `date` 由其本人落笔、`conclusion` 由 `pending` 改为 `approved` 或 `rejected`；`ref` 字段已补上（指向本目录 `owner-decision.md`），未代签。按门禁规则（只有 `approved` 通过）本条目尚未通过双签。

## 定稿与另立例外（2026-12-27）

- [x] 6.1 `owner-decision.md` 追加「登记方补录」一节（item 67 / item 68 逐字引用 + 事件编号 + 记录时间、ADR-009 决策 1 逐字、门禁 key 名待对齐），不覆盖产品负责人写的三节。
- [x] 6.2 `config/freeze/exceptions.json` 定稿：声明 `(path, field, entry)` 三元组；`removed_value` 改为 `removed_value_sha256`（原文放本目录 `proposal.md`）；`audit.mode = repository_change` + `change_ref`；`pr_ref` 留空并注明未开 PR；补 `gate` 字段；会签状态与实际一致；`does_not_cover` 与 scope 对齐（只覆盖 synonyms 单条）。
- [x] 6.3 基线 rebase 到 `origin/main`（`77a755a036cc9c73f4856a40e819f0d7160a93ef`），`change_ref` 回填为 rebase 后的删除提交 `588dc7eef514a7cf102b17b0941a377052e3a000`。
- [x] 6.4 instructions:27 另立 (b) 类例外 `openspec/changes/remove-sales-instructions-jine-xiaoshoue/`（独立 exception_id、独立 change 目录、自己的 `approvals/` 两条待签记录），并在 `exceptions.json` 登记第二条；**本次不删除第 27 行**。
- [ ] 6.5 instructions:27 的删除：等双签齐备后由项目经理 / owner 放行，再执行删除并回填该条的 `change_ref`。

## Workflow follow-up

- 全部任务完成后运行 verify，再归档变更。
