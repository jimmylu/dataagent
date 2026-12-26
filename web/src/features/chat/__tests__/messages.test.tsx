import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { chatBackend } from '@/test/chat-backend';
import { chatTurn, sessionSummary, sqlResultEvent } from '@/test/chat-fixtures';
import { renderApp } from '@/test/utils';

const AGENTS = [{ id: 'sales', name: '销售分析', description: '订单与客户' }];
const BY_REGION = 'SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1';
const TOP_CUSTOMERS =
  'SELECT name, SUM(amount) AS net_sales FROM sales.orders GROUP BY name ORDER BY net_sales DESC LIMIT :n';

/**
 * 一个 Genie One 会话 + 一条消息流。事件既推到流上，也记进服务端会话文档，
 * 与后端“流上事件与入库事件一致”的行为相同。
 */
function chatStreamBackend() {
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
    suggestions: [],
  });
}

async function openSession(user: ReturnType<typeof userEvent.setup>): Promise<void> {
  await user.click(await screen.findByRole('button', { name: '各地区客户数' }));
  await screen.findByRole('textbox', { name: '提问' });
}

async function ask(user: ReturnType<typeof userEvent.setup>, question: string): Promise<void> {
  await user.type(screen.getByRole('textbox', { name: '提问' }), `${question}{Enter}`);
}

function composer(): HTMLElement {
  return screen.getByRole('textbox', { name: '提问' });
}

/**
 * 轮次结束后本地轮次会让位给服务端的副本，DOM 节点会换一批；
 * 断言要重新查询，而不是拿住某个节点。
 */
async function expectText(text: string | RegExp): Promise<void> {
  await waitFor(() => expect(screen.getByText(text)).toBeInTheDocument());
}

describe('问数：消息区', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('文本在生成过程中增量显示，一轮结束后输入框恢复可用', async () => {
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    await ask(user, '按地区统计客户数');
    expect(composer()).toBeDisabled();

    backend.emit('text', { type: 'text', text: '共 ' });
    expect(await screen.findByText('共')).toBeInTheDocument();

    backend.emit('text', { type: 'text', text: '52 个客户' });
    expect(await screen.findByText('共 52 个客户')).toBeInTheDocument();

    backend.finish('completed');

    await waitFor(() => expect(composer()).toBeEnabled());
    await expectText('共 52 个客户');
    expect(screen.queryByRole('button', { name: '停止' })).not.toBeInTheDocument();
    // 问题与所用身份显示在这一轮上。
    await expectText('按地区统计客户数');
    await expectText('身份：alice');
  });

  it('命中的 agent：在它开始执行之前显示名称与标识', async () => {
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);
    await ask(user, '各地区客户数');

    backend.emit('agent', { type: 'agent', agent_id: 'sales', name: '销售分析' });
    await expectText('已委派给 销售分析');
    expect(screen.getByText('sales')).toBeInTheDocument();
    expect(screen.queryByText(BY_REGION)).not.toBeInTheDocument();

    backend.emit('sql_call', {
      type: 'sql_call',
      tool: 'run_sql',
      sql: BY_REGION,
      asset: '',
      params: {},
    });
    expect(await screen.findByText(BY_REGION)).toBeInTheDocument();
    backend.finish('completed');
  });

  it('调用可信资产：显示资产名称、参数与 SQL', async () => {
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);
    await ask(user, '前 3 个客户');

    backend.emit('sql_call', {
      type: 'sql_call',
      tool: 'run_trusted_asset',
      sql: TOP_CUSTOMERS,
      asset: 'top_customers',
      params: { n: 3 },
    });
    backend.finish('completed');

    await expectText('top_customers');
    await expectText('n=3');
    await expectText(TOP_CUSTOMERS);
  });

  it('路由未委派：会话不显示命中 agent', async () => {
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);
    await ask(user, '你好');

    backend.emit('text', { type: 'text', text: '你好，我是 Genie One' });
    backend.finish('completed');

    await expectText('你好，我是 Genie One');
    expect(screen.queryByText(/已委派给/)).not.toBeInTheDocument();
  });

  it('委派失败：显示无法委派的说明，不执行任何查询', async () => {
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);
    await ask(user, '各地区客户数');

    backend.emit('delegation_failed', { type: 'delegation_failed', agent_id: 'nope' });
    backend.emit('text', { type: 'text', text: '抱歉' });
    backend.finish('completed');

    await waitFor(() => expect(screen.getByText(/无法委派给/)).toHaveTextContent('nope'));
    expect(screen.queryByRole('table')).not.toBeInTheDocument();
  });

  it('SQL 调用与结果：显示 SQL，随后显示列名与结果行', async () => {
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);
    await ask(user, '各地区客户数');

    backend.emit('sql_call', {
      type: 'sql_call',
      tool: 'run_sql',
      sql: BY_REGION,
      asset: '',
      params: {},
    });
    expect(await screen.findByText(BY_REGION)).toBeInTheDocument();
    expect(screen.queryByRole('table')).not.toBeInTheDocument();

    backend.emit('sql_result', sqlResultEvent('m1', 2));
    const table = await screen.findByRole('table');
    // 轮次结束后表格来自服务端的副本，重新查询一次。
    await waitFor(() => expect(screen.getByRole('table')).toBeInTheDocument());
    expect(within(table).getByRole('columnheader', { name: 'region' })).toBeInTheDocument();
    expect(within(table).getByRole('columnheader', { name: 'n' })).toBeInTheDocument();
    expect(within(table).getByRole('cell', { name: 'east' })).toBeInTheDocument();
    expect(within(table).getByRole('cell', { name: '52' })).toBeInTheDocument();
    expect(within(table).getByRole('cell', { name: 'west' })).toBeInTheDocument();
    backend.finish('completed');
  });

  it('一轮多次查询：每次查询各自显示 SQL 与结果', async () => {
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);
    await ask(user, '各地区客户数');

    backend.emit('sql_call', {
      type: 'sql_call',
      tool: 'run_sql',
      sql: BY_REGION,
      asset: '',
      params: {},
    });
    backend.emit('sql_result', sqlResultEvent('m1', 2));
    backend.emit('sql_call', {
      type: 'sql_call',
      tool: 'run_sql',
      sql: 'SELECT COUNT(*) AS total FROM sales.orders',
      asset: '',
      params: {},
    });
    backend.emit(
      'sql_result',
      sqlResultEvent('m1', 4, {
        sql: 'SELECT COUNT(*) AS total FROM sales.orders',
        columns: ['total'],
        rows: [{ total: 128_430 }],
        row_count: 1,
      }),
    );
    backend.finish('completed');

    await waitFor(() => expect(screen.getAllByRole('table')).toHaveLength(2));
    expect(screen.getByText(BY_REGION)).toBeInTheDocument();
    expect(screen.getByText('SELECT COUNT(*) AS total FROM sales.orders')).toBeInTheDocument();
    expect(screen.getByRole('cell', { name: '128,430' })).toBeInTheDocument();
  });

  it('查询被拒绝或失败：显示错误信息，不显示结果表', async () => {
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);
    await ask(user, '删掉订单');

    backend.emit('sql_call', {
      type: 'sql_call',
      tool: 'run_sql',
      sql: 'DELETE FROM sales.orders',
      asset: '',
      params: {},
    });
    backend.emit(
      'sql_result',
      sqlResultEvent('m1', 2, {
        sql: 'DELETE FROM sales.orders',
        columns: [],
        rows: [],
        row_count: 0,
        error: 'ERROR: only SELECT statements are allowed',
      }),
    );
    backend.finish('completed');

    await expectText(/only SELECT statements are allowed/);
    expect(screen.queryByRole('table')).not.toBeInTheDocument();
  });

  it('轮次执行出错：显示错误信息并回到可输入状态，会话仍在', async () => {
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);
    await ask(user, '会失败的问题');

    backend.emit('error', { type: 'error', message: '本轮执行失败：模型不可用' });
    backend.finish('failed');

    await expectText('本轮执行失败：模型不可用');
    await waitFor(() => expect(composer()).toBeEnabled());
    expect(screen.getByRole('button', { name: '各地区客户数' })).toBeInTheDocument();
  });

  it('停止：已显示的内容保留，输入框恢复可用', async () => {
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);
    await ask(user, '各地区客户数');

    backend.emit('text', { type: 'text', text: '正在生成' });
    expect(await screen.findByText('正在生成')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '停止' }));
    await waitFor(() =>
      expect(
        backend.stub.count(
          (request) => request.method === 'POST' && request.path.endsWith('/stop'),
        ),
      ).toBe(1),
    );
    expect(backend.stub.find((request) => request.path.endsWith('/stop'))?.path).toBe(
      '/api/v1/chat/sessions/s1/messages/m1/stop',
    );

    backend.finish('stopped');

    await waitFor(() => expect(composer()).toBeEnabled());
    await expectText('正在生成');
    await expectText(/已停止/);
  });

  it('还没收到事件时点停止：向服务端要正在运行的那一轮', async () => {
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);
    await ask(user, '各地区客户数');

    await user.click(await screen.findByRole('button', { name: '停止' }));

    await waitFor(() =>
      expect(backend.stub.find((request) => request.path.endsWith('/stop'))?.path).toBe(
        '/api/v1/chat/sessions/s1/messages/m1/stop',
      ),
    );
    backend.finish('stopped');
  });

  it('按身份执行：消息上显示所用身份', async () => {
    useIdentityStore.setState({ userId: 'bob' });
    const user = userEvent.setup();
    const backend = chatStreamBackend();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);
    await ask(user, '各地区客户数');
    backend.emit('text', { type: 'text', text: '只有 east' });
    backend.finish('completed');

    await expectText('身份：bob');
  });

  it('历史轮次按事件日志回放', async () => {
    const backend = chatStreamBackend();
    backend.turnsOf('s1').push(
      chatTurn({
        id: 'm1',
        question: '各地区客户数',
        user_id: 'bob',
        status: 'completed',
        events: [
          { seq: 1, message_id: 'm1', type: 'agent', agent_id: 'sales', name: '销售分析' },
          {
            seq: 2,
            message_id: 'm1',
            type: 'sql_call',
            tool: 'run_sql',
            sql: BY_REGION,
            asset: '',
            params: {},
          },
          sqlResultEvent('m1', 3),
          { seq: 4, message_id: 'm1', type: 'text', text: '共 83 个客户' },
        ],
        answer: '共 83 个客户',
      }),
    );
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/chat'] });
    await openSession(user);

    await expectText('已委派给 销售分析');
    expect(screen.getByText(BY_REGION)).toBeInTheDocument();
    expect(screen.getByRole('cell', { name: 'east' })).toBeInTheDocument();
    expect(screen.getByText('共 83 个客户')).toBeInTheDocument();
    expect(screen.getByText('身份：bob')).toBeInTheDocument();
  });
});
