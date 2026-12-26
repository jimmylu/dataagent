import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { chatBackend } from '@/test/chat-backend';
import { chatTurn, sessionSummary } from '@/test/chat-fixtures';
import { renderApp } from '@/test/utils';

const AGENTS = [{ id: 'sales', name: '销售分析', description: '订单与客户' }];

const SUGGESTIONS = (entry: string | null, agentId: string | null): string[] => {
  if (entry === 'agent' && agentId === 'sales') {
    return ['上个月的销售额', '退货率最高的品类'];
  }
  if (entry === 'one') {
    return ['各地区的订单数'];
  }
  return [];
};

function emptyAgentSession() {
  return sessionSummary({
    id: 's1',
    title: '',
    entry: 'agent',
    agent_id: 'sales',
    agent_name: '销售分析',
  });
}

async function openSession(user: ReturnType<typeof userEvent.setup>, name = '未命名会话') {
  await user.click(await screen.findByRole('button', { name }));
  await screen.findByRole('textbox', { name: '提问' });
}

function suggestionList(): HTMLElement | null {
  return screen.queryByRole('list', { name: '推荐问题' });
}

describe('问数：推荐问题', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('没有任何消息的新会话：显示与所选入口相关的推荐问题', async () => {
    const user = userEvent.setup();
    const backend = chatBackend({
      agents: AGENTS,
      sessions: [emptyAgentSession()],
      suggestions: SUGGESTIONS,
    });
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    const list = await screen.findByRole('list', { name: '推荐问题' });
    expect(
      within(list)
        .getAllByRole('button')
        .map((button) => button.textContent),
    ).toEqual(['上个月的销售额', '退货率最高的品类']);

    const request = backend.stub.find((item) => item.path === '/api/v1/chat/suggestions');
    expect(request?.search.get('entry')).toBe('agent');
    expect(request?.search.get('agent_id')).toBe('sales');
  });

  it('点击推荐问题：作为新的一轮发送，推荐问题不再显示', async () => {
    const user = userEvent.setup();
    const backend = chatBackend({
      agents: AGENTS,
      sessions: [emptyAgentSession()],
      suggestions: SUGGESTIONS,
    });
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    await user.click(
      within(await screen.findByRole('list', { name: '推荐问题' })).getByRole('button', {
        name: '上个月的销售额',
      }),
    );

    await waitFor(() =>
      expect(
        backend.stub.find(
          (request) =>
            request.method === 'POST' && request.path === '/api/v1/chat/sessions/s1/messages',
        )?.body,
      ).toEqual({ question: '上个月的销售额' }),
    );
    expect(await screen.findByText('上个月的销售额')).toBeInTheDocument();
    expect(suggestionList()).not.toBeInTheDocument();
    backend.finish('completed');
  });

  it('Genie One 新会话：按 Genie One 入口取推荐问题', async () => {
    const user = userEvent.setup();
    const backend = chatBackend({
      agents: AGENTS,
      sessions: [
        sessionSummary({ id: 's1', title: '', entry: 'one', agent_id: null, agent_name: null }),
      ],
      suggestions: SUGGESTIONS,
    });
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    const list = await screen.findByRole('list', { name: '推荐问题' });
    expect(
      within(list)
        .getAllByRole('button')
        .map((button) => button.textContent),
    ).toEqual(['各地区的订单数']);
    const request = backend.stub.find((item) => item.path === '/api/v1/chat/suggestions');
    expect(request?.search.get('entry')).toBe('one');
    expect(request?.search.get('agent_id')).toBeNull();
  });

  it('已有消息的会话不显示推荐问题', async () => {
    const user = userEvent.setup();
    chatBackend({
      agents: AGENTS,
      sessions: [{ ...emptyAgentSession(), title: '销售会话', message_count: 1 }],
      turns: {
        s1: [
          chatTurn({
            id: 'm1',
            question: '上个月的销售额',
            events: [{ seq: 1, message_id: 'm1', type: 'text', text: '120 万' }],
            answer: '120 万',
          }),
        ],
      },
      suggestions: SUGGESTIONS,
    });
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user, '销售会话');

    expect(await screen.findByText('120 万')).toBeInTheDocument();
    expect(suggestionList()).not.toBeInTheDocument();
  });

  it('入口没有推荐问题：不显示推荐问题区块，空状态仍在', async () => {
    const user = userEvent.setup();
    chatBackend({
      agents: AGENTS,
      sessions: [emptyAgentSession()],
      suggestions: [],
    });
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    expect(await screen.findByText('开始提问')).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole('textbox', { name: '提问' })).toBeInTheDocument());
    expect(suggestionList()).not.toBeInTheDocument();
  });
});
