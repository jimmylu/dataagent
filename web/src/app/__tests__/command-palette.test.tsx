import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { useUiStore } from '@/app/state/ui';
import { installFetch, jsonResponse } from '@/test/api-stub';
import { renderApp } from '@/test/utils';
import { firstOf, workspaceHandler } from '@/test/workspace-backend';

const AGENTS = [{ id: 'sales', name: '销售分析', description: '订单与客户' }];

function options(): HTMLElement[] {
  return screen.queryAllByRole('option');
}

async function openPalette(user: ReturnType<typeof userEvent.setup>) {
  // 壳挂载后全局快捷键才生效。
  await screen.findByRole('navigation', { name: '主导航' });
  await user.keyboard('{Meta>}k{/Meta}');
  return screen.findByRole('combobox');
}

describe('命令面板', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
    // 界面状态存在模块级 store 里，用例之间要复位。
    useUiStore.setState({ sidebarCollapsed: false, codePanelOpen: false, commandOpen: false });
    // 问数页的 agent 与会话列表，以及面板里的表、查询、仪表盘与定义，都按后端契约给。
    installFetch(
      firstOf(workspaceHandler().handler, (request) => {
        if (request.path === '/api/v1/agents') {
          return jsonResponse(AGENTS);
        }
        if (request.path === '/api/v1/chat/sessions') {
          return jsonResponse([]);
        }
        return undefined;
      }),
    );
  });

  it('快捷键 ⌘K 打开面板，焦点在搜索框；再按一次关闭', async () => {
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });
    await screen.findByRole('navigation', { name: '主导航' });
    expect(screen.queryByRole('combobox')).not.toBeInTheDocument();

    const input = await openPalette(user);
    expect(input).toHaveFocus();

    await user.keyboard('{Meta>}k{/Meta}');
    await waitFor(() => expect(screen.queryByRole('combobox')).not.toBeInTheDocument());
  });

  it('Ctrl+K 同样能打开，Esc 关闭', async () => {
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });
    await screen.findByRole('navigation', { name: '主导航' });

    await user.keyboard('{Control>}k{/Control}');
    expect(await screen.findByRole('combobox')).toBeInTheDocument();

    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('combobox')).not.toBeInTheDocument());
  });

  it('顶栏的搜索按钮也能打开面板', async () => {
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });

    await user.click(await screen.findByRole('button', { name: /搜索或跳转/ }));

    expect(await screen.findByRole('combobox')).toHaveFocus();
  });

  it('默认列出六个产品面', async () => {
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });
    await openPalette(user);

    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByRole('option', { name: /问数/ })).toBeInTheDocument();
    expect(within(dialog).getByRole('option', { name: /SQL 工作区/ })).toBeInTheDocument();
    expect(within(dialog).getByRole('option', { name: /仪表盘/ })).toBeInTheDocument();
    expect(within(dialog).getByRole('option', { name: /数据目录/ })).toBeInTheDocument();
    expect(within(dialog).getByRole('option', { name: /Agent 构建器/ })).toBeInTheDocument();
    expect(within(dialog).getByRole('option', { name: /治理/ })).toBeInTheDocument();
  });

  it('搜索产品面并回车跳转，面板关闭', async () => {
    const user = userEvent.setup();
    const { router } = renderApp({ initialEntries: ['/chat'] });
    const input = await openPalette(user);

    await user.type(input, '数据目录');
    expect(options()).toHaveLength(1);

    await user.keyboard('{Enter}');

    await waitFor(() => expect(router.state.location.pathname).toBe('/catalog'));
    await waitFor(() => expect(screen.queryByRole('combobox')).not.toBeInTheDocument());
  });

  it('搜索表并回车跳转到该表', async () => {
    const user = userEvent.setup();
    const { router } = renderApp({ initialEntries: ['/chat'] });
    const input = await openPalette(user);

    await user.type(input, 'orders');
    expect(options()).toHaveLength(1);
    expect(options()[0]).toHaveTextContent('sales.orders');

    await user.keyboard('{Enter}');

    await waitFor(() => expect(router.state.location.pathname).toBe('/catalog'));
    expect(router.state.location.search).toEqual({ table: 'sales.orders' });
  });

  it('搜索查询、仪表盘与 agent 并跳转', async () => {
    const user = userEvent.setup();
    const { router } = renderApp({ initialEntries: ['/chat'] });

    let input = await openPalette(user);
    await user.type(input, '月度营收');
    await user.keyboard('{Enter}');
    await waitFor(() => expect(router.state.location.pathname).toBe('/sql'));
    expect(router.state.location.search).toEqual({ query: 'q-monthly-revenue' });

    input = await openPalette(user);
    await user.type(input, '销售总览');
    await user.keyboard('{Enter}');
    await waitFor(() => expect(router.state.location.pathname).toBe('/dashboards'));
    expect(router.state.location.search).toEqual({ id: 'sample-sales-overview' });

    input = await openPalette(user);
    await user.type(input, '销售分析');
    await user.keyboard('{Enter}');
    await waitFor(() => expect(router.state.location.pathname).toBe('/agents'));
    expect(router.state.location.search).toEqual({ id: 'sales' });
  });

  it('没有任何匹配时显示提示', async () => {
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });
    const input = await openPalette(user);

    await user.type(input, 'zzz-no-such-thing');

    expect(screen.getByText('没有匹配结果')).toBeInTheDocument();
    expect(options()).toHaveLength(0);
  });
});
