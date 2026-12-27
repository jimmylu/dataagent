import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type { AgentDefinition } from '@/lib/api';
import { errorResponse, type RecordedRequest } from '@/test/api-stub';
import { renderApp } from '@/test/utils';
import {
  AGENT_ID_MESSAGE,
  agentsBackend,
  draftKey,
  draftOf,
  RETURNS,
  SALES,
} from '../test-backend';

const DRAFT_PATH = '/api/v1/agent-definitions/sales/draft';
const DEFINITION_PATH = '/api/v1/agent-definitions/sales';

const isPut = (path: string) => (request: RecordedRequest) =>
  request.method === 'PUT' && request.path === path;
const isDelete = (path: string) => (request: RecordedRequest) =>
  request.method === 'DELETE' && request.path === path;
const isSuccessfulPut = (path: string) => (request: RecordedRequest) =>
  isPut(path)(request) && request.responseStatus === 200;

/** 最近一次写草稿的请求体。 */
function lastDraft(stub: { requests: RecordedRequest[] }): { definition: AgentDefinition } {
  const requests = stub.requests.filter(isPut(DRAFT_PATH));
  return requests[requests.length - 1]?.body as { definition: AgentDefinition };
}

async function openAgent(agentId = 'sales'): Promise<void> {
  renderApp({ initialEntries: [`/agents?id=${agentId}`] });
  await screen.findByRole('textbox', { name: '名称' });
}

describe('Agent 构建器：列表', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('列出每个 agent 的标识、名称、描述、表、可访问性与示例 / 可信资产 / 基准题数量', async () => {
    agentsBackend({ definitions: [SALES, RETURNS], accessible: (item) => item.id === 'sales' });
    renderApp({ initialEntries: ['/agents'] });

    const table = await screen.findByRole('table', { name: '已注册的 Agent' });
    expect(
      within(table)
        .getAllByRole('columnheader')
        .map((cell) => cell.textContent),
    ).toEqual(['标识', '名称', '描述', '表', '可访问', '示例', '可信资产', '基准题', '操作']);
    const rows = within(table).getAllByRole('row').slice(1);
    expect(rows).toHaveLength(2);
    const cells = within(rows[0])
      .getAllByRole('cell')
      .map((cell) => cell.textContent);
    expect(cells[0]).toBe('sales');
    expect(cells[1]).toBe('销售分析');
    expect(cells[2]).toBe('订单、客户与商品的分析');
    expect(cells[3]).toBe('sales.orders, sales.customers');
    expect(cells[4]).toBe('可访问');
    expect(cells.slice(5, 8)).toEqual(['1', '1', '1']);
    expect(within(rows[1]).getByText('不可访问')).toBeInTheDocument();
  });

  it('点击名称：地址带上该 agent 的标识，右侧显示它的定义', async () => {
    const user = userEvent.setup();
    agentsBackend({ definitions: [SALES, RETURNS] });
    const { router } = renderApp({ initialEntries: ['/agents'] });

    await user.click(await screen.findByRole('button', { name: '销售分析' }));

    await waitFor(() => expect((router.state.location.search as { id?: string }).id).toBe('sales'));
    expect(await screen.findByRole('textbox', { name: '名称' })).toHaveValue('销售分析');
    expect(screen.getByRole('textbox', { name: '描述' })).toHaveValue('订单、客户与商品的分析');
    expect(screen.getByRole('textbox', { name: '业务规则' })).toHaveValue('金额一律指净销售额。');
  });

  it('切换 agent：表单换成另一个 agent 的定义，不带上一份的内容', async () => {
    const user = userEvent.setup();
    agentsBackend({ definitions: [SALES, RETURNS] });
    const { router } = renderApp({ initialEntries: ['/agents?id=sales'] });
    expect(await screen.findByRole('textbox', { name: '名称' })).toHaveValue('销售分析');

    await user.click(screen.getByRole('button', { name: '退货分析' }));

    await waitFor(() =>
      expect((router.state.location.search as { id?: string }).id).toBe('returns'),
    );
    await waitFor(() =>
      expect(screen.getByRole('textbox', { name: '名称' })).toHaveValue('退货分析'),
    );
    expect(screen.getByRole('textbox', { name: '描述' })).toHaveValue('退货原因与趋势');
    expect(screen.getByRole('textbox', { name: '业务规则' })).toHaveValue('');
    expect(screen.getByRole('textbox', { name: '标识' })).toHaveValue('returns');
    expect(screen.queryByText('有未保存的修改')).not.toBeInTheDocument();
    expect(screen.queryByRole('textbox', { name: '示例 1 的问题' })).not.toBeInTheDocument();
  });

  it('列表为空：说明还没有 agent，并提供新建入口', async () => {
    agentsBackend({ definitions: [] });
    renderApp({ initialEntries: ['/agents'] });

    expect(await screen.findByText('还没有 Agent')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '新建 Agent' })).toBeInTheDocument();
  });

  it('列表加载失败：只影响列表区域，带重试入口', async () => {
    let offline = true;
    agentsBackend({
      fault: (request) => {
        if (offline && request.method === 'GET' && request.path === '/api/v1/agent-definitions') {
          offline = false;
          return errorResponse(500, 'HTTP_500', '查询引擎超时');
        }
        return undefined;
      },
    });
    renderApp({ initialEntries: ['/agents'] });

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('查询引擎超时');
    await userEvent.setup().click(within(alert).getByRole('button', { name: '重试' }));

    expect(await screen.findByRole('table', { name: '已注册的 Agent' })).toBeInTheDocument();
  });
});

describe('Agent 构建器：新建与删除', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('新建：填写标识与名称后进入表单，名称来自刚写下的草稿', async () => {
    const user = userEvent.setup();
    const { stub } = agentsBackend({ definitions: [SALES] });
    const { router } = renderApp({ initialEntries: ['/agents'] });

    await user.click(await screen.findByRole('button', { name: '新建 Agent' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByRole('textbox', { name: '标识' }), 'returns');
    await user.type(within(dialog).getByRole('textbox', { name: '名称' }), '退货分析');
    await user.click(within(dialog).getByRole('button', { name: '创建' }));

    await waitFor(() =>
      expect((router.state.location.search as { id?: string }).id).toBe('returns'),
    );
    const put = stub.find(isPut('/api/v1/agent-definitions/returns/draft'));
    expect(put?.body).toEqual({
      definition: {
        id: 'returns',
        name: '退货分析',
        description: '',
        tables: [],
        knowledge_store: { synonyms: {}, joins: [], sql_expressions: {}, column_values: {} },
        instructions: '',
        example_sql: [],
        trusted_assets: [],
        benchmarks: [],
      },
    });
    expect(await screen.findByRole('textbox', { name: '名称' })).toHaveValue('退货分析');
    expect(screen.getByRole('textbox', { name: '标识' })).toHaveAttribute('readonly');
    expect(screen.getByText('有未保存的修改')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '试用' })).toBeDisabled();
  });

  it('新建后补全定义并保存：定义被创建，出现在列表里', async () => {
    const user = userEvent.setup();
    const { stub, workspace } = agentsBackend({ definitions: [SALES] });
    renderApp({ initialEntries: ['/agents'] });

    await user.click(await screen.findByRole('button', { name: '新建 Agent' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByRole('textbox', { name: '标识' }), 'returns');
    await user.type(within(dialog).getByRole('textbox', { name: '名称' }), '退货分析');
    await user.click(within(dialog).getByRole('button', { name: '创建' }));
    await screen.findByRole('textbox', { name: '名称' });

    // 描述与表必填：保存被拦在本地，字段下出现原因，不发请求。
    await user.click(screen.getByRole('button', { name: '保存' }));
    expect(await screen.findByText('至少要有一张表')).toBeInTheDocument();
    expect(workspace.definitions).toHaveLength(1);

    await user.type(screen.getByRole('textbox', { name: '描述' }), '退货原因与趋势');
    await user.click(
      within(screen.getByRole('group', { name: '表' })).getByRole('checkbox', {
        name: /sales\.orders/,
      }),
    );
    await user.click(screen.getByRole('button', { name: '保存' }));

    await waitFor(() => expect(workspace.definitions).toHaveLength(2));
    const posts = stub.requests.filter(
      (request) => request.method === 'POST' && request.path === '/api/v1/agent-definitions',
    );
    expect(posts).toHaveLength(1);
    expect(posts[0].body).toEqual({ ...RETURNS, name: '退货分析' });
    const table = await screen.findByRole('table', { name: '已注册的 Agent' });
    expect(await within(table).findByRole('button', { name: '退货分析' })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText('已保存')).toBeInTheDocument());
    expect(screen.queryByText('有未保存的修改')).not.toBeInTheDocument();
  });

  it('新建：标识与名称都为空时提交，错误显示在各自字段下，不发请求', async () => {
    const user = userEvent.setup();
    const { stub } = agentsBackend({ definitions: [SALES] });
    renderApp({ initialEntries: ['/agents'] });

    await user.click(await screen.findByRole('button', { name: '新建 Agent' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: '创建' }));

    const id = within(dialog).getByRole('textbox', { name: '标识' });
    const name = within(dialog).getByRole('textbox', { name: '名称' });
    expect(id).toHaveAttribute('aria-invalid', 'true');
    expect(id).toHaveAccessibleDescription(new RegExp(AGENT_ID_MESSAGE));
    expect(name).toHaveAttribute('aria-invalid', 'true');
    expect(name).toHaveAccessibleDescription(/名称不能为空/);
    expect(stub.count((request) => request.method === 'PUT')).toBe(0);

    // 填好名称后它的错误消失，标识的错误还在。
    await user.type(name, '退货分析');
    expect(name).toHaveAttribute('aria-invalid', 'false');
    expect(id).toHaveAttribute('aria-invalid', 'true');
  });

  it('新建：服务端返回字段级 422 时，错误显示在对应字段下，对话框保持打开', async () => {
    const user = userEvent.setup();
    agentsBackend({
      definitions: [SALES],
      fault: (request) =>
        isPut('/api/v1/agent-definitions/returns/draft')(request)
          ? errorResponse(422, 'VALIDATION_ERROR', 'agent definition is invalid', [
              { loc: ['id'], message: '标识不能以 test 开头', type: 'value_error' },
            ])
          : undefined,
    });
    renderApp({ initialEntries: ['/agents'] });

    await user.click(await screen.findByRole('button', { name: '新建 Agent' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByRole('textbox', { name: '标识' }), 'returns');
    await user.type(within(dialog).getByRole('textbox', { name: '名称' }), '退货分析');
    await user.click(within(dialog).getByRole('button', { name: '创建' }));

    const id = within(dialog).getByRole('textbox', { name: '标识' });
    expect(await within(dialog).findByText('标识不能以 test 开头')).toBeInTheDocument();
    expect(id).toHaveAttribute('aria-invalid', 'true');
    expect(id).toHaveAccessibleDescription(/标识不能以 test 开头/);
    expect(screen.getByRole('dialog')).toBeInTheDocument();
  });

  it('新建：标识格式不对或已被占用时说明原因，不发请求', async () => {
    const user = userEvent.setup();
    const { stub } = agentsBackend({ definitions: [SALES] });
    renderApp({ initialEntries: ['/agents'] });

    await user.click(await screen.findByRole('button', { name: '新建 Agent' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByRole('textbox', { name: '标识' }), 'Bad Id');
    await user.type(within(dialog).getByRole('textbox', { name: '名称' }), '退货分析');
    await user.click(within(dialog).getByRole('button', { name: '创建' }));
    expect(await within(dialog).findByRole('alert')).toHaveTextContent(AGENT_ID_MESSAGE);

    await user.clear(within(dialog).getByRole('textbox', { name: '标识' }));
    await user.type(within(dialog).getByRole('textbox', { name: '标识' }), 'sales');
    await user.click(within(dialog).getByRole('button', { name: '创建' }));
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('标识已被占用：sales');

    expect(stub.count((request) => request.method === 'PUT')).toBe(0);
    expect(screen.getByRole('dialog')).toBeInTheDocument();
  });

  it('删除：确认后 agent 从列表消失并取消选中，取消则保持不变', async () => {
    const user = userEvent.setup();
    const { stub } = agentsBackend({ definitions: [SALES, RETURNS] });
    const { router } = renderApp({ initialEntries: ['/agents?id=sales'] });
    await screen.findByRole('table', { name: '已注册的 Agent' });

    await user.click(screen.getByRole('button', { name: '删除 Agent sales' }));
    await user.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: '取消' }),
    );
    expect(stub.count(isDelete(DEFINITION_PATH))).toBe(0);
    expect(screen.getByRole('button', { name: '销售分析' })).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '删除 Agent sales' }));
    await user.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: '确认删除' }),
    );

    const table = await screen.findByRole('table', { name: '已注册的 Agent' });
    await waitFor(() => expect(within(table).getAllByRole('row')).toHaveLength(2));
    expect(within(table).queryByRole('button', { name: '销售分析' })).not.toBeInTheDocument();
    expect(stub.count(isDelete(DEFINITION_PATH))).toBe(1);
    expect(within(table).getByRole('button', { name: '退货分析' })).toBeInTheDocument();
    await waitFor(() =>
      expect((router.state.location.search as { id?: string }).id).toBeUndefined(),
    );
  });
});

describe('Agent 构建器：配置表单', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('表：从数据目录多选，定义里没有的表标为目录中不存在', async () => {
    const user = userEvent.setup();
    const { stub } = agentsBackend({ definitions: [SALES] });
    renderApp({ initialEntries: ['/agents?id=sales'] });

    const tables = await screen.findByRole('group', { name: '表' });
    expect(within(tables).getByRole('checkbox', { name: /sales\.orders/ })).toBeChecked();
    expect(within(tables).getByRole('checkbox', { name: /sales\.customers/ })).toBeChecked();
    expect(within(tables).getByRole('checkbox', { name: /sales\.products/ })).not.toBeChecked();

    await user.click(within(tables).getByRole('checkbox', { name: /sales\.products/ }));

    await waitFor(() =>
      expect(lastDraft(stub).definition.tables).toEqual([
        'sales.orders',
        'sales.customers',
        'sales.products',
      ]),
    );
  });

  it('知识库：增删业务词、关联关系、指标定义与取值字典后草稿随之更新', async () => {
    const user = userEvent.setup({ delay: null });
    const { stub } = agentsBackend({ definitions: [SALES] });
    await openAgent();

    await user.click(screen.getByRole('button', { name: '添加业务词' }));
    await user.type(screen.getByRole('textbox', { name: '业务词 2' }), '大客户');
    await user.type(screen.getByRole('textbox', { name: '业务词 2 的含义' }), "tier = 'A'");
    await user.click(screen.getByRole('button', { name: '添加关联' }));
    await user.type(
      screen.getByRole('textbox', { name: '关联 2 的左侧' }),
      'sales.orders.product_id',
    );
    await user.type(screen.getByRole('textbox', { name: '关联 2 的右侧' }), 'sales.products.id');
    await user.click(screen.getByRole('button', { name: '添加指标' }));
    await user.type(screen.getByRole('textbox', { name: '指标 2 的名称' }), '客单价');
    await user.type(
      screen.getByRole('textbox', { name: '指标 2 的表达式' }),
      'SUM(amount) / COUNT(*)',
    );
    await user.click(screen.getByRole('button', { name: '添加取值字典' }));
    await user.type(
      screen.getByRole('textbox', { name: '取值字典 2 的列' }),
      'sales.products.category',
    );
    await user.type(screen.getByRole('textbox', { name: '取值字典 2 的取值' }), '饮料\n零食');

    await waitFor(() =>
      expect(lastDraft(stub).definition.knowledge_store).toEqual({
        synonyms: { 华东: "sales.customers.region = 'east'", 大客户: "tier = 'A'" },
        joins: [
          { left: 'sales.orders.customer_id', right: 'sales.customers.id' },
          { left: 'sales.orders.product_id', right: 'sales.products.id' },
        ],
        sql_expressions: { 订单数: 'COUNT(*)', 客单价: 'SUM(amount) / COUNT(*)' },
        column_values: {
          'sales.customers.region': ['east', 'west'],
          'sales.products.category': ['饮料', '零食'],
        },
      }),
    );

    await user.click(screen.getByRole('button', { name: '删除业务词 1' }));
    await waitFor(() =>
      expect(lastDraft(stub).definition.knowledge_store.synonyms).toEqual({ 大客户: "tier = 'A'" }),
    );
  });

  it('可信资产：添加资产及其参数后草稿包含新增内容', async () => {
    const user = userEvent.setup({ delay: null });
    const { stub } = agentsBackend({ definitions: [SALES] });
    await openAgent();

    await user.click(screen.getByRole('button', { name: '添加可信资产' }));
    await user.type(screen.getByRole('textbox', { name: '可信资产 2 的名称' }), 'recent_orders');
    await user.type(screen.getByRole('textbox', { name: '可信资产 2 的说明' }), '最近几天的订单');
    await user.click(screen.getByRole('button', { name: '为可信资产 2 添加参数' }));
    await user.type(screen.getByRole('textbox', { name: '可信资产 2 的参数 1 的名称' }), 'days');
    await user.type(screen.getByRole('textbox', { name: '可信资产 2 的参数 1 的类型' }), 'integer');
    await user.type(
      screen.getByRole('textbox', { name: '可信资产 2 的 SQL' }),
      'SELECT * FROM sales.orders WHERE order_date >= :days',
    );

    await waitFor(() =>
      expect(lastDraft(stub).definition.trusted_assets[1]).toEqual({
        name: 'recent_orders',
        description: '最近几天的订单',
        parameters: [{ name: 'days', type: 'integer', required: true }],
        sql: 'SELECT * FROM sales.orders WHERE order_date >= :days',
      }),
    );
  });
});

describe('Agent 构建器：保存前校验', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('必填项为空：保存被拦在本地，字段下显示原因，不发请求', async () => {
    const user = userEvent.setup();
    const { stub } = agentsBackend({ definitions: [SALES] });
    await openAgent();

    const name = screen.getByRole('textbox', { name: '名称' });
    const description = screen.getByRole('textbox', { name: '描述' });
    const tables = screen.getByRole('group', { name: '表' });
    await user.clear(name);
    await user.clear(description);
    await user.click(within(tables).getByRole('checkbox', { name: /sales\.orders/ }));
    await user.click(within(tables).getByRole('checkbox', { name: /sales\.customers/ }));
    await user.click(screen.getByRole('button', { name: '保存' }));

    await waitFor(() => {
      expect(name).toHaveAttribute('aria-invalid', 'true');
      expect(name).toHaveAccessibleDescription(/名称不能为空/);
      expect(description).toHaveAttribute('aria-invalid', 'true');
      expect(description).toHaveAccessibleDescription(/描述不能为空/);
      expect(within(tables).getByText('至少要有一张表')).toBeInTheDocument();
    });
    expect(stub.count(isPut(DEFINITION_PATH))).toBe(0);

    // 改回合法内容：错误随之消失，可以保存。
    await user.type(name, '销售分析 v2');
    expect(name).toHaveAttribute('aria-invalid', 'false');
  });

  it('表不存在：保存被拒绝，错误显示在表字段下；去掉该表后保存成功', async () => {
    const user = userEvent.setup();
    const { stub, workspace } = agentsBackend({ definitions: [SALES] });
    workspace.drafts.set(
      draftKey('alice', 'sales'),
      draftOf('alice', { ...SALES, tables: [...SALES.tables, 'sales.missing'] }),
    );
    await openAgent();

    await user.click(screen.getByRole('button', { name: '保存' }));

    const tables = screen.getByRole('group', { name: '表' });
    expect(await within(tables).findByText('表不存在：sales.missing')).toBeInTheDocument();
    // 校验失败不落盘：已保存的定义没有变。
    expect(workspace.definitions[0]).toEqual(SALES);

    await user.click(within(tables).getByRole('checkbox', { name: /sales\.missing/ }));
    await user.click(screen.getByRole('button', { name: '保存' }));

    await waitFor(() => expect(screen.getByText('已保存')).toBeInTheDocument());
    expect(stub.requests.filter(isPut(DEFINITION_PATH)).at(-1)?.body).toEqual(SALES);
    expect(workspace.definitions[0]).toEqual(SALES);
    const successfulSaves = stub.count(isSuccessfulPut(DEFINITION_PATH));
    expect(successfulSaves).toBe(1);
    expect(stub.count(isDelete(DRAFT_PATH))).toBe(successfulSaves);
    expect(screen.queryByText('表不存在：sales.missing')).not.toBeInTheDocument();
  });

  it('示例 SQL 非法：保存被拒绝，错误显示在该条示例的 SQL 字段下', async () => {
    const user = userEvent.setup();
    const { workspace } = agentsBackend({ definitions: [SALES] });
    workspace.drafts.set(
      draftKey('alice', 'sales'),
      draftOf('alice', {
        ...SALES,
        example_sql: [
          { question: '客户数', sql: 'SELECT COUNT(*) FROM sales.customers' },
          { question: '删掉客户', sql: 'DELETE FROM sales.customers' },
        ],
      }),
    );
    await openAgent();

    await user.click(screen.getByRole('button', { name: '保存' }));

    const first = screen.getByRole('textbox', { name: '示例 1 的 SQL' });
    const second = screen.getByRole('textbox', { name: '示例 2 的 SQL' });
    expect(first).toHaveAttribute('aria-invalid', 'false');
    expect(second).toHaveAttribute('aria-invalid', 'true');
    expect(second).toHaveAccessibleDescription(/示例 SQL 不是单条只读查询/);
    expect(workspace.definitions[0]).toEqual(SALES);
  });

  it('可信资产参数与占位符不一致：保存被拒绝，错误显示在该资产的参数下', async () => {
    const user = userEvent.setup();
    const { workspace } = agentsBackend({ definitions: [SALES] });
    workspace.drafts.set(
      draftKey('alice', 'sales'),
      draftOf('alice', {
        ...SALES,
        trusted_assets: [
          {
            name: 'top_customers',
            description: '',
            parameters: [{ name: 'n', type: 'integer', required: true }],
            sql: 'SELECT name FROM sales.customers',
          },
        ],
      }),
    );
    await openAgent();

    await user.click(screen.getByRole('button', { name: '保存' }));

    const parameters = screen.getByRole('group', { name: '可信资产 1 的参数' });
    expect(
      await within(parameters).findByText(/声明的参数 .* 与 SQL 中的占位符 .* 不一致/),
    ).toBeInTheDocument();
    expect(workspace.definitions[0]).toEqual(SALES);
  });

  it('校验通过：修改名称并添加示例与基准题后保存，定义更新且草稿被清除', async () => {
    const user = userEvent.setup({ delay: null });
    const { stub, workspace } = agentsBackend({ definitions: [SALES] });
    await openAgent();

    await user.clear(screen.getByRole('textbox', { name: '名称' }));
    await user.type(screen.getByRole('textbox', { name: '名称' }), '销售分析 v2');
    await user.click(screen.getByRole('button', { name: '添加示例' }));
    await user.type(screen.getByRole('textbox', { name: '示例 2 的问题' }), '订单数');
    await user.type(
      screen.getByRole('textbox', { name: '示例 2 的 SQL' }),
      'SELECT COUNT(*) FROM sales.orders',
    );
    await user.click(screen.getByRole('button', { name: '添加基准题' }));
    await user.type(screen.getByRole('textbox', { name: '基准题 2 的问题' }), '订单总数');
    await user.type(
      screen.getByRole('textbox', { name: '基准题 2 的期望 SQL' }),
      'SELECT COUNT(*) FROM sales.orders',
    );
    await user.click(screen.getByRole('button', { name: '保存' }));

    await waitFor(() => expect(stub.count(isPut(DEFINITION_PATH))).toBe(1));
    expect(stub.find(isPut(DEFINITION_PATH))?.body).toEqual({
      ...SALES,
      name: '销售分析 v2',
      example_sql: [
        ...SALES.example_sql,
        { question: '订单数', sql: 'SELECT COUNT(*) FROM sales.orders' },
      ],
      benchmarks: [
        ...SALES.benchmarks,
        { question: '订单总数', expected_sql: 'SELECT COUNT(*) FROM sales.orders' },
      ],
    });
    await waitFor(() => expect(stub.count(isDelete(DRAFT_PATH))).toBe(1));
    expect(workspace.drafts.has(draftKey('alice', 'sales'))).toBe(false);

    const table = await screen.findByRole('table', { name: '已注册的 Agent' });
    expect(await within(table).findByRole('button', { name: '销售分析 v2' })).toBeInTheDocument();
    expect(await screen.findByText('已保存')).toBeInTheDocument();
    expect(screen.queryByText('有未保存的修改')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: '放弃草稿' })).not.toBeInTheDocument();
  });

  it('服务端指出的错误：改过对应字段后随之消失，页面不再显示保存失败', async () => {
    const user = userEvent.setup();
    const { workspace } = agentsBackend({ definitions: [SALES] });
    workspace.drafts.set(
      draftKey('alice', 'sales'),
      draftOf('alice', {
        ...SALES,
        example_sql: [{ question: '删掉客户', sql: 'DELETE FROM sales.customers' }],
      }),
    );
    await openAgent();

    await user.click(screen.getByRole('button', { name: '保存' }));

    const sql = screen.getByRole('textbox', { name: '示例 1 的 SQL' });
    expect(await screen.findByText('定义校验未通过')).toBeInTheDocument();
    expect(sql).toHaveAttribute('aria-invalid', 'true');

    await user.clear(sql);
    await user.type(sql, 'SELECT COUNT(*) FROM sales.customers');

    await waitFor(() => expect(sql).toHaveAttribute('aria-invalid', 'false'));
    expect(screen.queryByText('定义校验未通过')).not.toBeInTheDocument();
  });

  it('标识重复：保存被拒绝，页面说明标识已被占用', async () => {
    const user = userEvent.setup();
    const { stub } = agentsBackend({
      definitions: [SALES],
      fault: (request) =>
        isPut(DEFINITION_PATH)(request)
          ? errorResponse(409, 'ID_TAKEN', '标识已被占用：sales')
          : undefined,
    });
    await openAgent();

    await user.click(screen.getByRole('button', { name: '保存' }));

    const banner = await screen.findByRole('alert');
    expect(banner).toHaveTextContent('标识已被占用');
    expect(banner).toHaveTextContent('sales');
    expect(stub.count(isDelete(DRAFT_PATH))).toBe(0);
  });

  it.each([
    [403, '无权访问', 'FORBIDDEN'],
    [404, '未找到', 'NOT_FOUND'],
  ])('保存返回 %i：页面显示「%s」', async (status, title, code) => {
    const user = userEvent.setup();
    agentsBackend({
      definitions: [SALES],
      fault: (request) =>
        isPut(DEFINITION_PATH)(request)
          ? errorResponse(status, code, `save refused with ${status}`)
          : undefined,
    });
    await openAgent();

    await user.click(screen.getByRole('button', { name: '保存' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(title);
  });
});

describe('Agent 构建器：定义草稿', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('编辑后自动保存为草稿；刷新页面后表单恢复刷新前的内容', async () => {
    const user = userEvent.setup();
    const backend = agentsBackend({ definitions: [SALES] });
    const first = renderApp({ initialEntries: ['/agents?id=sales'] });

    const description = await screen.findByRole('textbox', { name: '描述' });
    await user.clear(description);
    await user.type(description, '新的描述');

    await waitFor(() => expect(backend.stub.count(isPut(DRAFT_PATH))).toBeGreaterThan(0), {
      timeout: 3000,
    });
    expect(lastDraft(backend.stub).definition).toEqual({ ...SALES, description: '新的描述' });
    expect(await screen.findByText('有未保存的修改')).toBeInTheDocument();
    expect(screen.getByText('草稿')).toBeInTheDocument();
    const draft = backend.workspace.drafts.get(draftKey('alice', 'sales'));
    expect(draft && 'definition' in draft ? draft.definition.description : null).toBe('新的描述');

    first.unmount();
    renderApp({ initialEntries: ['/agents?id=sales'] });

    expect(await screen.findByRole('textbox', { name: '描述' })).toHaveValue('新的描述');
    expect(screen.getByText('有未保存的修改')).toBeInTheDocument();
  });

  it('自动保存尚未触发时离开页面：最后一次输入立即存成草稿，刷新后恢复', async () => {
    const user = userEvent.setup();
    const backend = agentsBackend({ definitions: [SALES] });
    const first = renderApp({ initialEntries: ['/agents?id=sales'] });

    const description = await screen.findByRole('textbox', { name: '描述' });
    await user.clear(description);
    await user.type(description, '新的描述');
    // 还在防抖窗口里，自动保存没有触发。
    expect(backend.stub.count(isPut(DRAFT_PATH))).toBe(0);

    window.dispatchEvent(new Event('pagehide'));

    await waitFor(() => expect(backend.stub.count(isPut(DRAFT_PATH))).toBe(1));
    expect(backend.stub.find(isPut(DRAFT_PATH))?.keepalive).toBe(true);
    expect(lastDraft(backend.stub).definition).toEqual({ ...SALES, description: '新的描述' });

    first.unmount();
    renderApp({ initialEntries: ['/agents?id=sales'] });

    expect(await screen.findByRole('textbox', { name: '描述' })).toHaveValue('新的描述');
  });

  it('草稿与已保存的定义一致时不提示未保存的修改', async () => {
    const { workspace } = agentsBackend({ definitions: [SALES] });
    workspace.drafts.set(draftKey('alice', 'sales'), draftOf('alice', SALES));
    await openAgent();

    expect(await screen.findByText('草稿')).toBeInTheDocument();
    expect(screen.queryByText('有未保存的修改')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: '放弃草稿' })).toBeInTheDocument();
  });

  it('放弃草稿：确认后表单恢复为已保存的定义，取消则保持不变', async () => {
    const user = userEvent.setup();
    const { stub, workspace } = agentsBackend({ definitions: [SALES] });
    workspace.drafts.set(
      draftKey('alice', 'sales'),
      draftOf('alice', { ...SALES, name: '草稿里的名称' }),
    );
    await openAgent();
    expect(screen.getByRole('textbox', { name: '名称' })).toHaveValue('草稿里的名称');

    await user.click(screen.getByRole('button', { name: '放弃草稿' }));
    await user.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: '取消' }),
    );
    expect(stub.count(isDelete(DRAFT_PATH))).toBe(0);
    expect(screen.getByRole('textbox', { name: '名称' })).toHaveValue('草稿里的名称');

    await user.click(screen.getByRole('button', { name: '放弃草稿' }));
    await user.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: '确认放弃' }),
    );

    await waitFor(() =>
      expect(screen.getByRole('textbox', { name: '名称' })).toHaveValue('销售分析'),
    );
    expect(stub.count(isDelete(DRAFT_PATH))).toBe(1);
    expect(screen.queryByText('有未保存的修改')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: '放弃草稿' })).not.toBeInTheDocument();
  });
});
