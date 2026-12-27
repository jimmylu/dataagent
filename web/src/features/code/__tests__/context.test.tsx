import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { queryKeys } from '@/app/queries';
import { useIdentityStore } from '@/app/state/identity';
import type { CodeEvent, CodePageContext, CodeStep } from '@/lib/api';
import { chatBackend } from '@/test/chat-backend';
import { chatTurn, codeStep, codeTurn, sessionSummary } from '@/test/chat-fixtures';
import { codeBackend } from '@/test/code-backend';
import { renderApp } from '@/test/utils';
import { firstOf, workspaceHandler } from '@/test/workspace-backend';

const AGENTS = [{ id: 'sales', name: '销售分析', description: '订单与客户' }];

interface SentMessage {
  text: string;
  context: CodePageContext;
}

function stepEvent(turnId: string, seq: number, step: CodeStep): CodeEvent {
  return { seq, message_id: turnId, type: 'step', step };
}

/** 工作区接口在前，问数接口兜底：两个桩都只替换网络层。 */
function backend(options: Parameters<typeof codeBackend>[0] = {}) {
  const workspace = workspaceHandler();
  const chat = chatBackendWithSession();
  const fallback =
    options.fallback === chat.handler ? chat.handler : firstOf(workspace.handler, chat.handler);
  return { ...codeBackend({ ...options, fallback }), chat, workspace };
}

function chatBackendWithSession() {
  return chatBackend({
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
    suggestions: [],
  });
}

async function openPanel(user: ReturnType<typeof userEvent.setup>): Promise<HTMLElement> {
  await user.click(await screen.findByRole('button', { name: 'Genie Code' }));
  return screen.findByRole('complementary', { name: 'Genie Code 面板' });
}

function panel(): HTMLElement {
  return screen.getByRole('complementary', { name: 'Genie Code 面板' });
}

async function send(user: ReturnType<typeof userEvent.setup>, text: string): Promise<void> {
  await user.type(
    within(panel()).getByRole('textbox', { name: 'Genie Code 消息' }),
    `${text}{Enter}`,
  );
}

function sentMessages(requests: { path: string; body: unknown }[]): SentMessage[] {
  return requests
    .filter((request) => request.path === '/api/v1/code/messages')
    .map((request) => request.body as SentMessage);
}

interface PageCase {
  name: string;
  path: string;
  /** 页面数据到位后再发消息，上下文里才有摘要。 */
  ready: string;
  context: CodePageContext;
}

const PAGE_CASES: PageCase[] = [
  {
    name: '仪表盘',
    path: '/dashboards?id=sample-sales-overview',
    // 组件标题在仪表盘详情到达后才出现：这时摘要里的组件与筛选器也已经在。
    ready: '订单数',
    context: {
      page: 'dashboards',
      title: '销售总览',
      selection: { type: 'dashboard', id: 'sample-sales-overview' },
      summary: {
        dashboards: [{ id: 'sample-sales-overview', title: '销售总览', widgetCount: 2 }],
        widgets: [
          { id: 'orders', title: '订单数', type: 'metric' },
          { id: 'by-region', title: '各区客户数', type: 'bar' },
        ],
        filters: [{ name: 'region', label: '大区', type: 'text' }],
      },
    },
  },
  {
    name: 'SQL 工作区',
    path: '/sql?query=q-monthly-revenue',
    ready: '月度营收',
    context: {
      page: 'sql',
      title: '月度营收',
      selection: { type: 'query', id: 'q-monthly-revenue' },
      summary: {
        // 编辑器里当前的内容：选中已保存的查询后就是它的 SQL。
        sql: "SELECT strftime(order_date, '%Y-%m') AS month, SUM(amount) AS revenue FROM sales.orders GROUP BY 1",
        queries: [{ id: 'q-monthly-revenue', name: '月度营收' }],
      },
    },
  },
  {
    name: '数据目录',
    path: '/catalog?table=sales.orders',
    ready: 'sales.orders',
    context: {
      page: 'catalog',
      title: 'sales.orders',
      selection: { type: 'table', id: 'sales.orders' },
      summary: {
        tables: ['sales.orders', 'sales.customers', 'sales.products'],
      },
    },
  },
  {
    name: 'Agent 构建器',
    path: '/agents?id=sales',
    // 表单就绪后状态徽标才出现：这时正在编辑的 agent 与草稿摘要也已经在上下文里。
    ready: '已保存',
    context: {
      page: 'agents',
      title: '销售分析',
      selection: { type: 'agent', id: 'sales' },
      summary: {
        agents: [{ id: 'sales', name: '销售分析', accessible: true }],
        agent: {
          id: 'sales',
          name: '销售分析',
          source: 'saved',
          tables: ['sales.orders', 'sales.customers', 'sales.products'],
          example_count: 1,
          trusted_asset_count: 0,
          benchmark_count: 1,
          unsaved_changes: false,
        },
      },
    },
  },
  {
    name: '治理',
    path: '/governance?tab=audit',
    // 演示级标注来自策略数据：它出现时，摘要里的用户数与组数也已经在。
    ready: '演示级身份体系：策略编辑未接入真实认证，任何用户都可以编辑策略。',
    context: {
      page: 'governance',
      title: '审计日志',
      summary: { tab: 'audit', users: 4, groups: 4 },
    },
  },
];

describe('Genie Code：页面上下文', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('问数页：选中会话后，消息带上页面标识、页面标题、选中对象与资源摘要', async () => {
    const user = userEvent.setup();
    const chat = chatBackendWithSession();
    const code = backend({ fallback: chat.handler });
    renderApp({ initialEntries: ['/chat'] });
    await user.click(await screen.findByRole('button', { name: '销售会话' }));
    await screen.findByText('120 万');
    await openPanel(user);

    await send(user, '把结果改成柱状图');

    await waitFor(() => expect(sentMessages(code.stub.requests)).toHaveLength(1));
    expect(sentMessages(code.stub.requests)[0].context).toEqual({
      page: 'chat',
      title: '销售会话',
      selection: { type: 'chat_session', id: 's1' },
      // 最近一轮的问题与 SQL：Genie Code 靠它们把结果加入仪表盘、生成追问。
      summary: {
        entry: 'agent',
        agent_id: 'sales',
        mode: 'chat',
        turns: 1,
        last_question: '上个月的销售额',
        last_sql: null,
      },
    });
    code.finish('completed');
  });

  it.each(PAGE_CASES)('$name 页：消息带上该页面的上下文', async (testCase) => {
    const user = userEvent.setup();
    const code = backend();
    renderApp({ initialEntries: [testCase.path] });
    await screen.findAllByText(testCase.ready);
    await openPanel(user);

    await send(user, '帮我处理一下');

    await waitFor(() => expect(sentMessages(code.stub.requests)).toHaveLength(1));
    expect(sentMessages(code.stub.requests)[0].context).toEqual(testCase.context);
    code.finish('completed');
  });

  it('切换页面后发送消息：携带新页面的上下文，对话保持不变', async () => {
    const user = userEvent.setup();
    const code = backend();
    renderApp({ initialEntries: ['/dashboards'] });
    await screen.findAllByText('销售总览');
    await openPanel(user);

    await send(user, '第一个问题');
    await waitFor(() => expect(sentMessages(code.stub.requests)).toHaveLength(1));
    code.finish('completed');

    const nav = await screen.findByRole('navigation', { name: '主导航' });
    await user.click(within(nav).getByRole('link', { name: 'SQL 工作区' }));
    await screen.findAllByText('月度营收');

    await send(user, '第二个问题');
    await waitFor(() => expect(sentMessages(code.stub.requests)).toHaveLength(2));

    const messages = sentMessages(code.stub.requests);
    expect(messages[0].context.page).toBe('dashboards');
    expect(messages[1].context.page).toBe('sql');
    expect(messages[1].context.summary).toEqual({
      sql: '',
      queries: [{ id: 'q-monthly-revenue', name: '月度营收' }],
    });
    expect(within(panel()).getByText('第一个问题')).toBeInTheDocument();
    expect(within(panel()).getByText('第二个问题')).toBeInTheDocument();
    code.finish('completed');
  });
});

describe('Genie Code：资源失效', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('资源变更事件：问数会话的查询重新拉取', async () => {
    const user = userEvent.setup();
    const chat = chatBackendWithSession();
    const code = backend({ fallback: chat.handler });
    renderApp({ initialEntries: ['/chat'] });
    await screen.findByRole('list', { name: '会话列表' });
    const countSessions = (): number =>
      code.stub.count(
        (request) => request.method === 'GET' && request.path === '/api/v1/chat/sessions',
      );
    const before = countSessions();

    await openPanel(user);
    await send(user, '改一下');
    await waitFor(() => expect(sentMessages(code.stub.requests)).toHaveLength(1));

    code.emit('state_changed', { type: 'state_changed', resources: [{ type: 'chat', id: 's1' }] });

    await waitFor(() => expect(countSessions()).toBeGreaterThan(before));
    code.finish('completed');
  });

  it('资源变更事件：仪表盘列表重新拉取', async () => {
    const user = userEvent.setup();
    const code = backend();
    const { queryClient } = renderApp({ initialEntries: ['/dashboards'] });
    await screen.findAllByText('销售总览');
    const before = queryClient.getQueryState(queryKeys.dashboards)?.dataUpdatedAt ?? 0;
    await openPanel(user);
    await send(user, '加一个组件');
    await waitFor(() => expect(sentMessages(code.stub.requests)).toHaveLength(1));

    code.emit('state_changed', {
      type: 'state_changed',
      resources: [{ type: 'dashboard', id: 'dash-sales-overview' }],
    });

    await waitFor(() =>
      expect(queryClient.getQueryState(queryKeys.dashboards)?.dataUpdatedAt ?? 0).toBeGreaterThan(
        before,
      ),
    );
    code.finish('completed');
  });

  it('确认与撤销步骤：返回的变更使对应查询失效', async () => {
    const user = userEvent.setup();
    const pending = codeStep({
      id: 's1',
      action: 'dashboard.delete',
      page: 'dashboards',
      params: { dashboard_id: 'd1' },
      destructive: true,
      status: 'pending_confirmation',
      affected: [{ type: 'dashboard', id: 'd1' }],
      changes: [{ kind: 'dashboards', id: 'd1', tag: 's1' }],
    });
    backend({
      turns: [
        codeTurn({
          id: 't1',
          text: '删掉它',
          page: 'dashboards',
          events: [stepEvent('t1', 1, pending)],
          steps: [pending],
        }),
      ],
    });
    const { queryClient } = renderApp({ initialEntries: ['/dashboards'] });
    await screen.findAllByText('销售总览');
    const initial = queryClient.getQueryState(queryKeys.dashboards)?.dataUpdatedAt ?? 0;
    const opened = await openPanel(user);

    await user.click(await within(opened).findByRole('button', { name: '确认' }));

    await waitFor(() =>
      expect(queryClient.getQueryState(queryKeys.dashboards)?.dataUpdatedAt ?? 0).toBeGreaterThan(
        initial,
      ),
    );
    await waitFor(() => expect(within(opened).getByText('已完成')).toBeInTheDocument());
    expect(queryClient.getQueryState(queryKeys.dashboards)?.dataUpdatedAt).not.toBe(initial);

    const afterConfirm = queryClient.getQueryState(queryKeys.dashboards)?.dataUpdatedAt ?? 0;
    await user.click(within(opened).getByRole('button', { name: '撤销' }));

    await waitFor(() =>
      expect(queryClient.getQueryState(queryKeys.dashboards)?.dataUpdatedAt ?? 0).toBeGreaterThan(
        afterConfirm,
      ),
    );
    await waitFor(() => expect(within(opened).getByText('已撤销')).toBeInTheDocument());
    expect(queryClient.getQueryState(queryKeys.dashboards)?.dataUpdatedAt).not.toBe(afterConfirm);
  });
});

describe('Genie Code：步骤指向的对象', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('点击步骤里的对象引用：定位到该页面上的该对象', async () => {
    const user = userEvent.setup();
    const step = codeStep({
      id: 's1',
      action: 'dashboard.rename',
      page: 'dashboards',
      params: { dashboard_id: 'd1', title: '新名字' },
      status: 'done',
      summary: '重命名为 新名字',
      affected: [{ type: 'dashboard', id: 'd1' }],
      changes: [{ kind: 'dashboards', id: 'd1', tag: 's1' }],
      undoable: true,
    });
    backend({
      turns: [
        codeTurn({
          id: 't1',
          text: '改名',
          page: 'dashboards',
          events: [stepEvent('t1', 1, step)],
          steps: [step],
        }),
      ],
    });
    const { router } = renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);

    await user.click(await within(opened).findByRole('link', { name: 'dashboard d1' }));

    await waitFor(() => expect((router.state.location.search as { id?: string }).id).toBe('d1'));
    expect(router.state.location.pathname).toBe('/dashboards');
    expect(within(screen.getByRole('main')).getByText('d1')).toBeInTheDocument();
  });

  it('点击问数会话引用：打开问数页并选中该会话', async () => {
    const user = userEvent.setup();
    const chat = chatBackendWithSession();
    const step = codeStep({
      id: 's1',
      action: 'catalog.open_in_chat',
      page: 'catalog',
      params: { table: 'sales.orders' },
      status: 'done',
      summary: '从 sales.orders 打开问数会话',
      affected: [{ type: 'chat', id: 's1' }],
      changes: [{ kind: 'chats', id: 's1', tag: 's1' }],
      undoable: true,
    });
    backend({
      fallback: chat.handler,
      turns: [
        codeTurn({
          id: 't1',
          text: '用这张表问数',
          page: 'catalog',
          events: [stepEvent('t1', 1, step)],
          steps: [step],
        }),
      ],
    });
    const { router } = renderApp({ initialEntries: ['/catalog'] });
    const opened = await openPanel(user);

    await user.click(await within(opened).findByRole('link', { name: 'chat s1' }));

    await waitFor(() => expect(router.state.location.pathname).toBe('/chat'));
    expect((router.state.location.search as { session?: string }).session).toBe('s1');
    expect(await screen.findByText('120 万')).toBeInTheDocument();
  });
});
