import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type { ChatTurn } from '@/lib/api';
import { errorResponse, installFetch, type RecordedRequest } from '@/test/api-stub';
import { chatBackend } from '@/test/chat-backend';
import { chatEvent, chatTurn, sessionSummary, sqlResultEvent } from '@/test/chat-fixtures';
import { renderApp } from '@/test/utils';
import { firstOf, type WorkspaceData, workspaceHandler } from '@/test/workspace-backend';

const AGENTS = [{ id: 'sales', name: '销售分析', description: '订单与客户' }];
const BY_REGION_SQL = 'SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1';
const FOLLOWUPS = ['按月看趋势', '只看华东', '哪个品类最高？'];

const TURN = chatTurn({
  id: 'm1',
  question: '各地区客户数',
  events: [
    chatEvent('m1', 1, {
      type: 'sql_call',
      tool: 'run_sql',
      sql: BY_REGION_SQL,
      asset: '',
      params: {},
    }),
    sqlResultEvent('m1', 2),
    chatEvent('m1', 3, { type: 'text', text: '共 2 个地区' }),
  ],
  answer: '共 2 个地区',
});

interface BackendOptions {
  turn?: ChatTurn;
  dashboards?: WorkspaceData['dashboards'];
  followups?: readonly string[];
  fault?: (request: RecordedRequest) => Response | undefined;
}

/** 问数接口 + 工作区接口：会话里已有一轮带结果的问答。 */
function backend(options: BackendOptions = {}) {
  const chat = chatBackend({
    agents: AGENTS,
    sessions: [
      sessionSummary({
        id: 's1',
        title: '销售会话',
        entry: 'agent',
        agent_id: 'sales',
        agent_name: '销售分析',
        message_count: 1,
      }),
    ],
    turns: { s1: [options.turn ?? TURN] },
  });
  const workspace = workspaceHandler({
    dashboards: options.dashboards,
    followups: options.followups ?? FOLLOWUPS,
  });
  // 工作区接口只回答自己的路径，其余交给问数接口；故障注入在最外层，对两边都生效。
  const handler = firstOf(workspace.handler, chat.handler);
  const stub = installFetch((request) => options.fault?.(request) ?? handler(request));
  return { chat, workspace, stub };
}

async function openTurn(): Promise<void> {
  await screen.findByRole('textbox', { name: '提问' });
  await screen.findByRole('table');
}

async function openKeepDialog(user: ReturnType<typeof userEvent.setup>): Promise<HTMLElement> {
  await user.click(screen.getByRole('button', { name: '加入仪表盘' }));
  return screen.findByRole('dialog', { name: '加入仪表盘' });
}

describe('问数：把结果留在仪表盘上', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('加入已有仪表盘：按当前视图提交组件，成功后给出仪表盘链接', async () => {
    const user = userEvent.setup();
    const { stub } = backend();
    renderApp({ initialEntries: ['/chat?session=s1'] });
    await openTurn();

    const dialog = await openKeepDialog(user);
    expect(within(dialog).getByLabelText('组件标题')).toHaveValue('各地区客户数');
    expect(within(dialog).getByLabelText('组件类型')).toHaveValue('table');
    expect(await within(dialog).findByRole('radio', { name: '加入已有仪表盘' })).toBeChecked();
    expect(await within(dialog).findByLabelText('仪表盘')).toHaveValue('sample-sales-overview');

    await user.click(within(dialog).getByRole('button', { name: '加入' }));

    const kept = await screen.findByRole('link', { name: /销售总览/ });
    expect(kept).toHaveAttribute('href', expect.stringContaining('/dashboards'));
    expect(kept).toHaveAttribute('href', expect.stringContaining('sample-sales-overview'));
    const posted = stub.find((request) => request.method === 'POST');
    expect(posted?.path).toBe('/api/v1/chat/dashboards/sample-sales-overview/widgets');
    expect(posted?.body).toEqual({
      title: '各地区客户数',
      type: 'table',
      sql: BY_REGION_SQL,
      mapping: {},
    });
    // 仪表盘列表在成功后重新拉取。
    await waitFor(() =>
      expect(
        stub.count((request) => request.path === '/api/v1/dashboards' && request.method === 'GET'),
      ).toBeGreaterThanOrEqual(2),
    );
  });

  it('以图表视图加入：组件类型与字段映射取自当前图表', async () => {
    const user = userEvent.setup();
    const { stub } = backend();
    renderApp({ initialEntries: ['/chat?session=s1'] });
    await openTurn();

    await user.click(screen.getByRole('button', { name: '图表' }));
    const dialog = await openKeepDialog(user);
    expect(within(dialog).getByLabelText('组件类型')).toHaveValue('bar');
    await user.click(within(dialog).getByRole('button', { name: '加入' }));

    await waitFor(() => expect(stub.find((request) => request.method === 'POST')).toBeDefined());
    expect(stub.find((request) => request.method === 'POST')?.body).toMatchObject({
      type: 'bar',
      mapping: { x: 'region', y: 'n' },
    });
  });

  it('以饼图加入：映射用 category 与 value', async () => {
    const user = userEvent.setup();
    const { stub } = backend();
    renderApp({ initialEntries: ['/chat?session=s1'] });
    await openTurn();

    await user.click(screen.getByRole('button', { name: '图表' }));
    await user.click(screen.getByRole('button', { name: '饼图' }));
    const dialog = await openKeepDialog(user);
    await user.click(within(dialog).getByRole('button', { name: '加入' }));

    await waitFor(() => expect(stub.find((request) => request.method === 'POST')).toBeDefined());
    expect(stub.find((request) => request.method === 'POST')?.body).toMatchObject({
      type: 'pie',
      mapping: { category: 'region', value: 'n' },
    });
  });

  it('新建仪表盘：提交新名称，创建成功后直接打开该仪表盘', async () => {
    const user = userEvent.setup();
    const { stub } = backend();
    const { router } = renderApp({ initialEntries: ['/chat?session=s1'] });
    await openTurn();

    const dialog = await openKeepDialog(user);
    await user.click(await within(dialog).findByRole('radio', { name: '新建仪表盘' }));
    await user.type(within(dialog).getByLabelText('仪表盘名称'), '客户洞察');
    await user.click(within(dialog).getByRole('button', { name: '加入' }));

    await waitFor(() => expect(router.state.location.pathname).toBe('/dashboards'));
    expect(router.state.location.search).toEqual({ id: 'dash-1' });
    expect(screen.queryByRole('dialog', { name: '加入仪表盘' })).not.toBeInTheDocument();
    expect(await screen.findAllByText('客户洞察')).not.toHaveLength(0);
    const posted = stub.find((request) => request.method === 'POST');
    expect(posted?.path).toBe('/api/v1/chat/dashboards');
    expect(posted?.body).toEqual({
      dashboard_title: '客户洞察',
      title: '各地区客户数',
      type: 'table',
      sql: BY_REGION_SQL,
      mapping: {},
    });
  });

  it('还没有任何仪表盘：默认新建，且没有可加入的仪表盘', async () => {
    const user = userEvent.setup();
    backend({ dashboards: [] });
    renderApp({ initialEntries: ['/chat?session=s1'] });
    await openTurn();

    const dialog = await openKeepDialog(user);
    expect(await within(dialog).findByRole('radio', { name: '新建仪表盘' })).toBeChecked();
    expect(within(dialog).queryByRole('radio', { name: '加入已有仪表盘' })).not.toBeInTheDocument();
    expect(within(dialog).getByRole('button', { name: '加入' })).toBeDisabled();
    await user.type(within(dialog).getByLabelText('仪表盘名称'), '第一块仪表盘');
    expect(within(dialog).getByRole('button', { name: '加入' })).toBeEnabled();
  });

  it('取消：不创建任何组件，对话框关闭，结果留在原处', async () => {
    const user = userEvent.setup();
    const { stub } = backend();
    renderApp({ initialEntries: ['/chat?session=s1'] });
    await openTurn();

    const dialog = await openKeepDialog(user);
    await within(dialog).findByRole('radio', { name: '加入已有仪表盘' });
    await user.clear(within(dialog).getByLabelText('组件标题'));
    await user.type(within(dialog).getByLabelText('组件标题'), '改过的标题');
    await user.click(within(dialog).getByRole('button', { name: '取消' }));

    expect(screen.queryByRole('dialog', { name: '加入仪表盘' })).not.toBeInTheDocument();
    expect(stub.count((request) => request.path.startsWith('/api/v1/chat/dashboards'))).toBe(0);
    expect(screen.queryByRole('link', { name: /销售总览/ })).not.toBeInTheDocument();
    expect(screen.getByRole('table')).toBeInTheDocument();

    // 重新打开时从当前视图起头：取消前填的内容不带过来。
    const reopened = await openKeepDialog(user);
    expect(within(reopened).getByLabelText('组件标题')).toHaveValue('各地区客户数');
  });

  it('被拒绝时说明原因，对话框保持打开，没有仪表盘链接', async () => {
    const user = userEvent.setup();
    backend({
      fault: (request) =>
        request.method === 'POST' && request.path.startsWith('/api/v1/chat/dashboards')
          ? errorResponse(422, 'INVALID_QUERY', '组件查询必须是只读查询')
          : undefined,
    });
    renderApp({ initialEntries: ['/chat?session=s1'] });
    await openTurn();

    const dialog = await openKeepDialog(user);
    await within(dialog).findByRole('radio', { name: '加入已有仪表盘' });
    await user.click(within(dialog).getByRole('button', { name: '加入' }));

    expect(await within(dialog).findByRole('alert')).toHaveTextContent('组件查询必须是只读查询');
    expect(within(dialog).getByRole('button', { name: '加入' })).toBeInTheDocument();
    expect(screen.queryByRole('link', { name: /销售总览/ })).not.toBeInTheDocument();
  });

  it('查询失败的结果不提供加入仪表盘', async () => {
    backend({
      turn: chatTurn({
        id: 'm1',
        events: [
          sqlResultEvent('m1', 1, { error: '查询被拒绝', columns: [], rows: [], row_count: 0 }),
        ],
      }),
    });
    renderApp({ initialEntries: ['/chat?session=s1'] });

    expect(await screen.findByText(/查询被拒绝/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: '加入仪表盘' })).not.toBeInTheDocument();
  });
});

describe('问数：生成追问', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('按问题、SQL 与回答生成追问，点击后作为新的一轮发送', async () => {
    const user = userEvent.setup();
    const { stub } = backend();
    renderApp({ initialEntries: ['/chat?session=s1'] });
    await openTurn();

    await user.click(screen.getByRole('button', { name: '生成追问' }));

    const list = await screen.findByRole('list', { name: '追问' });
    expect(
      within(list)
        .getAllByRole('button')
        .map((button) => button.textContent),
    ).toEqual(FOLLOWUPS);
    const asked = stub.find((request) => request.path === '/api/v1/chat/followups');
    expect(asked?.body).toEqual({
      question: '各地区客户数',
      sql: BY_REGION_SQL,
      answer: '共 2 个地区',
    });

    await user.click(within(list).getByRole('button', { name: '只看华东' }));

    await waitFor(() => expect(screen.getAllByText('只看华东').length).toBeGreaterThanOrEqual(1));
    const sent = stub.find(
      (request) =>
        request.path === '/api/v1/chat/sessions/s1/messages' && request.method === 'POST',
    );
    expect(sent?.body).toEqual({ question: '只看华东' });
  });

  it('生成失败时说明原因，不显示追问', async () => {
    const user = userEvent.setup();
    backend({
      fault: (request) =>
        request.path === '/api/v1/chat/followups'
          ? errorResponse(500, 'ACTION_FAILED', '模型暂时不可用')
          : undefined,
    });
    renderApp({ initialEntries: ['/chat?session=s1'] });
    await openTurn();

    await user.click(screen.getByRole('button', { name: '生成追问' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('模型暂时不可用');
    expect(screen.queryByRole('list', { name: '追问' })).not.toBeInTheDocument();
  });

  it('没有完成的一轮不提供追问', async () => {
    backend({ turn: chatTurn({ id: 'm1', status: 'running', completed_at: null }) });
    renderApp({ initialEntries: ['/chat?session=s1'] });
    await screen.findByRole('textbox', { name: '提问' });
    await screen.findByText('各地区客户数');

    expect(screen.queryByRole('button', { name: '生成追问' })).not.toBeInTheDocument();
  });
});
