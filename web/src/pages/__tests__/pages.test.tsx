import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { sessionSummary } from '@/test/chat-fixtures';
import { renderApp } from '@/test/utils';

const AGENTS = [{ id: 'sales', name: '销售分析', description: '订单与客户' }];
const SESSIONS = [sessionSummary({ id: 's1', title: '销售总览', entry: 'one', agent_id: null })];

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

function pathOf(input: RequestInfo | URL): string {
  return typeof input === 'string' ? input : input.toString();
}

/** 问数页的会话列表区域：它的加载、失败与重试只影响这一块。 */
async function sessionRegion(): Promise<HTMLElement> {
  return screen.findByRole('region', { name: '会话' });
}

describe('占位页的数据区域', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('局部加载失败：该区域显示错误与重试，导航仍可操作', async () => {
    const user = userEvent.setup();
    vi.stubGlobal(
      'fetch',
      vi.fn<typeof fetch>(async () =>
        jsonResponse({ error: { code: 'HTTP_500', message: '查询引擎超时' } }, 500),
      ),
    );
    const { router } = renderApp({ initialEntries: ['/chat'] });

    const region = await sessionRegion();
    const alert = await within(region).findByRole('alert');
    expect(alert).toHaveTextContent('查询引擎超时');
    expect(within(alert).getByRole('button', { name: '重试' })).toBeInTheDocument();

    const nav = screen.getByRole('navigation', { name: '主导航' });
    await user.click(within(nav).getByRole('link', { name: '数据目录' }));
    await waitFor(() => expect(router.state.location.pathname).toBe('/catalog'));
  });

  it('重试成功：该区域显示数据，错误消失', async () => {
    const user = userEvent.setup();
    let sessionsOffline = true;
    vi.stubGlobal(
      'fetch',
      vi.fn<typeof fetch>(async (input) => {
        if (pathOf(input).startsWith('/api/v1/chat/sessions')) {
          if (sessionsOffline) {
            sessionsOffline = false;
            throw new TypeError('offline');
          }
          return jsonResponse(SESSIONS);
        }
        return jsonResponse(AGENTS);
      }),
    );
    renderApp({ initialEntries: ['/chat'] });

    const region = await sessionRegion();
    await within(region).findByRole('alert');
    await user.click(within(region).getByRole('button', { name: '重试' }));

    expect(await within(region).findByText('销售总览')).toBeInTheDocument();
    await waitFor(() => expect(within(region).queryByRole('alert')).not.toBeInTheDocument());
  });

  it('身份不存在：显示身份无效的说明，并可从错误区域切换身份', async () => {
    const user = userEvent.setup();
    vi.stubGlobal(
      'fetch',
      vi.fn<typeof fetch>(async (input, init) => {
        const userId = new Headers(init?.headers).get('X-User-Id');
        if (userId === 'mallory') {
          return jsonResponse({ error: { code: 'UNKNOWN_USER', message: 'unknown user' } }, 401);
        }
        return jsonResponse(pathOf(input).startsWith('/api/v1/agents') ? AGENTS : SESSIONS);
      }),
    );
    useIdentityStore.setState({ userId: 'mallory' });
    renderApp({ initialEntries: ['/chat'] });

    const region = await sessionRegion();
    const alert = await within(region).findByRole('alert');
    expect(alert).toHaveTextContent('身份无效');

    await user.click(within(alert).getByRole('button', { name: '当前身份：mallory' }));
    await user.click(await screen.findByRole('menuitem', { name: /^alice/ }));

    expect(await within(await sessionRegion()).findByText('销售总览')).toBeInTheDocument();
  });
});
