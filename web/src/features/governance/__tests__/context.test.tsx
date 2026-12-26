import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type { CodePageContext } from '@/lib/api';
import { codeBackend } from '@/test/code-backend';
import { renderApp } from '@/test/utils';
import { governanceBackend } from './backend';

type User = ReturnType<typeof userEvent.setup>;

async function openPanel(user: User): Promise<void> {
  await user.click(await screen.findByRole('button', { name: 'Genie Code' }));
  await screen.findByRole('complementary', { name: 'Genie Code 面板' });
}

async function send(user: User, text: string): Promise<void> {
  const panel = screen.getByRole('complementary', { name: 'Genie Code 面板' });
  await user.type(
    within(panel).getByRole('textbox', { name: 'Genie Code 消息' }),
    `${text}{Enter}`,
  );
}

function sentContexts(requests: { path: string; body: unknown }[]): CodePageContext[] {
  return requests
    .filter((request) => request.path === '/api/v1/code/messages')
    .map((request) => (request.body as { context: CodePageContext }).context);
}

describe('治理：页面上下文与动作接入', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('消息带上治理页的上下文：页签、用户数与组数', async () => {
    const user = userEvent.setup();
    const code = codeBackend({ fallback: governanceBackend().fetchHandler });
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '用户' });
    await openPanel(user);

    await send(user, '把 bob 移到 vip 组');

    await waitFor(() => expect(sentContexts(code.stub.requests)).toHaveLength(1));
    expect(sentContexts(code.stub.requests)[0]).toEqual({
      page: 'governance',
      title: '策略',
      summary: { tab: 'policy', users: 4, groups: 4 },
    });
    code.finish('completed');
  });

  it('选中组并预览权限后：上下文带上选中对象与预览的用户和表', async () => {
    const user = userEvent.setup();
    const code = codeBackend({ fallback: governanceBackend().fetchHandler });
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '用户' });

    await user.click(screen.getByRole('button', { name: '选中组 vip' }));
    const preview = screen.getByRole('region', { name: '权限效果预览' });
    await user.selectOptions(within(preview).getByRole('combobox', { name: '预览用户' }), 'bob');
    await user.type(within(preview).getByRole('combobox', { name: '预览表' }), 'sales.customers');
    await user.click(within(preview).getByRole('button', { name: '预览效果' }));
    await within(preview).findByText('允许访问');

    await openPanel(user);
    await send(user, '给这个组加一条行过滤');

    await waitFor(() => expect(sentContexts(code.stub.requests)).toHaveLength(1));
    expect(sentContexts(code.stub.requests)[0]).toEqual({
      page: 'governance',
      title: '策略',
      selection: { type: 'policy_group', id: 'vip' },
      summary: {
        tab: 'policy',
        users: 4,
        groups: 4,
        preview: { user_id: 'bob', table: 'sales.customers' },
      },
    });
    code.finish('completed');
  });

  it('Genie Code 改动策略：页面重新拉取并显示新的组', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    const code = codeBackend({ fallback: backend.fetchHandler });
    renderApp({ initialEntries: ['/governance'] });
    await screen.findByRole('region', { name: '用户' });
    await openPanel(user);
    await send(user, '加一个 analysts 组');
    await waitFor(() => expect(sentContexts(code.stub.requests)).toHaveLength(1));

    backend.policy.groups.analysts = { tables: [], row_filters: [], column_masks: [] };
    code.emit('state_changed', {
      type: 'state_changed',
      resources: [{ type: 'policy', id: null }],
    });

    expect(await screen.findByRole('region', { name: '组 analysts' })).toBeInTheDocument();
    expect(screen.queryByText('未保存更改')).not.toBeInTheDocument();
    code.finish('completed');
  });

  it('有未保存更改时 Genie Code 改动策略：保留草稿并提示可以载入最新策略', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    const code = codeBackend({ fallback: backend.fetchHandler });
    renderApp({ initialEntries: ['/governance'] });
    const users = await screen.findByRole('region', { name: '用户' });
    await user.type(within(users).getByRole('textbox', { name: '用户名' }), 'erin');
    await user.click(within(users).getByRole('button', { name: '添加用户' }));

    await openPanel(user);
    await send(user, '加一个 analysts 组');
    await waitFor(() => expect(sentContexts(code.stub.requests)).toHaveLength(1));
    backend.policy.groups.analysts = { tables: [], row_filters: [], column_masks: [] };
    code.emit('state_changed', {
      type: 'state_changed',
      resources: [{ type: 'policy', id: null }],
    });

    expect(await screen.findByText(/服务端策略已变更/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '删除用户 erin' })).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: '组 analysts' })).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '载入最新策略' }));

    expect(await screen.findByRole('region', { name: '组 analysts' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: '删除用户 erin' })).not.toBeInTheDocument();
    expect(screen.queryByText(/服务端策略已变更/)).not.toBeInTheDocument();
    code.finish('completed');
  });

  it('Genie Code 写审计：审计列表重新拉取并出现新记录', async () => {
    const user = userEvent.setup();
    const backend = governanceBackend();
    const code = codeBackend({ fallback: backend.fetchHandler });
    renderApp({ initialEntries: ['/governance?tab=audit'] });
    const region = await screen.findByRole('region', { name: '审计日志' });
    await within(region).findByText('dashboard.add_widget');
    await openPanel(user);
    await send(user, '给 vip 组加一条行过滤');
    await waitFor(() => expect(sentContexts(code.stub.requests)).toHaveLength(1));

    backend.audit.unshift({
      id: 'a9',
      ts: '2026-12-25T05:00:00.000000Z',
      actor: { kind: 'genie-code', user_id: 'alice' },
      action: 'policy.add_row_filter',
      resource: { type: 'policy', id: null },
      result: 'success',
      summary: '为组 vip 添加行过滤 sales.customers：tier = A',
    });
    code.emit('state_changed', {
      type: 'state_changed',
      resources: [{ type: 'audit', id: null }],
    });

    expect(await within(region).findByText('policy.add_row_filter')).toBeInTheDocument();
    code.finish('completed');
  });
});
