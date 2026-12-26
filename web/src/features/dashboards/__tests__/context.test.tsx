import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { queryKeys } from '@/app/queries';
import { useIdentityStore } from '@/app/state/identity';
import type { CodePageContext } from '@/lib/api';
import { errorResponse } from '@/test/api-stub';
import { codeBackend } from '@/test/code-backend';
import { renderApp } from '@/test/utils';
import { type DashboardsBackendOptions, dashboardsBackend } from './backend';
import { makeDashboard, makeWidget, overview, overviewRunner } from './fixtures';

/** 工作区接口（含仪表盘的校验）打底，Genie Code 的对话接口在上。 */
function backend(options: DashboardsBackendOptions = {}) {
  const workspace = dashboardsBackend({ run: overviewRunner, ...options });
  const code = codeBackend({
    fallback: (request) =>
      workspace.handler(request) ??
      errorResponse(404, 'NOT_FOUND', `unexpected ${request.method} ${request.path}`),
  });
  return { workspace, code };
}

async function openPanel(user: ReturnType<typeof userEvent.setup>): Promise<void> {
  await user.click(await screen.findByRole('button', { name: 'Genie Code' }));
  await screen.findByRole('complementary', { name: 'Genie Code 面板' });
}

async function send(user: ReturnType<typeof userEvent.setup>, text: string): Promise<void> {
  await user.type(
    within(screen.getByRole('complementary', { name: 'Genie Code 面板' })).getByRole('textbox', {
      name: 'Genie Code 消息',
    }),
    `${text}{Enter}`,
  );
}

function sentContexts(requests: { path: string; body: unknown }[]): CodePageContext[] {
  return requests
    .filter((request) => request.path === '/api/v1/code/messages')
    .map((request) => (request.body as { context: CodePageContext }).context);
}

describe('仪表盘：页面上下文', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('未打开仪表盘：上下文带页面标识、标题与仪表盘清单', async () => {
    const user = userEvent.setup();
    const { code } = backend({
      dashboards: [overview(), makeDashboard({ id: 'other', title: '渠道分析' })],
    });
    renderApp({ initialEntries: ['/dashboards'] });
    await screen.findByRole('list', { name: '仪表盘' });
    await openPanel(user);

    await send(user, '帮我看看');

    await waitFor(() => expect(sentContexts(code.stub.requests)).toHaveLength(1));
    expect(sentContexts(code.stub.requests)[0]).toEqual({
      page: 'dashboards',
      title: '仪表盘',
      summary: {
        dashboards: [
          { id: 'overview', title: '经营总览', widgetCount: 6 },
          { id: 'other', title: '渠道分析', widgetCount: 0 },
        ],
      },
    });
    code.finish('completed');
  });

  it('打开仪表盘：上下文带标题、选中对象、组件清单与筛选器', async () => {
    const user = userEvent.setup();
    const { code } = backend({ dashboards: [overview()] });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });
    await openPanel(user);

    await send(user, '加一个趋势图');

    await waitFor(() => expect(sentContexts(code.stub.requests)).toHaveLength(1));
    expect(sentContexts(code.stub.requests)[0]).toEqual({
      page: 'dashboards',
      title: '经营总览',
      selection: { type: 'dashboard', id: 'overview' },
      summary: {
        dashboards: [{ id: 'overview', title: '经营总览', widgetCount: 6 }],
        widgets: [
          { id: 'w-metric', title: '订单数', type: 'metric' },
          { id: 'w-bar', title: '各区客户数', type: 'bar' },
          { id: 'w-line', title: '月度订单', type: 'line' },
          { id: 'w-area', title: '营收趋势', type: 'area' },
          { id: 'w-pie', title: '品类占比', type: 'pie' },
          { id: 'w-table', title: '订单明细', type: 'table' },
        ],
        filters: [{ name: 'region', label: '大区', type: 'text' }],
      },
    });
    code.finish('completed');
  });
});

describe('仪表盘：Genie Code 改动后的刷新', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('收到 dashboard 的资源变更事件：列表、当前仪表盘与组件数据一起刷新', async () => {
    const user = userEvent.setup();
    const { workspace, code } = backend({ dashboards: [overview()] });
    const { queryClient } = renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });
    const dataBefore = workspace.dataRequests.length;
    const listBefore = queryClient.getQueryState(queryKeys.dashboards)?.dataUpdatedAt;
    const detailBefore = queryClient.getQueryState(['dashboards', 'overview'])?.dataUpdatedAt;

    await openPanel(user);
    await send(user, '加一个指标卡');
    await waitFor(() => expect(sentContexts(code.stub.requests)).toHaveLength(1));

    // Genie Code 通过同一个后端动作改了仪表盘。
    workspace.dashboards[0].widgets.push(
      makeWidget({
        id: 'w-new',
        title: '新增指标',
        type: 'metric',
        sql: 'SELECT COUNT(*) AS n FROM sales.orders',
        mapping: { value: 'n' },
        layout: { x: 0, y: 12, w: 3, h: 2 },
      }),
    );
    code.emit('state_changed', {
      type: 'state_changed',
      resources: [{ type: 'dashboard', id: 'overview' }],
    });

    // 当前仪表盘与组件数据刷新：新组件出现并显示数据。
    const added = await screen.findByRole('region', { name: '新增指标' });
    expect(await within(added).findByText('52')).toBeInTheDocument();
    // 列表刷新：组件数跟着变。
    const list = await screen.findByRole('list', { name: '仪表盘' });
    await waitFor(() => expect(within(list).getByRole('listitem')).toHaveTextContent('7 个组件'));

    expect(workspace.dataRequests.length).toBeGreaterThan(dataBefore);
    expect(queryClient.getQueryState(queryKeys.dashboards)?.dataUpdatedAt).not.toBe(listBefore);
    expect(queryClient.getQueryState(['dashboards', 'overview'])?.dataUpdatedAt).not.toBe(
      detailBefore,
    );
    code.finish('completed');
  });
});
