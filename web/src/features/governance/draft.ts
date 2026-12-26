import type { PolicyDocument } from '@/lib/api';

/** 深拷贝一份策略文档：草稿的每一处修改都不影响查询缓存里的那一份。 */
export function clonePolicy(policy: PolicyDocument): PolicyDocument {
  return {
    users: Object.fromEntries(
      Object.entries(policy.users).map(([userId, user]) => [userId, { groups: [...user.groups] }]),
    ),
    groups: Object.fromEntries(
      Object.entries(policy.groups).map(([name, group]) => [
        name,
        {
          tables: [...group.tables],
          row_filters: group.row_filters.map((rule) => ({ ...rule })),
          column_masks: group.column_masks.map((mask) => ({ ...mask })),
        },
      ]),
    ),
  };
}

/** 对象按键名排序后的 JSON：键的插入顺序不同、内容相同的两个文档得到同一个串。 */
function stable(value: unknown): string {
  if (Array.isArray(value)) {
    return `[${value.map(stable).join(',')}]`;
  }
  if (value !== null && typeof value === 'object') {
    const entries = Object.entries(value as Record<string, unknown>).sort(([a], [b]) =>
      a < b ? -1 : a > b ? 1 : 0,
    );
    return `{${entries.map(([key, item]) => `${JSON.stringify(key)}:${stable(item)}`).join(',')}}`;
  }
  return JSON.stringify(value) ?? 'null';
}

/** 文档的内容指纹：用来判断草稿与服务端是否一致，不受对象引用与键顺序影响。 */
export function policyKey(policy: PolicyDocument): string {
  return stable(policy);
}

export function isSamePolicy(a: PolicyDocument, b: PolicyDocument): boolean {
  return policyKey(a) === policyKey(b);
}

/** 组的显示顺序：新增的组排在已有组的后面。 */
export function orderedGroups(policy: PolicyDocument, member: readonly string[]): string[] {
  const known = Object.keys(policy.groups).filter((name) => member.includes(name));
  const unknown = member.filter((name) => !known.includes(name));
  return [...known, ...unknown];
}
