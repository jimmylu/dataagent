/**
 * 演示级身份清单（对应后端 config/users.yaml）。
 * 真实部署时由平台身份体系替代；这里只给顶部的身份切换器用。
 */
export interface DemoUser {
  id: string;
  hint: string;
}

export const DEFAULT_USER_ID = 'alice';

export const DEMO_USERS: readonly DemoUser[] = [
  { id: 'alice', hint: '销售负责人 · 全部数据' },
  { id: 'bob', hint: '华东销售 · 只看 east，联系电话脱敏' },
  { id: 'carol', hint: '华东大客户经理 · east ∪ A 类客户' },
  { id: 'dave', hint: '无数据权限（演示 403）' },
];

export function isDemoUser(userId: string): boolean {
  return DEMO_USERS.some((user) => user.id === userId);
}
