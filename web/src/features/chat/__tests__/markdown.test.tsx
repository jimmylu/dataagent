import { screen, waitFor, within } from '@testing-library/react';
import userEvent, { type UserEvent } from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { chatBackend } from '@/test/chat-backend';
import { chatTurn, sessionSummary } from '@/test/chat-fixtures';
import { renderApp } from '@/test/utils';

const SQL = 'SELECT region, COUNT(*) FROM sales.customers';

const ANSWER = [
  '## 结论',
  '',
  '- 华东客户最多',
  '- 华西客户最少',
  '',
  '| 地区 | 客户数 |',
  '| --- | --- |',
  '| east | 52 |',
  '',
  '```sql',
  SQL,
  '```',
  '',
  '```python',
  'print(1)',
  '```',
  '',
  '用 `run_sql` 工具执行。',
].join('\n');

function backendWithAnswer() {
  return chatBackend({
    agents: [{ id: 'sales', name: '销售分析', description: '订单与客户' }],
    sessions: [
      sessionSummary({
        id: 's1',
        title: '各地区客户数',
        entry: 'agent',
        agent_id: 'sales',
        agent_name: '销售分析',
        message_count: 1,
      }),
    ],
    turns: {
      s1: [
        chatTurn({
          id: 'm1',
          question: '各地区客户数',
          events: [{ seq: 1, message_id: 'm1', type: 'text', text: ANSWER }],
          answer: ANSWER,
        }),
      ],
    },
  });
}

async function openAnswer(): Promise<{ answer: HTMLElement; user: UserEvent }> {
  const user = userEvent.setup();
  renderApp({ initialEntries: ['/chat'] });
  await user.click(await screen.findByRole('button', { name: '各地区客户数' }));
  return { answer: await screen.findByRole('article'), user };
}

/**
 * jsdom 没有剪贴板；`userEvent.setup()` 会装一个自己的替身，所以这里的替身要在它之后安装。
 * 只替换浏览器 API，复制逻辑本身不打桩。
 */
function installClipboard(): { writeText: ReturnType<typeof vi.fn> } {
  const writeText = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
  return { writeText };
}

describe('问数：回答渲染', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  afterEach(() => {
    Reflect.deleteProperty(navigator, 'clipboard');
  });

  it('Markdown 按格式显示：标题、列表、表格、代码块，而不是原样输出符号', async () => {
    backendWithAnswer();
    const { answer } = await openAnswer();

    expect(within(answer).getByRole('heading', { name: '结论' })).toBeInTheDocument();
    expect(
      within(answer)
        .getAllByRole('listitem')
        .map((item) => item.textContent),
    ).toEqual(['华东客户最多', '华西客户最少']);
    const table = within(answer).getByRole('table');
    expect(within(table).getByRole('columnheader', { name: '地区' })).toBeInTheDocument();
    expect(within(table).getByRole('columnheader', { name: '客户数' })).toBeInTheDocument();
    expect(within(table).getByRole('cell', { name: 'east' })).toBeInTheDocument();
    expect(within(table).getByRole('cell', { name: '52' })).toBeInTheDocument();

    // 代码块与行内代码。
    expect(within(answer).getByText(SQL)).toBeInTheDocument();
    expect(within(answer).getByText('print(1)')).toBeInTheDocument();
    expect(within(answer).getByText('run_sql').tagName).toBe('CODE');

    // 原始符号不留在页面上。
    expect(answer.textContent).not.toContain('##');
    expect(answer.textContent).not.toContain('| 地区 |');
    expect(answer.textContent).not.toContain('```');
  });

  it('复制代码块：代码内容被复制到剪贴板', async () => {
    backendWithAnswer();
    const { answer, user } = await openAnswer();
    const { writeText } = installClipboard();

    const buttons = within(answer).getAllByRole('button', { name: '复制' });
    expect(buttons).toHaveLength(2);

    await user.click(buttons[0]);
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(SQL));
    expect(await within(answer).findByRole('button', { name: '已复制' })).toBeInTheDocument();

    // 每个代码块复制自己的内容。
    await user.click(within(answer).getAllByRole('button', { name: '复制' })[0]);
    await waitFor(() => expect(writeText).toHaveBeenCalledWith('print(1)'));
  });

  it('剪贴板不可用：不显示已复制，按钮保持可用', async () => {
    backendWithAnswer();
    const { answer, user } = await openAnswer();
    Reflect.deleteProperty(navigator, 'clipboard');

    await user.click(within(answer).getAllByRole('button', { name: '复制' })[0]);

    expect(within(answer).queryByRole('button', { name: '已复制' })).not.toBeInTheDocument();
    expect(within(answer).getAllByRole('button', { name: '复制' })).toHaveLength(2);
  });
});
