import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { errorResponse } from '@/test/api-stub';
import { chatBackend } from '@/test/chat-backend';
import { chatTurn, sessionSummary } from '@/test/chat-fixtures';
import { renderApp } from '@/test/utils';

const AGENTS = [{ id: 'sales', name: '销售分析', description: '订单与客户' }];

function agentSession(mode: 'chat' | 'agent') {
  return sessionSummary({
    id: 's1',
    title: '销售会话',
    entry: 'agent',
    agent_id: 'sales',
    agent_name: '销售分析',
    mode,
    message_count: 1,
  });
}

const EARLIER_TURN = chatTurn({
  id: 'm1',
  question: '上个月的销售额',
  events: [{ seq: 1, message_id: 'm1', type: 'text', text: '上个月销售额 120 万' }],
  answer: '上个月销售额 120 万',
});

async function openSession(user: ReturnType<typeof userEvent.setup>): Promise<void> {
  await user.click(await screen.findByRole('button', { name: '销售会话' }));
  await screen.findByRole('textbox', { name: '提问' });
}

function modes(): HTMLElement {
  return screen.getByRole('radiogroup', { name: '模式' });
}

function questionBox(): HTMLElement {
  return screen.getByRole('textbox', { name: '提问' });
}

describe('问数：模式切换', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('Agent 会话默认 Chat 模式；切换到 Agent 模式后下一轮按新模式执行且保留上下文', async () => {
    const user = userEvent.setup();
    const backend = chatBackend({
      agents: AGENTS,
      sessions: [agentSession('chat')],
      turns: { s1: [EARLIER_TURN] },
    });
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    expect(within(modes()).getByRole('radio', { name: 'Chat' })).toBeChecked();
    expect(within(modes()).getByRole('radio', { name: 'Agent' })).not.toBeChecked();

    await user.click(within(modes()).getByRole('radio', { name: 'Agent' }));

    await waitFor(() =>
      expect(within(modes()).getByRole('radio', { name: 'Agent' })).toBeChecked(),
    );
    const patch = backend.stub.find((request) => request.method === 'PATCH');
    expect(patch?.path).toBe('/api/v1/chat/sessions/s1');
    expect(patch?.body).toEqual({ mode: 'agent' });
    expect(backend.session('s1')?.mode).toBe('agent');

    // 之前轮次的对话仍在；新的一轮在切换之后发出。
    expect(screen.getByText('上个月销售额 120 万')).toBeInTheDocument();
    await user.type(questionBox(), '按品类拆分{Enter}');
    await waitFor(() =>
      expect(
        backend.stub.count(
          (request) =>
            request.method === 'POST' && request.path === '/api/v1/chat/sessions/s1/messages',
        ),
      ).toBe(1),
    );
    const order = backend.stub.requests.map((request) => `${request.method} ${request.path}`);
    expect(order.indexOf('PATCH /api/v1/chat/sessions/s1')).toBeLessThan(
      order.indexOf('POST /api/v1/chat/sessions/s1/messages'),
    );
    expect(screen.getByText('上个月销售额 120 万')).toBeInTheDocument();
    backend.finish('completed');
  });

  it('切换回 Chat 模式：对话上下文仍然保留', async () => {
    const user = userEvent.setup();
    const backend = chatBackend({
      agents: AGENTS,
      sessions: [agentSession('agent')],
      turns: { s1: [EARLIER_TURN] },
    });
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    expect(within(modes()).getByRole('radio', { name: 'Agent' })).toBeChecked();
    await user.click(within(modes()).getByRole('radio', { name: 'Chat' }));

    await waitFor(() => expect(within(modes()).getByRole('radio', { name: 'Chat' })).toBeChecked());
    expect(backend.stub.find((request) => request.method === 'PATCH')?.body).toEqual({
      mode: 'chat',
    });
    expect(screen.getByText('上个月销售额 120 万')).toBeInTheDocument();
    expect(screen.getByText('上个月的销售额')).toBeInTheDocument();
  });

  it('Genie One 会话：显示固定使用路由模式，不提供切换', async () => {
    const user = userEvent.setup();
    chatBackend({
      agents: AGENTS,
      sessions: [
        sessionSummary({
          id: 's1',
          title: '路由会话',
          entry: 'one',
          agent_id: null,
          agent_name: null,
        }),
      ],
    });
    renderApp({ initialEntries: ['/chat'] });
    await user.click(await screen.findByRole('button', { name: '路由会话' }));

    expect(await screen.findByText(/Genie One 固定使用路由模式/)).toBeInTheDocument();
    expect(screen.queryByRole('radiogroup', { name: '模式' })).not.toBeInTheDocument();
  });

  it('切换失败：显示错误信息，模式保持不变', async () => {
    const user = userEvent.setup();
    chatBackend({
      agents: AGENTS,
      sessions: [agentSession('chat')],
      turns: { s1: [EARLIER_TURN] },
      fault: (request) =>
        request.method === 'PATCH' ? errorResponse(500, 'INTERNAL', '会话保存失败') : undefined,
    });
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    await user.click(within(modes()).getByRole('radio', { name: 'Agent' }));

    expect(await screen.findByText('会话保存失败')).toBeInTheDocument();
    expect(within(modes()).getByRole('radio', { name: 'Chat' })).toBeChecked();
    expect(within(modes()).getByRole('radio', { name: 'Agent' })).not.toBeChecked();
  });
});
