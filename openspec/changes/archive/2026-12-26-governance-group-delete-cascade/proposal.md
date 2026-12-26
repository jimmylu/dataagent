# Proposal

## Why

主规格 `governance` 的"组与数据规则"要求"删除组时 SHALL 把用户从该组移出"。动作层的 `policy.remove_group` 已经这样做，但治理页面的"删除组"只把组从表单里注销：表单里的用户仍然引用它，整表保存被服务端以"组不存在"拒绝，要逐个取消勾选才能保存。结果是人工在页面上删不掉有成员的组，只有动作路径（Genie Code、动作接口）会级联，"人机同一套动作"在这一个操作上不成立。

## What Changes

- 治理页面删除组时，连带把该组从表单中每个用户的所属组里移除；保存后这些用户的权限按剩余的组重新计算。
- 删除组的确认框改为说明成员会同时被移出该组，并列出受影响的用户。现有文案（"仍属于该组的用户会在保存时被指出，需要先把它们移出这个组"）与新行为相反。
- 级联只改表单里的草稿，不提前写服务端：与其他编辑一样，点"保存策略"后才整份提交，"放弃更改"仍能整体撤回。
- 不改后端：`policy.remove_group` 保持级联；整表保存仍然拒绝引用不存在的组。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

无。主规格已写明该行为，本次只让页面符合它，没有规格层面的变化；`.openspec.yaml` 已声明 `skip_specs: true`。

## Impact

- `web/src/features/governance/use-policy-form.ts`：`removeGroup` 增加对用户所属组的级联。
- `web/src/features/governance/groups-panel.tsx`：确认框文案，并列出受影响的用户。
- `web/src/features/governance/__tests__/policy.test.tsx`：改写"删除组"用例（现在断言的是旧行为）；补一条"服务端策略里已有用户引用不存在的组"的用例，保住"引用不存在的组时保存被拒、页面指出缺失的组"的覆盖。
- 后端、接口与依赖不变。
