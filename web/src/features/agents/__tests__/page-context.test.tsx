import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type { CodePageContext } from '@/lib/api';
import { codeBackend } from '@/test/code-backend';
import { renderApp } from '@/test/utils';
import { agentsBackend, draftKey, draftOf, SALES } from '../test-backend';

const DRAFT_PATH = '/api/v1/agent-definitions/sales/draft';

interface SentMessage {
  text: string;
  context: CodePageContext;
}

async function openPanel(user: ReturnType<typeof userEvent.setup>): Promise<HTMLElement> {
  await user.click(await screen.findByRole('button', { name: 'Genie Code' }));
  return screen.findByRole('complementary', { name: 'Genie Code 面板' });
}

async function send(user: ReturnType<typeof userEvent.setup>, text: string): Promise<void> {
  await user.type(
    within(screen.getByRole('complementary', { name: 'Genie Code 面板' })).getByRole('textbox', {
      name: 'Genie Code 消息',
    }),
    `${text}{Enter}`,
  );
}

function sentMessages(requests: { path: string; body: unknown }[]): SentMessage[] {
  return requests
    .filter((request) => request.path === '/api/v1/code/messages')
    .map((request) => request.body as SentMessage);
}

describe('Agent 构建器：页面上下文与 Genie Code 的改动', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('发给 Genie Code 的上下文包含正在编辑的 agent 与草稿摘要', async () => {
    const user = userEvent.setup();
    const agents = agentsBackend({ definitions: [SALES] });
    agents.workspace.drafts.set(
      draftKey('alice', 'sales'),
      draftOf('alice', { ...SALES, name: '销售分析（草稿）' }),
    );
    const code = codeBackend({ fallback: agents.handler });
    renderApp({ initialEntries: ['/agents?id=sales'] });
    await screen.findByText('草稿');
    await openPanel(user);

    await send(user, '再加一个示例');

    await waitFor(() => expect(sentMessages(code.stub.requests)).toHaveLength(1));
    expect(sentMessages(code.stub.requests)[0].context).toEqual({
      page: 'agents',
      title: '销售分析（草稿）',
      selection: { type: 'agent', id: 'sales' },
      summary: {
        agents: [{ id: 'sales', name: '销售分析', accessible: true }],
        agent: {
          id: 'sales',
          name: '销售分析（草稿）',
          source: 'draft',
          tables: ['sales.orders', 'sales.customers'],
          example_count: 1,
          trusted_asset_count: 1,
          benchmark_count: 1,
          unsaved_changes: true,
        },
      },
    });
    code.finish('completed');
  });

  it('Genie Code 改写草稿：表单随之更新，且不会把草稿再写回去', async () => {
    const user = userEvent.setup();
    const agents = agentsBackend({ definitions: [SALES] });
    const code = codeBackend({ fallback: agents.handler });
    renderApp({ initialEntries: ['/agents?id=sales'] });
    await screen.findByText('已保存');
    await openPanel(user);
    await send(user, '加一个示例 SQL');
    await waitFor(() => expect(sentMessages(code.stub.requests)).toHaveLength(1));

    agents.workspace.drafts.set(
      draftKey('alice', 'sales'),
      draftOf('alice', {
        ...SALES,
        name: 'Genie Code 改的名字',
        example_sql: [
          ...SALES.example_sql,
          { question: '订单数', sql: 'SELECT COUNT(*) FROM sales.orders' },
        ],
      }),
    );
    code.emit('state_changed', {
      type: 'state_changed',
      resources: [{ type: 'agent_draft', id: 'sales' }],
    });

    await waitFor(() =>
      expect(screen.getByRole('textbox', { name: '名称' })).toHaveValue('Genie Code 改的名字'),
    );
    expect(screen.getByRole('textbox', { name: '示例 2 的问题' })).toHaveValue('订单数');
    expect(screen.getByText('有未保存的修改')).toBeInTheDocument();
    expect(
      code.stub.count((request) => request.method === 'PUT' && request.path === DRAFT_PATH),
    ).toBe(0);
    code.finish('completed');
  });

  it('Genie Code 保存定义：页面显示保存后的定义，不再有草稿', async () => {
    const user = userEvent.setup();
    const agents = agentsBackend({ definitions: [SALES] });
    agents.workspace.drafts.set(
      draftKey('alice', 'sales'),
      draftOf('alice', { ...SALES, name: '草稿里的名称' }),
    );
    const code = codeBackend({ fallback: agents.handler });
    renderApp({ initialEntries: ['/agents?id=sales'] });
    await screen.findByText('草稿');
    await openPanel(user);
    await send(user, '保存吧');
    await waitFor(() => expect(sentMessages(code.stub.requests)).toHaveLength(1));

    // agent.save：定义文件更新，草稿被移除。
    agents.workspace.definitions[0] = { ...SALES, name: 'Genie Code 保存的名字' };
    agents.workspace.drafts.delete(draftKey('alice', 'sales'));
    code.emit('state_changed', {
      type: 'state_changed',
      resources: [{ type: 'agent', id: 'sales' }],
    });

    await waitFor(() =>
      expect(screen.getByRole('textbox', { name: '名称' })).toHaveValue('Genie Code 保存的名字'),
    );
    await waitFor(() => expect(screen.getByText('已保存')).toBeInTheDocument());
    expect(screen.queryByText('有未保存的修改')).not.toBeInTheDocument();
    const table = screen.getByRole('table', { name: '已注册的 Agent' });
    expect(
      within(table).getByRole('button', { name: 'Genie Code 保存的名字' }),
    ).toBeInTheDocument();
    code.finish('completed');
  });
});
