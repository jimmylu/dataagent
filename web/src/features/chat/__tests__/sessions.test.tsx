import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type { AgentSummary, ChatSessionSummary } from '@/lib/api';
import { errorResponse, installFetch, jsonResponse, type RecordedRequest } from '@/test/api-stub';
import { chatEvent, chatTurn, sessionDetail, sessionSummary } from '@/test/chat-fixtures';
import { renderApp } from '@/test/utils';

const AGENTS: AgentSummary[] = [
  { id: 'sales', name: '销售分析', description: '订单与客户' },
  { id: 'returns', name: '退货分析', description: '退货原因与趋势' },
];

interface ChatBackend {
  agents: AgentSummary[];
  sessions: ChatSessionSummary[];
}

/** 内存里的会话接口：列表、详情、新建、重命名、删除，形状按后端契约。 */
function chatBackend(initial: ChatBackend) {
  const state: ChatBackend = { agents: initial.agents, sessions: [...initial.sessions] };
  const detailOf = (session: ChatSessionSummary) =>
    sessionDetail(
      session,
      session.message_count === 0
        ? []
        : [
            chatTurn({
              id: `turn-${session.id}`,
              question: `${session.title || '未命名'} 的问题`,
              events: [
                chatEvent(`turn-${session.id}`, 1, {
                  type: 'text',
                  text: `${session.id} 的回答`,
                }),
              ],
              answer: `${session.id} 的回答`,
            }),
          ],
    );

  const stub = installFetch((request: RecordedRequest) => {
    const { method, path } = request;
    if (path === '/api/v1/agents') {
      return jsonResponse(state.agents);
    }
    if (path === '/api/v1/chat/sessions' && method === 'GET') {
      return jsonResponse(state.sessions);
    }
    if (path === '/api/v1/chat/sessions' && method === 'POST') {
      const body = request.body as {
        entry: 'one' | 'agent';
        agent_id: string | null;
        mode: string;
      };
      const created = sessionSummary({
        id: `s-${state.sessions.length + 1}`,
        title: '',
        entry: body.entry,
        agent_id: body.agent_id,
        agent_name: state.agents.find((agent) => agent.id === body.agent_id)?.name ?? null,
        mode: 'chat',
      });
      state.sessions = [created, ...state.sessions];
      return jsonResponse(created, 201);
    }
    if (path === '/api/v1/chat/suggestions') {
      return jsonResponse({ questions: ['各地区的订单数', '上个月的销售额'] });
    }
    const match = /^\/api\/v1\/chat\/sessions\/([^/]+)$/.exec(path);
    if (match) {
      const session = state.sessions.find((item) => item.id === match[1]);
      if (!session) {
        return errorResponse(404, 'NOT_FOUND', `unknown chat session: ${match[1]}`);
      }
      if (method === 'GET') {
        return jsonResponse(detailOf(session));
      }
      if (method === 'PATCH') {
        const body = request.body as { title?: string; mode?: 'chat' | 'agent' };
        Object.assign(session, body);
        return jsonResponse(session);
      }
      if (method === 'DELETE') {
        state.sessions = state.sessions.filter((item) => item.id !== session.id);
        return new Response(null, { status: 204 });
      }
    }
    return errorResponse(404, 'NOT_FOUND', `unexpected ${method} ${path}`);
  });
  return { state, stub };
}

async function sessionList() {
  return screen.findByRole('list', { name: '会话列表' });
}

describe('问数：会话列表', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('列出 Genie One 与可访问的 agent，新建会话后出现在列表并被选中', async () => {
    const user = userEvent.setup();
    const { stub } = chatBackend({ agents: AGENTS, sessions: [] });
    renderApp({ initialEntries: ['/chat'] });

    const entries = await screen.findByRole('radiogroup', { name: '选择入口' });
    expect(within(entries).getAllByRole('radio')).toHaveLength(3);
    expect(within(entries).getByRole('radio', { name: /Genie One/ })).toBeChecked();
    expect(within(entries).getByRole('radio', { name: /销售分析/ })).toBeInTheDocument();
    expect(within(entries).getByRole('radio', { name: /退货分析/ })).toBeInTheDocument();

    await user.click(within(entries).getByRole('radio', { name: /销售分析/ }));
    await user.click(screen.getByRole('button', { name: '新建会话' }));

    const created = stub.find((request) => request.method === 'POST');
    expect(created?.path).toBe('/api/v1/chat/sessions');
    expect(created?.body).toEqual({ entry: 'agent', agent_id: 'sales', mode: 'chat' });
    expect(created?.userId).toBe('alice');

    // 新会话出现在列表里并处于选中状态，主区域是它的空状态。
    const items = await within(await sessionList()).findAllByRole('listitem');
    expect(items).toHaveLength(1);
    expect(items[0]).toHaveAttribute('data-selected', 'true');
    expect(await screen.findByText('开始提问')).toBeInTheDocument();
  });

  it('没有可访问的 agent：说明 Genie One 暂时无法使用，不提供入口', async () => {
    chatBackend({ agents: [], sessions: [] });
    renderApp({ initialEntries: ['/chat'] });

    expect(await screen.findByText(/Genie One 暂时无法使用/)).toBeInTheDocument();
    expect(screen.queryByRole('radiogroup', { name: '选择入口' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: '新建会话' })).toBeDisabled();
  });

  it('打开已有会话：入口列表仍然显示，并标出该会话所属的入口', async () => {
    const user = userEvent.setup();
    chatBackend({
      agents: AGENTS,
      sessions: [
        sessionSummary({
          id: 's-agent',
          title: '销售会话',
          entry: 'agent',
          agent_id: 'sales',
          agent_name: '销售分析',
          message_count: 1,
        }),
      ],
    });
    renderApp({ initialEntries: ['/chat'] });

    await within(await sessionList()).findAllByRole('listitem');
    await user.click(screen.getByRole('button', { name: '销售会话' }));
    expect(await screen.findByText('s-agent 的回答')).toBeInTheDocument();

    const entries = screen.getByRole('radiogroup', { name: '选择入口' });
    expect(within(entries).getAllByRole('radio')).toHaveLength(3);
    expect(within(entries).getByRole('radio', { name: /销售分析/ })).toBeChecked();
    expect(within(entries).getByRole('radio', { name: /Genie One/ })).not.toBeChecked();
  });

  it('选中会话写入地址栏，刷新后回到该会话', async () => {
    const user = userEvent.setup();
    chatBackend({
      agents: AGENTS,
      sessions: [
        sessionSummary({ id: 'first', title: '第一个会话', message_count: 1 }),
        sessionSummary({ id: 'second', title: '第二个会话', message_count: 1 }),
      ],
    });
    const first = renderApp({ initialEntries: ['/chat'] });
    await within(await sessionList()).findAllByRole('listitem');

    await user.click(screen.getByRole('button', { name: '第二个会话' }));

    await waitFor(() => expect(first.router.state.location.search).toEqual({ session: 'second' }));
    expect(await screen.findByText('second 的回答')).toBeInTheDocument();

    // 刷新：按地址栏重新打开该会话。React 19 的卸载在一个微任务里完成，先等上一棵树的节点退场。
    first.unmount();
    await waitFor(() => expect(first.container).toBeEmptyDOMElement());
    renderApp({ initialEntries: ['/chat?session=second'] });

    // 每次重渲染都会换掉 Markdown 的节点，所以按当前查到的元素断言，而不是拿着第一次找到的那个。
    await waitFor(() => expect(screen.getByText('second 的回答')).toBeInTheDocument());
    expect(screen.queryByText('first 的回答')).not.toBeInTheDocument();
  });

  it('新建会话与删除选中的会话：地址栏同步', async () => {
    const user = userEvent.setup();
    chatBackend({ agents: AGENTS, sessions: [] });
    const { router } = renderApp({ initialEntries: ['/chat'] });

    const entries = await screen.findByRole('radiogroup', { name: '选择入口' });
    await user.click(within(entries).getByRole('radio', { name: /退货分析/ }));
    await user.click(screen.getByRole('button', { name: '新建会话' }));

    await waitFor(() => expect(router.state.location.search).toEqual({ session: 's-1' }));
    expect(await screen.findByText('开始提问')).toBeInTheDocument();

    await user.click(await screen.findByRole('button', { name: '删除会话 未命名会话' }));
    await user.click(screen.getByRole('button', { name: '确认删除' }));

    await waitFor(() => expect(router.state.location.search).toEqual({}));
  });

  it('会话按接口给出的最近更新顺序排列', async () => {
    chatBackend({
      agents: AGENTS,
      sessions: [
        sessionSummary({ id: 'newest', title: '最新的会话', updated_at: '2026-12-23T10:00:00Z' }),
        sessionSummary({ id: 'older', title: '较早的会话', updated_at: '2026-12-20T10:00:00Z' }),
      ],
    });
    renderApp({ initialEntries: ['/chat'] });

    const items = await within(await sessionList()).findAllByRole('listitem');
    expect(items.map((item) => item.textContent)).toEqual([
      expect.stringContaining('最新的会话'),
      expect.stringContaining('较早的会话'),
    ]);
  });

  it('切换会话：主区域显示所选会话的消息，输入框可输入', async () => {
    const user = userEvent.setup();
    chatBackend({
      agents: AGENTS,
      sessions: [
        sessionSummary({ id: 'first', title: '第一个会话', message_count: 1 }),
        sessionSummary({ id: 'second', title: '第二个会话', message_count: 1 }),
      ],
    });
    renderApp({ initialEntries: ['/chat'] });

    await within(await sessionList()).findAllByRole('listitem');
    await user.click(screen.getByRole('button', { name: '第二个会话' }));

    expect(await screen.findByText('second 的回答')).toBeInTheDocument();
    expect(screen.queryByText('first 的回答')).not.toBeInTheDocument();
    expect(screen.getByRole('textbox', { name: '提问' })).toBeEnabled();
  });

  it('重命名：会话列表显示新名称', async () => {
    const user = userEvent.setup();
    const { stub, state } = chatBackend({
      agents: AGENTS,
      sessions: [sessionSummary({ id: 'first', title: '旧名称' })],
    });
    renderApp({ initialEntries: ['/chat'] });

    await within(await sessionList()).findAllByRole('listitem');
    await user.click(screen.getByRole('button', { name: '重命名会话 旧名称' }));

    const input = screen.getByRole('textbox', { name: '会话名称' });
    await user.clear(input);
    await user.type(input, '华东客户');
    await user.click(screen.getByRole('button', { name: '保存' }));

    const list = await sessionList();
    await waitFor(() =>
      expect(within(list).getByRole('button', { name: '华东客户' })).toBeInTheDocument(),
    );
    expect(stub.find((request) => request.method === 'PATCH')?.body).toEqual({ title: '华东客户' });
    expect(state.sessions[0].title).toBe('华东客户');
    expect(screen.queryByRole('textbox', { name: '会话名称' })).not.toBeInTheDocument();
  });

  it('删除会话并确认：会话从列表消失，不再显示其消息', async () => {
    const user = userEvent.setup();
    const { stub } = chatBackend({
      agents: AGENTS,
      sessions: [
        sessionSummary({ id: 'keep', title: '保留的会话', message_count: 1 }),
        sessionSummary({ id: 'drop', title: '要删的会话', message_count: 1 }),
      ],
    });
    renderApp({ initialEntries: ['/chat'] });

    await within(await sessionList()).findAllByRole('listitem');
    await user.click(screen.getByRole('button', { name: '要删的会话' }));
    expect(await screen.findByText('drop 的回答')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '删除会话 要删的会话' }));
    // 未确认前不发请求。
    expect(stub.count((request) => request.method === 'DELETE')).toBe(0);
    await user.click(screen.getByRole('button', { name: '确认删除' }));

    const list = await sessionList();
    await waitFor(() => expect(within(list).getAllByRole('listitem')).toHaveLength(1));
    expect(within(list).queryByText('要删的会话')).not.toBeInTheDocument();
    expect(screen.queryByText('drop 的回答')).not.toBeInTheDocument();
    expect(stub.find((request) => request.method === 'DELETE')?.path).toBe(
      '/api/v1/chat/sessions/drop',
    );
  });

  it('取消删除：会话保留', async () => {
    const user = userEvent.setup();
    const { stub } = chatBackend({
      agents: AGENTS,
      sessions: [sessionSummary({ id: 'keep', title: '保留的会话' })],
    });
    renderApp({ initialEntries: ['/chat'] });

    await within(await sessionList()).findAllByRole('listitem');
    await user.click(screen.getByRole('button', { name: '删除会话 保留的会话' }));
    await user.click(screen.getByRole('button', { name: '取消' }));

    expect(within(await sessionList()).getAllByRole('listitem')).toHaveLength(1);
    expect(stub.count((request) => request.method === 'DELETE')).toBe(0);
  });

  it('刷新页面后会话与消息仍在（来自服务端）', async () => {
    chatBackend({
      agents: AGENTS,
      sessions: [sessionSummary({ id: 'kept', title: '保留的会话', message_count: 1 })],
    });
    const first = renderApp({ initialEntries: ['/chat'] });
    await within(await sessionList()).findAllByRole('listitem');
    first.unmount();

    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });
    await within(await sessionList()).findAllByRole('listitem');
    await user.click(screen.getByRole('button', { name: '保留的会话' }));

    expect(await screen.findByText('kept 的回答')).toBeInTheDocument();
  });
});
