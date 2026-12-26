# Tasks

所有实现任务遵循 TDD：先写失败的测试并确认失败原因正确，再写最小实现，再确认通过。

## 1. 删除组连带移出成员

- [x] 1.1 改写 `web/src/features/governance/__tests__/policy.test.tsx` 的"删除组并确认"用例为新行为：删除有成员的组 `sales_east` 并确认后，组从列表消失，`bob` 与 `carol` 的所属组里不再有它，点"保存策略"只发一次请求且被接受，后端策略里没有该组、两个用户的所属组里也没有它。先运行 `cd web && pnpm test src/features/governance/__tests__/policy.test.tsx`，确认它因保存仍被拒（"组不存在：sales_east"）而失败。
- [x] 1.2 在 `web/src/features/governance/use-policy-form.ts` 的 `removeGroup` 里，连带把该组从表单中每个用户的所属组里移除。验证：`cd web && pnpm test src/features/governance` 通过。
- [x] 1.3 补一条用例保住"引用不存在的组"的覆盖：用 `governanceBackend({ policy: … })` 造一份已有用户引用了不存在组的策略，页面在该用户上标出这个组，保存被拒并指出"组不存在：…"，取消勾选后保存成功。验证：`cd web && pnpm test src/features/governance` 通过。

## 2. 确认框文案

- [x] 2.1 先写失败的测试：打开"删除组 sales_east"的确认框，说明里写明成员会同时被移出该组，并列出 `bob` 与 `carol`；先添加一个没有成员的组再打开它的确认框，说明里不列出任何用户。运行 `cd web && pnpm test src/features/governance/__tests__/policy.test.tsx`，确认因说明仍是旧文案而失败。
- [x] 2.2 改 `web/src/features/governance/groups-panel.tsx`：确认框说明改为新行为，并从表单的用户里列出当前属于该组的用户。验证：`cd web && pnpm test src/features/governance` 通过。

## 3. 集成检查

- [x] 3.1 全量验证：`cd web && pnpm test && pnpm lint && pnpm build` 全部通过。

## Workflow follow-up

- 全部任务完成后运行 verify，再归档变更。
