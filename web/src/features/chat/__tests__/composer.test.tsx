import { fireEvent, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { type ChatBackend, chatBackend } from '@/test/chat-backend';
import { sessionSummary } from '@/test/chat-fixtures';
import { renderApp } from '@/test/utils';

const AGENTS = [{ id: 'sales', name: '销售分析', description: '订单与客户' }];

function backend(): ChatBackend {
  return chatBackend({
    agents: AGENTS,
    sessions: [
      sessionSummary({
        id: 's1',
        title: '销售会话',
        entry: 'agent',
        agent_id: 'sales',
        agent_name: '销售分析',
      }),
    ],
    suggestions: [],
  });
}

async function openSession(user: ReturnType<typeof userEvent.setup>): Promise<void> {
  await user.click(await screen.findByRole('button', { name: '销售会话' }));
  await screen.findByRole('textbox', { name: '提问' });
}

function questionBox(): HTMLElement {
  return screen.getByRole('textbox', { name: '提问' });
}

function sendButton(): HTMLElement {
  return screen.getByRole('button', { name: '发送' });
}

function sentQuestions(stub: ChatBackend['stub']): unknown[] {
  return stub.requests
    .filter(
      (request) =>
        request.method === 'POST' && request.path === '/api/v1/chat/sessions/s1/messages',
    )
    .map((request) => request.body);
}

describe('问数：提问输入', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('Enter 发送问题，输入框清空', async () => {
    const user = userEvent.setup();
    const chat = backend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    await user.type(questionBox(), '各地区客户数{Enter}');

    await waitFor(() => expect(sentQuestions(chat.stub)).toEqual([{ question: '各地区客户数' }]));
    expect(questionBox()).toHaveValue('');
    chat.finish('completed');
  });

  it('Shift+Enter 换行，不发送', async () => {
    const user = userEvent.setup();
    const chat = backend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    await user.type(questionBox(), '第一行{Shift>}{Enter}{/Shift}第二行');

    expect(questionBox()).toHaveValue('第一行\n第二行');
    expect(sentQuestions(chat.stub)).toEqual([]);
  });

  it('点击发送按钮发送，首尾空白被去掉', async () => {
    const user = userEvent.setup();
    const chat = backend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    await user.type(questionBox(), '  各地区客户数  ');
    await user.click(sendButton());

    await waitFor(() => expect(sentQuestions(chat.stub)).toEqual([{ question: '各地区客户数' }]));
    chat.finish('completed');
  });

  it('空内容或只有空白：发送按钮不可用，Enter 不发送', async () => {
    const user = userEvent.setup();
    const chat = backend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    expect(sendButton()).toBeDisabled();
    await user.click(sendButton());
    await user.type(questionBox(), '   {Enter}');

    expect(sentQuestions(chat.stub)).toEqual([]);
    expect(sendButton()).toBeDisabled();
  });

  it('输入法组字时按 Enter 不发送', async () => {
    const user = userEvent.setup();
    const chat = backend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    await user.type(questionBox(), '各地区');
    fireEvent.keyDown(questionBox(), { key: 'Enter', isComposing: true });

    expect(sentQuestions(chat.stub)).toEqual([]);
    expect(questionBox()).toHaveValue('各地区');
  });

  it('生成过程中：发送不可用、停止可用；一轮结束后恢复', async () => {
    const user = userEvent.setup();
    const chat = backend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    await user.type(questionBox(), '各地区客户数{Enter}');
    await waitFor(() => expect(sentQuestions(chat.stub)).toHaveLength(1));

    expect(sendButton()).toBeDisabled();
    expect(questionBox()).toBeDisabled();
    expect(screen.getByRole('button', { name: '停止' })).toBeEnabled();

    chat.finish('completed');

    await waitFor(() => expect(questionBox()).toBeEnabled());
    expect(screen.queryByRole('button', { name: '停止' })).not.toBeInTheDocument();
    await user.type(questionBox(), '再看退货');
    expect(sendButton()).toBeEnabled();
  });
});
