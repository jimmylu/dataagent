import { act, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { chatBackend } from '@/test/chat-backend';
import { chatEvent, chatTurn, sessionSummary } from '@/test/chat-fixtures';
import { renderApp } from '@/test/utils';

const AGENTS = [{ id: 'sales', name: '销售分析', description: '订单与客户' }];

/** 一个 Genie One 会话；bob 没有自己的会话（每个身份只看自己的会话）。 */
function backend() {
  return chatBackend({
    agents: AGENTS,
    sessions: [
      sessionSummary({
        id: 's1',
        title: '各地区客户数',
        entry: 'one',
        agent_id: null,
        agent_name: null,
      }),
    ],
    turns: {
      s1: [
        chatTurn({
          id: 'm0',
          question: '上一身份的问题',
          events: [chatEvent('m0', 1, { type: 'text', text: '上一身份的回答' })],
          answer: '上一身份的回答',
        }),
      ],
    },
    suggestions: [],
  });
}

function switchIdentity(userId: string): void {
  act(() => {
    useIdentityStore.getState().setUserId(userId);
  });
}

describe('问数：切换身份', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('选中会话时切换身份：不再选中该会话，不显示它的消息', async () => {
    backend();
    const { router } = renderApp({ initialEntries: ['/chat?session=s1'] });
    expect(await screen.findByText('上一身份的回答')).toBeInTheDocument();

    switchIdentity('bob');

    await waitFor(() => expect(router.state.location.search).toEqual({}));
    expect(screen.queryByText('上一身份的回答')).not.toBeInTheDocument();
    expect(screen.queryByText('上一身份的问题')).not.toBeInTheDocument();
    expect(screen.queryByRole('textbox', { name: '提问' })).not.toBeInTheDocument();
    expect(screen.getByRole('heading', { name: '新建会话' })).toBeInTheDocument();
  });

  it('生成过程中切换身份：不再出现上一身份的后续内容', async () => {
    const user = userEvent.setup();
    const chat = backend();
    const { router } = renderApp({ initialEntries: ['/chat?session=s1'] });
    await user.type(
      await screen.findByRole('textbox', { name: '提问' }),
      '按地区统计客户数{Enter}',
    );

    chat.emit('text', { type: 'text', text: '正在生成' });
    expect(await screen.findByText('正在生成')).toBeInTheDocument();

    switchIdentity('bob');

    chat.emit('text', { type: 'text', text: '后续内容' });
    chat.finish('completed');

    await waitFor(() => expect(router.state.location.search).toEqual({}));
    expect(screen.queryByText('后续内容')).not.toBeInTheDocument();
    expect(screen.queryByText('正在生成')).not.toBeInTheDocument();
    expect(screen.queryByRole('textbox', { name: '提问' })).not.toBeInTheDocument();
  });
});
