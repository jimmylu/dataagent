import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type { PolicyDocument } from '@/lib/api';
import { errorResponse, installFetch } from '@/test/api-stub';
import { renderApp } from '@/test/utils';
import { firstOf, SAMPLE_POLICY } from '@/test/workspace-backend';
import { governanceBackend, NAME_MESSAGE } from './backend';

const NOTICE = '演示级身份体系：策略编辑未接入真实认证，任何用户都可以编辑策略。';

function group(name: string): HTMLElement {
  return screen.getByRole('region', { name: `组 ${name}` });
}

function usersRegion(): HTMLElement {
  return screen.getByRole('region', { name: '用户' });
}

function userRow(userId: string): HTMLElement {
  const button = screen.getByRole('button', { name: `删除用户 ${userId}` });
  const row = button.closest('tr');
  if (!row) {
    throw new Error(`用户 ${userId} 不在表格里`);
  }
  return row;
}

function putCount(requests: { method: string; path: string }[]): number {
  return requests.filter((request) => request.method === 'PUT' && request.path === '/api/v1/policy')
    .length;
}

function lastSave(requests: { method: string; path: string; body: unknown }[]): {
  policy: PolicyDocument;
} {
  const request = [...requests]
    .reverse()
    .find((item) => item.method === 'PUT' && item.path === '/api/v1/policy');
  if (!request) {
    throw new Error('没有发出保存请求');
  }
  return request.body as { policy: PolicyDocument };
}

describe('治理：策略', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('显示演示级标注，并列出用户、所属组与每个组的表权限、行过滤和列掩码', async () => {
    governanceBackend();
    renderApp({ initialEntries: ['/governance'] });

    expect(await screen.findByText(NOTICE)).toBeInTheDocument();

    const users = await screen.findByRole('region', { name: '用户' });
    for (const header of ['用户', '所属组', '操作']) {
      expect(within(users).getByRole('columnheader', { name: header })).toBeInTheDocument();
    }
    const alice = userRow('alice');
    expect(within(alice).getByRole('checkbox', { name: 'alice 所属组 sales_all' })).toBeChecked();
    expect(within(alice).getByRole('checkbox', { name: 'alice 所属组 vip' })).not.toBeChecked();
    const carol = userRow('carol');
    expect(within(carol).getByRole('checkbox', { name: 'carol 所属组 sales_east' })).toBeChecked();
    expect(within(carol).getByRole('checkbox', { name: 'carol 所属组 vip' })).toBeChecked();

    const east = group('sales_east');
    expect(
      within(east).getByRole('button', { name: '移除表权限 sales.orders' }),
    ).toBeInTheDocument();
    expect(
      within(east).getByRole('button', { name: '移除表权限 sales.customers' }),
    ).toBeInTheDocument();
    expect(within(east).getByRole('textbox', { name: '行过滤 1 的表' })).toHaveValue(
      'sales.customers',
    );
    expect(within(east).getByRole('textbox', { name: '行过滤 1 的 SQL' })).toHaveValue(
      "region = 'east'",
    );
    expect(within(east).getByRole('textbox', { name: '列掩码 1 的表' })).toHaveValue(
      'sales.customers',
    );
    expect(within(east).getByRole('textbox', { name: '列掩码 1 的列' })).toHaveValue('phone');
    expect(within(east).getByRole('textbox', { name: '列掩码 1 的表达式' })).toHaveValue("'***'");

    // 没有未保存的更改时，保存不可用。
    expect(screen.getByRole('button', { name: '保存策略' })).toBeDisabled();
    expect(screen.queryByText('未保存更改')).not.toBeInTheDocument();
  });

  it('新增用户并保存：用户出现在列表里，保存请求带上新用户与所属组', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const users = await screen.findByRole('region', { name: '用户' });

    await user.type(within(users).getByRole('textbox', { name: '用户名' }), 'erin');
    await user.click(within(users).getByRole('checkbox', { name: '新用户所属组 vip' }));
    await user.click(within(users).getByRole('button', { name: '添加用户' }));

    expect(
      within(userRow('erin')).getByRole('checkbox', { name: 'erin 所属组 vip' }),
    ).toBeChecked();
    expect(
      within(userRow('erin')).getByRole('checkbox', { name: 'erin 所属组 no_access' }),
    ).not.toBeChecked();
    expect(screen.getByText('未保存更改')).toBeInTheDocument();
    // 草稿只在页面上，保存之前不发请求。
    expect(putCount(backend.stub.requests)).toBe(0);

    await user.click(screen.getByRole('button', { name: '保存策略' }));

    await waitFor(() => expect(putCount(backend.stub.requests)).toBe(1));
    expect(lastSave(backend.stub.requests).policy).toEqual({
      users: { ...SAMPLE_POLICY.users, erin: { groups: ['vip'] } },
      groups: SAMPLE_POLICY.groups,
    });
    expect(backend.policy.users.erin).toEqual({ groups: ['vip'] });
    expect(await screen.findByRole('status')).toHaveTextContent('已保存');
    expect(screen.queryByText('未保存更改')).not.toBeInTheDocument();
    // 用户仍然在列表里，输入框已清空。
    expect(userRow('erin')).toBeInTheDocument();
    expect(within(users).getByRole('textbox', { name: '用户名' })).toHaveValue('');
  });

  it('用户名重复：说明用户名已存在，不新增也不发请求', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const users = await screen.findByRole('region', { name: '用户' });

    await user.type(within(users).getByRole('textbox', { name: '用户名' }), 'alice');
    await user.click(within(users).getByRole('button', { name: '添加用户' }));

    expect(await within(users).findByText('用户名已存在：alice')).toBeInTheDocument();
    expect(within(users).getAllByRole('button', { name: '删除用户 alice' })).toHaveLength(1);
    expect(screen.queryByText('未保存更改')).not.toBeInTheDocument();
    expect(putCount(backend.stub.requests)).toBe(0);

    // 改成没被占用的名字后可以添加，提示随之消失。
    await user.clear(within(users).getByRole('textbox', { name: '用户名' }));
    await user.type(within(users).getByRole('textbox', { name: '用户名' }), 'erin');
    await user.click(within(users).getByRole('button', { name: '添加用户' }));

    expect(within(users).queryByText('用户名已存在：alice')).not.toBeInTheDocument();
    expect(userRow('erin')).toBeInTheDocument();
  });

  it('修改所属组并保存：保存请求带上新的组列表', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '用户' });

    await user.click(
      within(userRow('bob')).getByRole('checkbox', { name: 'bob 所属组 sales_east' }),
    );
    await user.click(
      within(userRow('bob')).getByRole('checkbox', { name: 'bob 所属组 sales_all' }),
    );
    expect(
      within(userRow('bob')).getByRole('checkbox', { name: 'bob 所属组 sales_east' }),
    ).not.toBeChecked();

    await user.click(screen.getByRole('button', { name: '保存策略' }));

    await waitFor(() => expect(putCount(backend.stub.requests)).toBe(1));
    expect(lastSave(backend.stub.requests).policy.users.bob).toEqual({ groups: ['sales_all'] });
    expect(backend.policy.users.bob).toEqual({ groups: ['sales_all'] });
  });

  it('删除用户并确认：用户从列表消失；取消则保留', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '用户' });

    await user.click(screen.getByRole('button', { name: '删除用户 carol' }));
    const dialog = await screen.findByRole('dialog', { name: '删除用户 carol' });
    // 对话框打开后焦点进入对话框，键盘可以直接操作。
    await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true));
    await user.click(within(dialog).getByRole('button', { name: '取消' }));
    expect(userRow('carol')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '删除用户 carol' }));
    await user.click(
      within(await screen.findByRole('dialog', { name: '删除用户 carol' })).getByRole('button', {
        name: '确认删除',
      }),
    );

    expect(await screen.findByText('未保存更改')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: '删除用户 carol' })).not.toBeInTheDocument();
    expect(putCount(backend.stub.requests)).toBe(0);

    await user.click(screen.getByRole('button', { name: '保存策略' }));
    await waitFor(() => expect(putCount(backend.stub.requests)).toBe(1));
    expect(lastSave(backend.stub.requests).policy.users).not.toHaveProperty('carol');
  });

  it('新增组并保存：组出现在列表里；重名时说明组已存在', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const groups = await screen.findByRole('region', { name: '组' });

    await user.type(within(groups).getByRole('textbox', { name: '组名' }), 'sales_all');
    await user.click(within(groups).getByRole('button', { name: '添加组' }));
    expect(await within(groups).findByText('组已存在：sales_all')).toBeInTheDocument();

    await user.clear(within(groups).getByRole('textbox', { name: '组名' }));
    await user.type(within(groups).getByRole('textbox', { name: '组名' }), 'analysts');
    await user.click(within(groups).getByRole('button', { name: '添加组' }));

    expect(await screen.findByRole('region', { name: '组 analysts' })).toBeInTheDocument();
    expect(within(groups).queryByText('组已存在：sales_all')).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '保存策略' }));
    await waitFor(() => expect(putCount(backend.stub.requests)).toBe(1));
    expect(lastSave(backend.stub.requests).policy.groups.analysts).toEqual({
      tables: [],
      row_filters: [],
      column_masks: [],
    });
  });

  it('删除组并确认：组从列表消失，成员同时被移出该组，保存通过', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '组' });

    await user.click(screen.getByRole('button', { name: '删除组 sales_east' }));
    const dialog = await screen.findByRole('dialog', { name: '删除组 sales_east' });
    await user.click(within(dialog).getByRole('button', { name: '确认删除' }));

    expect(await screen.findByText('未保存更改')).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: '组 sales_east' })).not.toBeInTheDocument();
    // 成员不再属于已删除的组：他们的所属组里不再有这个组，其余的组不受影响。
    for (const userId of ['bob', 'carol']) {
      expect(
        within(userRow(userId)).queryByRole('checkbox', { name: `${userId} 所属组 sales_east` }),
      ).not.toBeInTheDocument();
    }
    expect(
      within(userRow('carol')).getByRole('checkbox', { name: 'carol 所属组 vip' }),
    ).toBeChecked();
    expect(
      within(userRow('alice')).getByRole('checkbox', { name: 'alice 所属组 sales_all' }),
    ).toBeChecked();

    await user.click(screen.getByRole('button', { name: '保存策略' }));

    await waitFor(() => expect(putCount(backend.stub.requests)).toBe(1));
    expect(await screen.findByRole('status')).toHaveTextContent('已保存');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(screen.queryByText('组不存在：sales_east')).not.toBeInTheDocument();
    expect(backend.policy.groups).not.toHaveProperty('sales_east');
    expect(backend.policy.users.bob).toEqual({ groups: [] });
    expect(backend.policy.users.carol).toEqual({ groups: ['vip'] });
    expect(backend.policy.users.alice).toEqual({ groups: ['sales_all'] });
    expect(screen.queryByText('未保存更改')).not.toBeInTheDocument();
  });

  it('删除组的确认框：说明成员会同时被移出该组，并列出受影响的用户', async () => {
    const user = userEvent.setup();
    governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const groups = await screen.findByRole('region', { name: '组' });

    await user.click(screen.getByRole('button', { name: '删除组 sales_east' }));
    const dialog = await screen.findByRole('dialog', { name: '删除组 sales_east' });
    expect(dialog).toHaveAccessibleDescription(/会同时被移出这个组/);
    expect(dialog).toHaveAccessibleDescription(/\bbob\b/);
    expect(dialog).toHaveAccessibleDescription(/\bcarol\b/);
    // 不属于该组的用户不出现在说明里。
    expect(dialog).not.toHaveAccessibleDescription(/\b(alice|dave)\b/);

    await user.click(within(dialog).getByRole('button', { name: '取消' }));

    // 没有成员的组：说明里不列出任何用户，也就不提移出。
    await user.type(within(groups).getByRole('textbox', { name: '组名' }), 'analysts');
    await user.click(within(groups).getByRole('button', { name: '添加组' }));
    await user.click(await screen.findByRole('button', { name: '删除组 analysts' }));
    const empty = await screen.findByRole('dialog', { name: '删除组 analysts' });
    expect(empty).not.toHaveAccessibleDescription(/\b(alice|bob|carol|dave)\b/);
    expect(empty).not.toHaveAccessibleDescription(/移出/);
  });

  it('服务端策略里已有用户引用不存在的组：保存被拒并指出缺失的组，移出后保存成功', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend({
      policy: {
        users: { ...SAMPLE_POLICY.users, bob: { groups: ['sales_east', 'legacy'] } },
        groups: SAMPLE_POLICY.groups,
      },
    });
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '用户' });

    // 页面在这个用户上标出文档里没有的组。
    const missing = within(userRow('bob')).getByRole('checkbox', { name: 'bob 所属组 legacy' });
    expect(missing).toBeChecked();
    expect(missing.closest('label')).toHaveAttribute('title', expect.stringContaining('已不存在'));

    await user.click(
      within(userRow('bob')).getByRole('checkbox', { name: 'bob 所属组 sales_all' }),
    );
    await user.click(screen.getByRole('button', { name: '保存策略' }));

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('保存被拒绝');
    expect(within(userRow('bob')).getByText('组不存在：legacy')).toBeInTheDocument();
    // 现有策略不变，文档保持未保存。
    expect(backend.policy.users.bob).toEqual({ groups: ['sales_east', 'legacy'] });
    expect(putCount(backend.stub.requests)).toBe(1);
    expect(screen.getByText('未保存更改')).toBeInTheDocument();

    // 把用户从缺失的组里移出后，保存成功。
    await user.click(missing);
    await user.click(screen.getByRole('button', { name: '保存策略' }));

    await waitFor(() => expect(putCount(backend.stub.requests)).toBe(2));
    expect(await screen.findByRole('status')).toHaveTextContent('已保存');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(backend.policy.users.bob.groups).not.toContain('legacy');
    expect(backend.policy.users.bob.groups).toEqual(
      expect.arrayContaining(['sales_east', 'sales_all']),
    );
  });

  it('编辑表权限：添加与移除后保存，组的表权限更新', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const all = await screen.findByRole('region', { name: '组 sales_all' });

    await user.type(
      within(all).getByRole('textbox', { name: '为组 sales_all 添加表权限' }),
      'sales.customers{Enter}',
    );
    await user.click(within(all).getByRole('button', { name: '移除表权限 sales.*' }));

    expect(
      within(all).queryByRole('button', { name: '移除表权限 sales.*' }),
    ).not.toBeInTheDocument();
    expect(
      within(all).getByRole('button', { name: '移除表权限 sales.customers' }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '保存策略' }));
    await waitFor(() => expect(putCount(backend.stub.requests)).toBe(1));
    expect(lastSave(backend.stub.requests).policy.groups.sales_all.tables).toEqual([
      'sales.customers',
    ]);
  });

  it('编辑行过滤与列掩码：添加、修改与移除后保存，组的规则更新', async () => {
    const user = userEvent.setup({ delay: null });
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const vip = await screen.findByRole('region', { name: '组 vip' });
    const east = group('sales_east');

    await user.click(within(vip).getByRole('button', { name: '添加行过滤' }));
    await user.type(within(vip).getByRole('textbox', { name: '行过滤 2 的表' }), 'sales.orders');
    await user.type(within(vip).getByRole('textbox', { name: '行过滤 2 的 SQL' }), 'amount > 100');
    await user.click(within(vip).getByRole('button', { name: '添加列掩码' }));
    await user.type(within(vip).getByRole('textbox', { name: '列掩码 1 的表' }), 'sales.customers');
    await user.type(within(vip).getByRole('textbox', { name: '列掩码 1 的列' }), 'name');
    await user.type(within(vip).getByRole('textbox', { name: '列掩码 1 的表达式' }), "'REDACTED'");
    await user.click(within(east).getByRole('button', { name: '移除列掩码 1' }));
    await user.clear(within(east).getByRole('textbox', { name: '行过滤 1 的 SQL' }));
    await user.type(
      within(east).getByRole('textbox', { name: '行过滤 1 的 SQL' }),
      "region = 'west'",
    );

    await user.click(screen.getByRole('button', { name: '保存策略' }));

    await waitFor(() => expect(putCount(backend.stub.requests)).toBe(1));
    const saved = lastSave(backend.stub.requests).policy;
    expect(saved.groups.vip.row_filters).toEqual([
      { table: 'sales.customers', sql: "tier = 'A'" },
      { table: 'sales.orders', sql: 'amount > 100' },
    ]);
    expect(saved.groups.vip.column_masks).toEqual([
      { table: 'sales.customers', column: 'name', sql: "'REDACTED'" },
    ]);
    expect(saved.groups.sales_east.column_masks).toEqual([]);
    expect(saved.groups.sales_east.row_filters).toEqual([
      { table: 'sales.customers', sql: "region = 'west'" },
    ]);
  });

  it('规则里的必填项为空：保存被拦在本地，字段下显示原因，不发请求', async () => {
    const user = userEvent.setup({ delay: null });
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const vip = await screen.findByRole('region', { name: '组 vip' });

    await user.click(within(vip).getByRole('button', { name: '添加行过滤' }));
    await user.click(within(vip).getByRole('button', { name: '添加列掩码' }));
    await user.click(screen.getByRole('button', { name: '保存策略' }));

    const fields: [HTMLElement, string][] = [
      [within(vip).getByRole('textbox', { name: '行过滤 2 的表' }), '表不能为空'],
      [within(vip).getByRole('textbox', { name: '行过滤 2 的 SQL' }), 'SQL 表达式不能为空'],
      [within(vip).getByRole('textbox', { name: '列掩码 1 的表' }), '表不能为空'],
      [within(vip).getByRole('textbox', { name: '列掩码 1 的列' }), '列不能为空'],
      [within(vip).getByRole('textbox', { name: '列掩码 1 的表达式' }), 'SQL 表达式不能为空'],
    ];
    await waitFor(() => {
      for (const [field, message] of fields) {
        expect(field).toHaveAttribute('aria-invalid', 'true');
        expect(field).toHaveAccessibleDescription(message);
      }
    });
    expect(putCount(backend.stub.requests)).toBe(0);
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();

    // 填好之后错误消失，可以保存。
    await user.type(fields[0][0], 'sales.orders');
    await user.type(fields[1][0], 'amount > 100');
    await user.type(fields[2][0], 'sales.customers');
    await user.type(fields[3][0], 'name');
    await user.type(fields[4][0], "'***'");
    await waitFor(() => {
      for (const [field] of fields) {
        expect(field).toHaveAttribute('aria-invalid', 'false');
      }
    });

    await user.click(screen.getByRole('button', { name: '保存策略' }));
    await waitFor(() => expect(putCount(backend.stub.requests)).toBe(1));
    expect(backend.policy.groups.vip.row_filters).toEqual([
      { table: 'sales.customers', sql: "tier = 'A'" },
      { table: 'sales.orders', sql: 'amount > 100' },
    ]);
  });

  it('服务端指出的错误：表单一改就不再显示，不必等到下次保存', async () => {
    const user = userEvent.setup();
    governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const east = await screen.findByRole('region', { name: '组 sales_east' });

    const sql = within(east).getByRole('textbox', { name: '行过滤 1 的 SQL' });
    await user.clear(sql);
    await user.type(sql, 'SELECT 1');
    await user.click(screen.getByRole('button', { name: '保存策略' }));

    expect(await within(east).findByText('行过滤必须是合法的 SQL 表达式')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('保存被拒绝');

    await user.clear(sql);
    await user.type(sql, "region = 'west'");

    expect(sql).toHaveValue("region = 'west'");
    expect(within(east).queryByText('行过滤必须是合法的 SQL 表达式')).not.toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(screen.getByText('未保存更改')).toBeInTheDocument();
  });

  it('校验失败：422 的错误显示到字段级，策略不变，文档保持未保存', async () => {
    const user = userEvent.setup({ delay: null });
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const east = await screen.findByRole('region', { name: '组 sales_east' });
    const groups = screen.getByRole('region', { name: '组' });
    const users = usersRegion();

    // 行过滤不是合法 SQL；表权限引用不存在的表；组名与用户名不合法；列掩码引用不存在的列。
    const sql = within(east).getByRole('textbox', { name: '行过滤 1 的 SQL' });
    await user.clear(sql);
    await user.type(sql, 'SELECT 1');
    await user.type(
      within(east).getByRole('textbox', { name: '为组 sales_east 添加表权限' }),
      'sales.unknown{Enter}',
    );
    await user.type(within(groups).getByRole('textbox', { name: '组名' }), 'Bad Name');
    await user.click(within(groups).getByRole('button', { name: '添加组' }));
    await user.type(within(users).getByRole('textbox', { name: '用户名' }), 'Bad User');
    await user.click(within(users).getByRole('button', { name: '添加用户' }));
    await user.click(within(east).getByRole('button', { name: '添加列掩码' }));
    await user.type(
      within(east).getByRole('textbox', { name: '列掩码 2 的表' }),
      'sales.customers',
    );
    await user.type(within(east).getByRole('textbox', { name: '列掩码 2 的列' }), 'nope');
    await user.type(within(east).getByRole('textbox', { name: '列掩码 2 的表达式' }), "'***'");

    await user.click(screen.getByRole('button', { name: '保存策略' }));

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('保存被拒绝');
    expect(alert).toHaveTextContent('5 项校验未通过');

    expect(sql).toHaveAttribute('aria-invalid', 'true');
    expect(sql).toHaveAccessibleDescription('行过滤必须是合法的 SQL 表达式');
    expect(within(east).getByText('表不存在：sales.unknown')).toBeInTheDocument();
    expect(
      within(screen.getByRole('region', { name: '组 Bad Name' })).getByText(NAME_MESSAGE),
    ).toBeInTheDocument();
    expect(within(userRow('Bad User')).getByText(NAME_MESSAGE)).toBeInTheDocument();
    const column = within(east).getByRole('textbox', { name: '列掩码 2 的列' });
    expect(column).toHaveAttribute('aria-invalid', 'true');
    expect(column).toHaveAccessibleDescription('列不存在：sales.customers.nope');

    // 只保存了一次，现有策略不变，文档保持未保存。
    expect(putCount(backend.stub.requests)).toBe(1);
    expect(backend.policy).toEqual(SAMPLE_POLICY);
    expect(screen.getByText('未保存更改')).toBeInTheDocument();

    // 修正后再次保存（行过滤改成一个合法的新条件）：错误消失，策略更新。
    await user.clear(sql);
    await user.type(sql, "region = 'west'");
    await user.click(within(east).getByRole('button', { name: '移除表权限 sales.unknown' }));
    await user.click(screen.getByRole('button', { name: '删除组 Bad Name' }));
    await user.click(
      within(await screen.findByRole('dialog', { name: '删除组 Bad Name' })).getByRole('button', {
        name: '确认删除',
      }),
    );
    await user.click(screen.getByRole('button', { name: '删除用户 Bad User' }));
    await user.click(
      within(await screen.findByRole('dialog', { name: '删除用户 Bad User' })).getByRole('button', {
        name: '确认删除',
      }),
    );
    await user.click(within(east).getByRole('button', { name: '移除列掩码 2' }));
    await user.click(screen.getByRole('button', { name: '保存策略' }));

    await waitFor(() => expect(putCount(backend.stub.requests)).toBe(2));
    expect(await screen.findByRole('status')).toHaveTextContent('已保存');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(screen.queryByText(NAME_MESSAGE)).not.toBeInTheDocument();
    expect(screen.queryByText('表不存在：sales.unknown')).not.toBeInTheDocument();
    expect(screen.queryByText('列不存在：sales.customers.nope')).not.toBeInTheDocument();
    expect(backend.policy.groups.sales_east.row_filters).toEqual([
      { table: 'sales.customers', sql: "region = 'west'" },
    ]);
    expect(screen.queryByText('未保存更改')).not.toBeInTheDocument();
  });

  it('删掉出错的行之后，它的错误不再显示', async () => {
    const user = userEvent.setup();
    governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const east = await screen.findByRole('region', { name: '组 sales_east' });

    const expression = within(east).getByRole('textbox', { name: '列掩码 1 的表达式' });
    await user.clear(expression);
    await user.type(expression, 'SELECT 1');
    await user.click(screen.getByRole('button', { name: '保存策略' }));

    expect(await within(east).findByText('列掩码必须是合法的 SQL 表达式')).toBeInTheDocument();

    await user.click(within(east).getByRole('button', { name: '移除列掩码 1' }));

    expect(within(east).queryByText('列掩码必须是合法的 SQL 表达式')).not.toBeInTheDocument();
    expect(
      within(east).queryByRole('textbox', { name: '列掩码 1 的表达式' }),
    ).not.toBeInTheDocument();
    expect(screen.getByText('未保存更改')).toBeInTheDocument();
  });

  it('放弃更改：文档回到服务端的内容，不发请求', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    renderApp({ initialEntries: ['/governance'] });
    const users = await screen.findByRole('region', { name: '用户' });

    await user.type(within(users).getByRole('textbox', { name: '用户名' }), 'erin');
    await user.click(within(users).getByRole('button', { name: '添加用户' }));
    expect(screen.getByText('未保存更改')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '放弃更改' }));

    expect(screen.queryByRole('button', { name: '删除用户 erin' })).not.toBeInTheDocument();
    expect(screen.queryByText('未保存更改')).not.toBeInTheDocument();
    expect(putCount(backend.stub.requests)).toBe(0);
  });

  it('保存被拒绝但不是校验错误：显示原因（无权访问）', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    installFetch(
      firstOf(
        (request) =>
          request.method === 'PUT' && request.path === '/api/v1/policy'
            ? errorResponse(403, 'FORBIDDEN', 'no access to policy')
            : undefined,
        backend.handler,
      ),
    );
    renderApp({ initialEntries: ['/governance'] });
    const users = await screen.findByRole('region', { name: '用户' });

    await user.type(within(users).getByRole('textbox', { name: '用户名' }), 'erin');
    await user.click(within(users).getByRole('button', { name: '添加用户' }));
    await user.click(screen.getByRole('button', { name: '保存策略' }));

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('无权访问');
    expect(alert).toHaveTextContent('no access to policy');
    expect(screen.getByText('未保存更改')).toBeInTheDocument();
  });
});
