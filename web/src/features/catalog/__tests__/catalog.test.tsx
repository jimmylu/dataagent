import '@/features/sql/test-env';

import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type { CodePageContext } from '@/lib/api';
import { errorResponse, jsonResponse } from '@/test/api-stub';
import { codeBackend } from '@/test/code-backend';
import { renderApp } from '@/test/utils';
import { catalogBackend } from '../test-backend';

/** 表列表区域；等它的加载占位消失后再返回。 */
async function tableList(): Promise<HTMLElement> {
  const region = await screen.findByRole('region', { name: '数据表' });
  await within(region).findByText(/^\d+ 张$/);
  expect(within(region).queryByRole('status')).not.toBeInTheDocument();
  return region;
}

/** 表详情区域；等列信息（或错误）出现后再返回。 */
async function tableDetail(): Promise<HTMLElement> {
  const panel = await screen.findByRole('region', { name: '表详情' });
  await waitFor(() =>
    expect(
      within(panel).queryByRole('table', { name: '列' }) ?? within(panel).queryByRole('alert'),
    ).toBeInTheDocument(),
  );
  return panel;
}

function searchBox(): HTMLElement {
  return screen.getByRole('searchbox', { name: '检索表' });
}

beforeEach(() => {
  useIdentityStore.setState({ userId: 'alice' });
  window.sessionStorage.clear();
});

describe('数据目录：浏览与检索', () => {
  it('按库分组列出当前身份可访问的表，并显示注释与列数', async () => {
    catalogBackend();
    renderApp({ initialEntries: ['/catalog'] });

    const tables = await tableList();
    const sales = within(tables).getByRole('region', { name: '库 sales' });
    const ops = within(tables).getByRole('region', { name: '库 ops' });
    expect(within(sales).getAllByRole('listitem')).toHaveLength(2);
    expect(within(ops).getAllByRole('listitem')).toHaveLength(1);

    const orders = within(sales).getByRole('button', { name: /sales\.orders/ });
    expect(orders).toHaveTextContent('订单明细');
    expect(orders).toHaveTextContent('4 列');
  });

  it('不在权限内的表不出现在目录中，直接打开它显示无权访问', async () => {
    catalogBackend({ readable: (userId, table) => userId !== 'bob' || table !== 'ops.events' });
    useIdentityStore.setState({ userId: 'bob' });
    renderApp({ initialEntries: ['/catalog?table=ops.events'] });

    const tables = await tableList();
    expect(within(tables).queryByText('ops.events')).not.toBeInTheDocument();
    expect(within(tables).getByText('sales.orders')).toBeInTheDocument();

    const panel = await tableDetail();
    expect(await within(panel).findByRole('alert')).toHaveTextContent('无权访问');
  });

  it('按表名检索：只显示表名匹配的表', async () => {
    const user = userEvent.setup();
    const backend = catalogBackend();
    renderApp({ initialEntries: ['/catalog'] });
    const tables = await tableList();

    await user.type(searchBox(), 'orders');

    await waitFor(() => expect(within(tables).getAllByRole('listitem')).toHaveLength(1));
    expect(within(tables).queryByText('sales.customers')).not.toBeInTheDocument();
    expect(within(tables).getByText('sales.orders')).toBeInTheDocument();
    expect(within(tables).queryByText('ops.events')).not.toBeInTheDocument();
    expect(
      backend.stub.find(
        (request) =>
          request.path === '/api/v1/catalog/tables' && request.search.get('q') === 'orders',
      ),
    ).toBeDefined();
  });

  it('按列名或注释检索：显示包含该列或该注释的表', async () => {
    const user = userEvent.setup();
    catalogBackend();
    renderApp({ initialEntries: ['/catalog'] });
    const tables = await tableList();

    await user.type(searchBox(), 'phone');
    await waitFor(() => expect(within(tables).getAllByRole('listitem')).toHaveLength(1));
    expect(within(tables).queryByText('sales.orders')).not.toBeInTheDocument();
    expect(within(tables).getByText('sales.customers')).toBeInTheDocument();

    await user.clear(searchBox());
    await user.type(searchBox(), '系统事件');
    expect(await within(tables).findByText('ops.events')).toBeInTheDocument();
    expect(within(tables).queryByText('sales.customers')).not.toBeInTheDocument();
  });

  it('检索词没有匹配：显示没有匹配的提示', async () => {
    const user = userEvent.setup();
    catalogBackend();
    renderApp({ initialEntries: ['/catalog'] });
    await tableList();

    await user.type(searchBox(), 'zzz');

    expect(await screen.findByText('没有匹配的表')).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: '库 sales' })).not.toBeInTheDocument();
  });

  it('没有检索词且当前身份没有任何表权限：显示没有可访问的表', async () => {
    catalogBackend({ readable: () => false });
    renderApp({ initialEntries: ['/catalog'] });

    expect(await screen.findByText('没有可访问的表')).toBeInTheDocument();
  });
});

/** 样例响应：上限 20 行、返回 20 行；表的总行数由参数给出。 */
function sampleWithTotalRows(totalRows: number): void {
  const rows = Array.from({ length: 20 }, (_, index) => ({ id: index + 1 }));
  catalogBackend({
    fault: (request) =>
      request.path.endsWith('/sample')
        ? jsonResponse({
            table: 'sales.orders',
            limit: 20,
            columns: ['id'],
            rows,
            row_count: 20,
            total_rows: totalRows,
          })
        : undefined,
  });
}

describe('数据目录：表详情', () => {
  it('打开一张表：列出全部列、数据类型与注释', async () => {
    const user = userEvent.setup();
    catalogBackend();
    renderApp({ initialEntries: ['/catalog'] });
    const tables = await tableList();

    await user.click(within(tables).getByRole('button', { name: /sales\.orders/ }));

    const panel = await tableDetail();
    const columns = within(panel).getByRole('table', { name: '列' });
    expect(within(columns).getByRole('columnheader', { name: '列名' })).toBeInTheDocument();
    expect(within(columns).getByRole('columnheader', { name: '类型' })).toBeInTheDocument();
    expect(within(columns).getByRole('columnheader', { name: '注释' })).toBeInTheDocument();
    const row = within(columns).getByRole('row', { name: /customer_id/ });
    expect(row).toHaveTextContent('BIGINT');
    expect(row).toHaveTextContent('下单客户');
    // 表头加四列。
    expect(within(columns).getAllByRole('row')).toHaveLength(5);
  });

  it('地址里的表不存在：显示未找到', async () => {
    catalogBackend();
    renderApp({ initialEntries: ['/catalog?table=sales.missing'] });

    const panel = await tableDetail();
    expect(await within(panel).findByRole('alert')).toHaveTextContent('未找到');
  });

  it('查看样例行：样例遵守当前身份的行过滤与列掩码', async () => {
    catalogBackend();
    useIdentityStore.setState({ userId: 'bob' });
    renderApp({ initialEntries: ['/catalog?table=sales.customers'] });

    const sample = within(await tableDetail()).getByRole('region', { name: '样例行' });
    const table = await within(sample).findByRole('table');
    expect(within(table).getByRole('cell', { name: '华东客户' })).toBeInTheDocument();
    expect(within(table).getByRole('cell', { name: '***' })).toBeInTheDocument();
    expect(within(table).queryByText('华南客户')).not.toBeInTheDocument();
    expect(within(table).queryByText('13800000000')).not.toBeInTheDocument();
  });

  it('样例加载失败：显示错误信息，列信息仍然可见', async () => {
    catalogBackend({
      fault: (request) =>
        request.path.endsWith('/sample')
          ? errorResponse(500, 'QUERY_FAILED', 'database rejected the query: boom')
          : undefined,
    });
    renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    const panel = await tableDetail();
    const sample = within(panel).getByRole('region', { name: '样例行' });
    expect(await within(sample).findByRole('alert')).toHaveTextContent(
      'database rejected the query: boom',
    );
    expect(within(panel).getByRole('table', { name: '列' })).toBeInTheDocument();
    expect(within(panel).getByRole('row', { name: /order_date/ })).toBeInTheDocument();
  });

  it('达到样例上限：说明这是样例而非全量，并给出行数与上限', async () => {
    const rows = Array.from({ length: 20 }, (_, index) => ({ id: index + 1 }));
    catalogBackend({
      fault: (request) =>
        request.path.endsWith('/sample')
          ? jsonResponse({
              table: 'sales.orders',
              limit: 20,
              columns: ['id'],
              rows,
              row_count: 20,
              total_rows: 500,
            })
          : undefined,
    });
    renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    const sample = within(await tableDetail()).getByRole('region', { name: '样例行' });
    const note = await within(sample).findByText(/样例上限/);
    expect(note).toHaveTextContent('20 行');
    expect(note).toHaveTextContent('表中共有 500 行');
    expect(note).toHaveTextContent('不是全量');
    expect(within(sample).getAllByRole('row')).toHaveLength(21);
  });

  it('表的行数恰好等于样例上限：不显示达到上限的说明', async () => {
    sampleWithTotalRows(20);
    renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    const sample = within(await tableDetail()).getByRole('region', { name: '样例行' });
    const note = await within(sample).findByText(/样例 20 行/);
    expect(note).toHaveTextContent('上限 20 行');
    expect(note).not.toHaveTextContent('样例上限');
    expect(note).toHaveTextContent('不是全量');
  });

  it('表的行数超过样例上限：显示上限说明与表的行数', async () => {
    sampleWithTotalRows(21);
    renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    const sample = within(await tableDetail()).getByRole('region', { name: '样例行' });
    const note = await within(sample).findByText(/样例上限/);
    expect(note).toHaveTextContent('已显示 20 行');
    expect(note).toHaveTextContent('表中共有 21 行');
  });

  it('未达到样例上限：同样说明显示的是样例', async () => {
    catalogBackend();
    renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    const sample = within(await tableDetail()).getByRole('region', { name: '样例行' });
    const note = await within(sample).findByText(/样例 2 行/);
    expect(note).toHaveTextContent('上限 20 行');
    expect(note).toHaveTextContent('不是全量');
  });
});

describe('数据目录：从表跳到 SQL 与问数', () => {
  it('用 SQL 打开：SQL 工作区打开，编辑器预填对该表的查询', async () => {
    const user = userEvent.setup();
    catalogBackend();
    const { router } = renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    await user.click(await screen.findByRole('button', { name: '用 SQL 打开' }));

    await waitFor(() => expect(router.state.location.pathname).toBe('/sql'));
    const editor = await screen.findByRole('textbox', { name: 'SQL 编辑器' });
    expect(editor).toHaveTextContent('SELECT * FROM sales.orders LIMIT 100');
    // 交接只读一次。
    expect(window.sessionStorage.getItem('genie:sql-handoff')).toBeNull();
  });

  it('带着问题去问数：新建会话并打开问数页', async () => {
    const user = userEvent.setup();
    const backend = catalogBackend();
    const { router } = renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    await user.click(await screen.findByRole('button', { name: '生成推荐问题' }));
    const questions = await screen.findByRole('radiogroup', { name: '推荐问题' });
    expect(within(questions).getAllByRole('radio')).toHaveLength(3);
    await user.click(within(questions).getByRole('radio', { name: '各地区客户数？' }));
    await user.click(screen.getByRole('button', { name: '去问数' }));

    await waitFor(() => expect(router.state.location.pathname).toBe('/chat'));
    expect(router.state.location.search).toEqual({ session: 'chat-1', q: '各地区客户数？' });
    const ask = backend.stub.find(
      (request) => request.path === '/api/v1/catalog/tables/sales.orders/ask',
    );
    expect(ask?.body).toEqual({ question: '各地区客户数？' });
    expect(await screen.findByRole('heading', { name: '未命名会话' })).toBeInTheDocument();
    // 问题预填进输入框，由用户决定什么时候发送。
    expect(await screen.findByRole('textbox', { name: '提问' })).toHaveValue('各地区客户数？');
  });

  it('选择 agent 去问数：新建该 agent 的会话', async () => {
    const user = userEvent.setup();
    const backend = catalogBackend({
      agents: [
        { id: 'sales', name: '销售分析', description: '订单与客户' },
        { id: 'returns', name: '退货分析', description: '退货与退款' },
      ],
    });
    const { router } = renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    await user.click(await screen.findByRole('button', { name: '生成推荐问题' }));
    const questions = await screen.findByRole('radiogroup', { name: '推荐问题' });
    await user.click(within(questions).getByRole('radio', { name: '各地区客户数？' }));
    await user.selectOptions(await screen.findByLabelText('由谁回答'), 'returns');
    await user.click(screen.getByRole('button', { name: '去问数' }));

    await waitFor(() => expect(router.state.location.pathname).toBe('/chat'));
    const ask = backend.stub.find(
      (request) => request.path === '/api/v1/catalog/tables/sales.orders/ask',
    );
    expect(ask?.body).toEqual({ question: '各地区客户数？', agent_id: 'returns' });
    expect(backend.sessions.get('chat-1')).toMatchObject({
      entry: 'agent',
      agent_id: 'returns',
      agent_name: '退货分析',
    });
    expect(await screen.findByRole('textbox', { name: '提问' })).toHaveValue('各地区客户数？');
  });

  it('不选择 agent 去问数：新建 Genie One 会话', async () => {
    const user = userEvent.setup();
    const backend = catalogBackend();
    const { router } = renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    await user.click(await screen.findByRole('button', { name: '生成推荐问题' }));
    const questions = await screen.findByRole('radiogroup', { name: '推荐问题' });
    await user.click(within(questions).getByRole('radio', { name: '各地区客户数？' }));
    await user.click(screen.getByRole('button', { name: '去问数' }));

    await waitFor(() => expect(router.state.location.pathname).toBe('/chat'));
    const ask = backend.stub.find(
      (request) => request.path === '/api/v1/catalog/tables/sales.orders/ask',
    );
    expect(ask?.body).toEqual({ question: '各地区客户数？' });
    expect(backend.sessions.get('chat-1')).toMatchObject({ entry: 'one', agent_id: null });
  });

  it('不可访问的 agent 不出现在选择列表中', async () => {
    catalogBackend({ agents: [{ id: 'sales', name: '销售分析', description: '订单与客户' }] });
    renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    const picker = await screen.findByLabelText('由谁回答');
    expect(
      within(picker)
        .getAllByRole('option')
        .map((option) => option.textContent),
    ).toEqual(['自动（Genie One）', '销售分析']);
  });

  it('当前身份没有可访问的 agent：去问数入口不可用并说明原因', async () => {
    const user = userEvent.setup();
    const backend = catalogBackend({ agents: [] });
    renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    await user.click(await screen.findByRole('button', { name: '生成推荐问题' }));
    const questions = await screen.findByRole('radiogroup', { name: '推荐问题' });
    await user.click(within(questions).getByRole('radio', { name: '有多少订单？' }));

    const ask = screen.getByRole('button', { name: '去问数' });
    expect(ask).toBeDisabled();
    expect(screen.getByText('当前身份没有可访问的 agent，无法打开问数。')).toBeInTheDocument();
    await user.click(ask);
    expect(backend.stub.count((request) => request.path.endsWith('/ask'))).toBe(0);
  });

  it('生成推荐问题失败：显示后端给出的原因', async () => {
    const user = userEvent.setup();
    catalogBackend({
      fault: (request) =>
        request.path.endsWith('/questions')
          ? errorResponse(502, 'MODEL_ERROR', '模型暂时不可用')
          : undefined,
    });
    renderApp({ initialEntries: ['/catalog?table=sales.orders'] });

    await user.click(await screen.findByRole('button', { name: '生成推荐问题' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('模型暂时不可用');
    expect(screen.queryByRole('radiogroup', { name: '推荐问题' })).not.toBeInTheDocument();
  });
});

describe('数据目录：页面上下文', () => {
  it('发给 Genie Code 的上下文带上选中的表与当前检索词', async () => {
    const user = userEvent.setup();
    const backend = catalogBackend();
    const code = codeBackend({ fallback: backend.handler });
    renderApp({ initialEntries: ['/catalog?table=sales.orders'] });
    const tables = await tableList();
    await tableDetail();

    await user.type(searchBox(), 'orders');
    await waitFor(() => expect(within(tables).getAllByRole('listitem')).toHaveLength(1));
    expect(within(tables).queryByText('sales.customers')).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Genie Code' }));
    const panel = await screen.findByRole('complementary', { name: 'Genie Code 面板' });
    await user.type(within(panel).getByRole('textbox', { name: 'Genie Code 消息' }), '看看{Enter}');

    await waitFor(() =>
      expect(code.stub.count((request) => request.path === '/api/v1/code/messages')).toBe(1),
    );
    const sent = code.stub.find((request) => request.path === '/api/v1/code/messages')?.body as {
      context: CodePageContext;
    };
    expect(sent.context).toEqual({
      page: 'catalog',
      title: 'sales.orders',
      selection: { type: 'table', id: 'sales.orders' },
      summary: { tables: ['sales.orders'], search: 'orders' },
    });
    code.finish('completed');
  });
});

describe('数据目录：与 Genie Code 同一批动作', () => {
  it('state_changed 的 table 资源：表列表与表详情重新拉取', async () => {
    const user = userEvent.setup();
    const backend = catalogBackend();
    const code = codeBackend({ fallback: backend.handler });
    renderApp({ initialEntries: ['/catalog?table=sales.orders'] });
    await tableList();
    await tableDetail();

    const countList = (): number =>
      code.stub.count(
        (request) =>
          request.method === 'GET' &&
          request.path === '/api/v1/catalog/tables' &&
          !request.search.get('q'),
      );
    const countDetail = (): number =>
      code.stub.count((request) => request.path === '/api/v1/catalog/tables/sales.orders');
    const listBefore = countList();
    const detailBefore = countDetail();

    await user.click(screen.getByRole('button', { name: 'Genie Code' }));
    const panel = await screen.findByRole('complementary', { name: 'Genie Code 面板' });
    await user.type(
      within(panel).getByRole('textbox', { name: 'Genie Code 消息' }),
      '给这张表加个注释{Enter}',
    );
    await waitFor(() =>
      expect(code.stub.count((request) => request.path === '/api/v1/code/messages')).toBe(1),
    );

    code.emit('state_changed', {
      type: 'state_changed',
      resources: [{ type: 'table', id: 'sales.orders' }],
    });

    await waitFor(() => expect(countList()).toBeGreaterThan(listBefore));
    await waitFor(() => expect(countDetail()).toBeGreaterThan(detailBefore));
    code.finish('completed');
  });
});
