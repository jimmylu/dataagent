import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type { AuditEntry } from '@/lib/api';
import { renderApp } from '@/test/utils';
import { governanceBackend } from './backend';

const ENTRIES: AuditEntry[] = [
  {
    id: 'a1',
    ts: '2026-12-25T03:00:00.000000Z',
    actor: { kind: 'genie-code', user_id: 'alice' },
    action: 'policy.grant_table',
    resource: { type: 'policy', id: null },
    result: 'success',
    summary: '授予组 vip 表权限 sales.customers',
  },
  {
    id: 'a2',
    ts: '2026-12-25T02:00:00.000000Z',
    actor: { kind: 'user', user_id: 'bob' },
    action: 'policy.save',
    resource: { type: 'policy', id: null },
    result: 'failure',
    summary: '2 项校验未通过',
  },
  {
    id: 'a3',
    ts: '2026-12-25T01:00:00.000000Z',
    actor: { kind: 'user', user_id: 'alice' },
    action: 'dashboard.add_widget',
    resource: { type: 'dashboard', id: 'd1' },
    result: 'success',
    summary: '添加组件 订单数',
  },
];

function actionColumn(region: HTMLElement): string[] {
  return within(region)
    .getAllByRole('row')
    .slice(1)
    .map((row) => within(row).getAllByRole('cell')[2].textContent ?? '');
}

describe('治理：审计日志', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('按时间倒序列出记录：时间、操作者（带用户 / Genie Code 徽标）、动作、资源、结果与摘要', async () => {
    governanceBackend({ audit: ENTRIES });
    renderApp({ initialEntries: ['/governance?tab=audit'] });

    const region = await screen.findByRole('region', { name: '审计日志' });
    await within(region).findByText('policy.grant_table');
    for (const header of ['时间', '操作者', '动作', '资源', '结果', '摘要']) {
      expect(within(region).getByRole('columnheader', { name: header })).toBeInTheDocument();
    }
    expect(actionColumn(region)).toEqual([
      'policy.grant_table',
      'policy.save',
      'dashboard.add_widget',
    ]);

    const first = within(region).getAllByRole('row')[1];
    expect(within(first).getByText('Genie Code')).toBeInTheDocument();
    expect(within(first).getByText('alice')).toBeInTheDocument();
    expect(within(first).getByText('成功')).toBeInTheDocument();
    expect(within(first).getByText('policy')).toBeInTheDocument();
    expect(within(first).getByText('授予组 vip 表权限 sales.customers')).toBeInTheDocument();
    expect(within(first).getAllByRole('cell')[0].textContent).toMatch(
      /^\d{4}-\d{2}-\d{2} \d{2}:\d{2}$/,
    );

    const second = within(region).getAllByRole('row')[2];
    expect(within(second).getByText('用户')).toBeInTheDocument();
    expect(within(second).getByText('bob')).toBeInTheDocument();
    expect(within(second).getByText('失败')).toBeInTheDocument();
    expect(within(second).getByText('2 项校验未通过')).toBeInTheDocument();
  });

  it('按操作者筛选：只看 Genie Code 的记录', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend({ audit: ENTRIES });
    renderApp({ initialEntries: ['/governance?tab=audit'] });
    const region = await screen.findByRole('region', { name: '审计日志' });
    await waitFor(() => expect(actionColumn(region)).toHaveLength(3));

    await user.selectOptions(
      within(region).getByRole('combobox', { name: '操作者类型' }),
      'genie-code',
    );

    await waitFor(() => expect(actionColumn(region)).toEqual(['policy.grant_table']));
    const request = [...backend.stub.requests]
      .reverse()
      .find((item) => item.path === '/api/v1/audit');
    expect(request?.search.get('actor_kind')).toBe('genie-code');
  });

  it('按结果筛选：只看失败的记录', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend({ audit: ENTRIES });
    renderApp({ initialEntries: ['/governance?tab=audit'] });
    const region = await screen.findByRole('region', { name: '审计日志' });
    await waitFor(() => expect(actionColumn(region)).toHaveLength(3));

    await user.selectOptions(within(region).getByRole('combobox', { name: '结果' }), 'failure');

    await waitFor(() => expect(actionColumn(region)).toEqual(['policy.save']));
    const request = [...backend.stub.requests]
      .reverse()
      .find((item) => item.path === '/api/v1/audit');
    expect(request?.search.get('result')).toBe('failure');
  });

  it('按用户、资源类型与条数筛选：回车或点应用后生效', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend({ audit: ENTRIES });
    renderApp({ initialEntries: ['/governance?tab=audit'] });
    const region = await screen.findByRole('region', { name: '审计日志' });
    await waitFor(() => expect(actionColumn(region)).toHaveLength(3));

    await user.type(within(region).getByRole('textbox', { name: '用户' }), 'alice');
    await user.selectOptions(within(region).getByRole('combobox', { name: '资源类型' }), 'policy');
    await user.click(within(region).getByRole('button', { name: '应用筛选' }));

    await waitFor(() => expect(actionColumn(region)).toEqual(['policy.grant_table']));
    const request = [...backend.stub.requests]
      .reverse()
      .find((item) => item.path === '/api/v1/audit');
    expect(request?.search.get('user_id')).toBe('alice');
    expect(request?.search.get('resource_type')).toBe('policy');

    await user.selectOptions(within(region).getByRole('combobox', { name: '资源类型' }), '');
    await user.clear(within(region).getByRole('textbox', { name: '用户' }));
    await user.clear(within(region).getByRole('spinbutton', { name: '条数' }));
    await user.type(within(region).getByRole('spinbutton', { name: '条数' }), '2{Enter}');

    await waitFor(() =>
      expect(actionColumn(region)).toEqual(['policy.grant_table', 'policy.save']),
    );
  });

  it('重置筛选：恢复全部记录', async () => {
    const user = userEvent.setup();
    governanceBackend({ audit: ENTRIES });
    renderApp({ initialEntries: ['/governance?tab=audit'] });
    const region = await screen.findByRole('region', { name: '审计日志' });
    await waitFor(() => expect(actionColumn(region)).toHaveLength(3));

    await user.selectOptions(within(region).getByRole('combobox', { name: '结果' }), 'failure');
    await waitFor(() => expect(actionColumn(region)).toEqual(['policy.save']));

    await user.click(within(region).getByRole('button', { name: '重置' }));

    await waitFor(() => expect(actionColumn(region)).toHaveLength(3));
    expect(within(region).getByRole('combobox', { name: '结果' })).toHaveValue('');
  });

  it('刷新：重新拉取审计记录', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend({ audit: ENTRIES });
    renderApp({ initialEntries: ['/governance?tab=audit'] });
    const region = await screen.findByRole('region', { name: '审计日志' });
    await waitFor(() => expect(actionColumn(region)).toHaveLength(3));
    const before = backend.stub.count((item) => item.path === '/api/v1/audit');

    await user.click(within(region).getByRole('button', { name: '刷新' }));

    await waitFor(() =>
      expect(backend.stub.count((item) => item.path === '/api/v1/audit')).toBeGreaterThan(before),
    );
  });

  it('没有匹配的记录：显示空状态', async () => {
    const user = userEvent.setup();
    governanceBackend({ audit: ENTRIES });
    renderApp({ initialEntries: ['/governance?tab=audit'] });
    const region = await screen.findByRole('region', { name: '审计日志' });
    await waitFor(() => expect(actionColumn(region)).toHaveLength(3));

    await user.type(within(region).getByRole('textbox', { name: '用户' }), 'nobody{Enter}');

    expect(await within(region).findByText('暂无审计记录')).toBeInTheDocument();
  });

  it('人工写操作被记录：保存策略后，审计日志新增该用户的记录', async () => {
    const user = userEvent.setup();
    governanceBackend({ audit: ENTRIES });
    renderApp({ initialEntries: ['/governance'] });
    const users = await screen.findByRole('region', { name: '用户' });

    await user.type(within(users).getByRole('textbox', { name: '用户名' }), 'erin');
    await user.click(within(users).getByRole('button', { name: '添加用户' }));
    await user.click(screen.getByRole('button', { name: '保存策略' }));
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('已保存'));

    await user.click(screen.getByRole('tab', { name: '审计日志' }));

    const region = await screen.findByRole('region', { name: '审计日志' });
    await waitFor(() => expect(actionColumn(region)[0]).toBe('policy.save'));
    const first = within(region).getAllByRole('row')[1];
    expect(within(first).getByText('用户')).toBeInTheDocument();
    expect(within(first).getByText('alice')).toBeInTheDocument();
    expect(within(first).getByText('成功')).toBeInTheDocument();
  });
});
