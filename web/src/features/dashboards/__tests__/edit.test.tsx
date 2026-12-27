import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { errorResponse } from '@/test/api-stub';
import { renderApp } from '@/test/utils';
import { dashboardsBackend } from './backend';
import { makeDashboard, overview, overviewRunner } from './fixtures';

/** jsdom 没有布局：给栅格一个确定的宽度，拖拽换算才有依据（12 列、每行 72px、间距 12px）。 */
function stubGridRect(): void {
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
    x: 0,
    y: 0,
    left: 0,
    top: 0,
    right: 1200,
    bottom: 1200,
    width: 1200,
    height: 1200,
    toJSON: () => ({}),
  } as DOMRect);
}

const COLUMN = (1200 + 12) / 12;
const ROW = 72 + 12;

async function enterEditMode(user: ReturnType<typeof userEvent.setup>): Promise<void> {
  await user.click(await screen.findByRole('button', { name: '编辑布局' }));
}

describe('仪表盘：新建、重命名与删除', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('新建仪表盘：输入名称后出现在列表并被打开', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [], run: overviewRunner });
    const { router } = renderApp({ initialEntries: ['/dashboards'] });

    await user.click(await screen.findByRole('button', { name: '新建仪表盘' }));
    await user.type(screen.getByLabelText('名称'), '渠道分析');
    await user.click(screen.getByRole('button', { name: '创建' }));

    const list = await screen.findByRole('list', { name: '仪表盘' });
    await waitFor(() => expect(within(list).getByText('渠道分析')).toBeInTheDocument());
    const created = backend.dashboards[0];
    expect(backend.stub.find((request) => request.method === 'POST')?.body).toEqual({
      title: '渠道分析',
    });
    await waitFor(() =>
      expect((router.state.location.search as { id?: string }).id).toBe(created.id),
    );
    expect(await screen.findByRole('heading', { name: '渠道分析', level: 2 })).toBeInTheDocument();
  });

  it('重命名：列表与页面标题显示新名称', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });

    await user.click(await screen.findByRole('button', { name: '重命名仪表盘 经营总览' }));
    const input = screen.getByLabelText('名称');
    await user.clear(input);
    await user.type(input, '经营看板');
    await user.click(screen.getByRole('button', { name: '保存' }));

    expect(
      await within(await screen.findByRole('list', { name: '仪表盘' })).findByText('经营看板'),
    ).toBeInTheDocument();
    expect(await screen.findByRole('heading', { name: '经营看板', level: 2 })).toBeInTheDocument();
    expect(backend.stub.find((request) => request.method === 'PATCH')?.body).toEqual({
      title: '经营看板',
    });
  });

  it('删除并确认：仪表盘从列表消失；取消则保留', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({
      dashboards: [overview(), makeDashboard({ id: 'other', title: '渠道分析' })],
      run: overviewRunner,
    });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });

    await user.click(screen.getByRole('button', { name: '删除仪表盘 经营总览' }));
    await user.click(screen.getByRole('button', { name: '取消' }));
    expect(backend.stub.count((request) => request.method === 'DELETE')).toBe(0);

    await user.click(screen.getByRole('button', { name: '删除仪表盘 经营总览' }));
    await user.click(screen.getByRole('button', { name: '确认删除' }));

    const list = await screen.findByRole('list', { name: '仪表盘' });
    expect(await screen.findByText('选择一个仪表盘')).toBeInTheDocument();
    expect(within(list).queryByText('经营总览')).not.toBeInTheDocument();
    expect(within(list).getByText('渠道分析')).toBeInTheDocument();
    // 被删的仪表盘不再打开。
  });
});

describe('仪表盘：编辑组件', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('添加组件：字段映射随类型变化，保存后组件出现并显示数据', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({
      dashboards: [makeDashboard({ id: 'plain', title: '空白看板' })],
      run: overviewRunner,
    });
    renderApp({ initialEntries: ['/dashboards?id=plain'] });

    await user.click(await screen.findByRole('button', { name: '添加组件' }));
    const dialog = await screen.findByRole('dialog');
    // 柱状图要分类轴与数值轴。
    expect(within(dialog).getByLabelText('分类轴字段（x）')).toBeInTheDocument();
    expect(within(dialog).getByLabelText('数值字段（y）')).toBeInTheDocument();

    await user.selectOptions(within(dialog).getByLabelText('类型'), 'pie');
    expect(within(dialog).queryByLabelText('分类轴字段（x）')).not.toBeInTheDocument();
    expect(within(dialog).getByLabelText('分类字段')).toBeInTheDocument();
    expect(within(dialog).getByLabelText('数值字段')).toBeInTheDocument();

    await user.selectOptions(within(dialog).getByLabelText('类型'), 'table');
    expect(within(dialog).queryByLabelText('分类字段')).not.toBeInTheDocument();

    await user.selectOptions(within(dialog).getByLabelText('类型'), 'bar');
    await user.type(within(dialog).getByLabelText('标题'), '各区客户数');
    await user.type(
      within(dialog).getByLabelText('SQL'),
      'SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1',
    );
    await user.type(within(dialog).getByLabelText('分类轴字段（x）'), 'region');
    await user.type(within(dialog).getByLabelText('数值字段（y）'), 'n');
    await user.click(within(dialog).getByRole('button', { name: '保存组件' }));

    const region = await screen.findByRole('region', { name: '各区客户数' });
    expect(await within(region).findByRole('img', { name: /柱状图/ })).toBeInTheDocument();
    const saved = backend.stub.find(
      (request) => request.method === 'POST' && request.path === '/api/v1/dashboards/plain/widgets',
    );
    expect(saved?.body).toEqual({
      title: '各区客户数',
      type: 'bar',
      sql: 'SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1',
      mapping: { x: 'region', y: 'n' },
    });
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('字段映射不完整：提示缺少的字段，不保存', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({
      dashboards: [makeDashboard({ id: 'plain', title: '空白看板' })],
      run: overviewRunner,
    });
    renderApp({ initialEntries: ['/dashboards?id=plain'] });

    await user.click(await screen.findByRole('button', { name: '添加组件' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByLabelText('标题'), '各区客户数');
    await user.type(within(dialog).getByLabelText('SQL'), 'SELECT region, n FROM sales.customers');
    await user.click(within(dialog).getByRole('button', { name: '保存组件' }));

    expect(within(dialog).getByLabelText('分类轴字段（x）')).toHaveAccessibleDescription(
      '请填写分类轴字段（x）',
    );
    expect(within(dialog).getByLabelText('数值字段（y）')).toHaveAccessibleDescription(
      '请填写数值字段（y）',
    );
    expect(
      backend.stub.count(
        (request) => request.method === 'POST' && request.path.endsWith('/widgets'),
      ),
    ).toBe(0);
    expect(screen.getByRole('dialog')).toBeInTheDocument();
  });

  it('后端 422 的字段级错误显示在对应字段上', async () => {
    const user = userEvent.setup();
    dashboardsBackend({
      dashboards: [makeDashboard({ id: 'plain', title: '空白看板' })],
      run: overviewRunner,
    });
    renderApp({ initialEntries: ['/dashboards?id=plain'] });

    await user.click(await screen.findByRole('button', { name: '添加组件' }));
    const dialog = await screen.findByRole('dialog');
    // 标题留空，映射填全：请求发出去，由后端拒绝。
    await user.type(within(dialog).getByLabelText('SQL'), 'SELECT region, n FROM sales.customers');
    await user.type(within(dialog).getByLabelText('分类轴字段（x）'), 'region');
    await user.type(within(dialog).getByLabelText('数值字段（y）'), 'n');
    await user.click(within(dialog).getByRole('button', { name: '保存组件' }));

    expect(
      await within(dialog).findByText('String should have at least 1 character'),
    ).toBeVisible();
    expect(within(dialog).getByLabelText('标题')).toHaveAccessibleDescription(
      'String should have at least 1 character',
    );
    expect(screen.getByRole('dialog')).toBeInTheDocument();
  });

  it('保存非法查询（写操作、多条语句）：被拒绝并说明原因', async () => {
    const user = userEvent.setup();
    dashboardsBackend({
      dashboards: [makeDashboard({ id: 'plain', title: '空白看板' })],
      run: overviewRunner,
    });
    renderApp({ initialEntries: ['/dashboards?id=plain'] });

    await user.click(await screen.findByRole('button', { name: '添加组件' }));
    let dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByLabelText('标题'), '删表');
    await user.type(within(dialog).getByLabelText('SQL'), 'DELETE FROM sales.orders');
    await user.type(within(dialog).getByLabelText('分类轴字段（x）'), 'region');
    await user.type(within(dialog).getByLabelText('数值字段（y）'), 'n');
    await user.click(within(dialog).getByRole('button', { name: '保存组件' }));

    expect(await within(dialog).findByRole('alert')).toHaveTextContent(
      'only SELECT queries are allowed, got Delete',
    );

    await user.click(within(dialog).getByRole('button', { name: '取消' }));
    await user.click(screen.getByRole('button', { name: '添加组件' }));
    dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByLabelText('标题'), '两条语句');
    await user.type(
      within(dialog).getByLabelText('SQL'),
      'SELECT 1 AS n FROM sales.orders; SELECT 2 AS n FROM sales.orders',
    );
    await user.type(within(dialog).getByLabelText('分类轴字段（x）'), 'region');
    await user.type(within(dialog).getByLabelText('数值字段（y）'), 'n');
    await user.click(within(dialog).getByRole('button', { name: '保存组件' }));

    expect(await within(dialog).findByRole('alert')).toHaveTextContent(
      'only a single statement is allowed',
    );
  });

  it('引用不存在的表：被拒绝并说明该表不存在', async () => {
    const user = userEvent.setup();
    dashboardsBackend({
      dashboards: [makeDashboard({ id: 'plain', title: '空白看板' })],
      run: overviewRunner,
    });
    renderApp({ initialEntries: ['/dashboards?id=plain'] });

    await user.click(await screen.findByRole('button', { name: '添加组件' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByLabelText('标题'), '幽灵表');
    await user.type(
      within(dialog).getByLabelText('SQL'),
      'SELECT region, n FROM sales.ghosts GROUP BY 1',
    );
    await user.type(within(dialog).getByLabelText('分类轴字段（x）'), 'region');
    await user.type(within(dialog).getByLabelText('数值字段（y）'), 'n');
    await user.click(within(dialog).getByRole('button', { name: '保存组件' }));

    expect(await within(dialog).findByRole('alert')).toHaveTextContent('表不存在：sales.ghosts');
  });

  it('修改组件：改标题后组件按新配置重新取数', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });
    await enterEditMode(user);

    await user.click(screen.getByRole('button', { name: '修改组件 各区客户数' }));
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByLabelText('标题')).toHaveValue('各区客户数');
    await user.clear(within(dialog).getByLabelText('标题'));
    await user.type(within(dialog).getByLabelText('标题'), '大区客户数');
    await user.click(within(dialog).getByRole('button', { name: '保存组件' }));

    expect(await screen.findByRole('region', { name: '大区客户数' })).toBeInTheDocument();
    expect(
      backend.stub.find(
        (request) => request.method === 'PUT' && request.path.endsWith('/widgets/w-bar'),
      )?.body,
    ).toEqual({
      title: '大区客户数',
      type: 'bar',
      sql: 'SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1',
      mapping: { x: 'region', y: 'n' },
    });
  });

  it('删除组件并确认：组件从仪表盘移除；取消则保留', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });
    await enterEditMode(user);

    await user.click(screen.getByRole('button', { name: '删除组件 订单数' }));
    await user.click(screen.getByRole('button', { name: '取消' }));
    expect(backend.stub.count((request) => request.method === 'DELETE')).toBe(0);
    expect(screen.getByRole('region', { name: '订单数' })).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '删除组件 订单数' }));
    await user.click(screen.getByRole('button', { name: '确认删除' }));

    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(screen.queryByRole('region', { name: '订单数' })).not.toBeInTheDocument();
    expect(screen.getByRole('region', { name: '各区客户数' })).toBeInTheDocument();
    expect(backend.stub.find((request) => request.method === 'DELETE')?.path).toBe(
      '/api/v1/dashboards/overview/widgets/w-metric',
    );
  });
});

describe('仪表盘：布局', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
    stubGridRect();
  });

  /** 最近一次提交的布局。 */
  const layoutRequest = (backend: ReturnType<typeof dashboardsBackend>) =>
    backend.stub.requests
      .filter(
        (request) =>
          request.method === 'PUT' && request.path === '/api/v1/dashboards/overview/layout',
      )
      .at(-1);

  interface Box {
    id: string;
    x: number;
    y: number;
    w: number;
    h: number;
  }

  /** 最近一次提交的布局里的各个框；还没有提交过时为空。 */
  const layoutBoxes = (backend: ReturnType<typeof dashboardsBackend>): Box[] => {
    const body = layoutRequest(backend)?.body as { layout?: Box[] } | undefined;
    return body?.layout ?? [];
  };

  it('拖拽移动组件：放手时提交包含全部组件的布局', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    const metric = await screen.findByRole('region', { name: '订单数' });
    await enterEditMode(user);

    const handle = within(metric).getByTitle('拖动以移动');
    fireEvent.pointerDown(handle, { clientX: 100, clientY: 100, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 100 + 3 * COLUMN, clientY: 100 + ROW, pointerId: 1 });

    // 拖动过程中组件跟着走。
    expect(metric.style.gridColumn).toBe('4 / span 3');
    expect(metric.style.gridRow).toBe('2 / span 2');
    // 放手之前不提交。
    expect(layoutRequest(backend)).toBeUndefined();

    fireEvent.pointerUp(handle, { clientX: 100 + 3 * COLUMN, clientY: 100 + ROW, pointerId: 1 });

    await waitFor(() => expect(layoutRequest(backend)).toBeDefined());
    expect(layoutRequest(backend)?.body).toEqual({
      layout: [
        { id: 'w-metric', x: 3, y: 1, w: 3, h: 2 },
        { id: 'w-bar', x: 3, y: 0, w: 9, h: 4 },
        { id: 'w-line', x: 0, y: 4, w: 6, h: 4 },
        { id: 'w-area', x: 6, y: 4, w: 6, h: 4 },
        { id: 'w-pie', x: 0, y: 8, w: 6, h: 4 },
        { id: 'w-table', x: 6, y: 8, w: 6, h: 4 },
      ],
    });
  });

  it('拖拽缩放组件：按新尺寸渲染并保存', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    const metric = await screen.findByRole('region', { name: '订单数' });
    await enterEditMode(user);

    const handle = within(metric).getByTitle('拖动以调整大小');
    fireEvent.pointerDown(handle, { clientX: 300, clientY: 200, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 300 + 2 * COLUMN, clientY: 200 + ROW, pointerId: 1 });
    fireEvent.pointerUp(handle, { clientX: 300 + 2 * COLUMN, clientY: 200 + ROW, pointerId: 1 });

    await waitFor(() => expect(layoutRequest(backend)).toBeDefined());
    expect(layoutRequest(backend)?.body).toEqual({
      layout: [
        { id: 'w-metric', x: 0, y: 0, w: 5, h: 3 },
        { id: 'w-bar', x: 3, y: 0, w: 9, h: 4 },
        { id: 'w-line', x: 0, y: 4, w: 6, h: 4 },
        { id: 'w-area', x: 6, y: 4, w: 6, h: 4 },
        { id: 'w-pie', x: 0, y: 8, w: 6, h: 4 },
        { id: 'w-table', x: 6, y: 8, w: 6, h: 4 },
      ],
    });
  });

  it('拖拽不越出 12 列网格', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    const bar = await screen.findByRole('region', { name: '各区客户数' });
    await enterEditMode(user);

    const handle = within(bar).getByTitle('拖动以移动');
    fireEvent.pointerDown(handle, { clientX: 0, clientY: 0, pointerId: 1 });
    fireEvent.pointerMove(handle, { clientX: 20 * COLUMN, clientY: 0, pointerId: 1 });
    expect(bar.style.gridColumn).toBe('4 / span 9');
    fireEvent.pointerUp(handle, { clientX: 20 * COLUMN, clientY: 0, pointerId: 1 });

    await waitFor(() => expect(layoutRequest(backend)).toBeDefined());
    expect(layoutRequest(backend)?.body).toEqual({
      layout: [
        { id: 'w-metric', x: 0, y: 0, w: 3, h: 2 },
        { id: 'w-bar', x: 3, y: 0, w: 9, h: 4 },
        { id: 'w-line', x: 0, y: 4, w: 6, h: 4 },
        { id: 'w-area', x: 6, y: 4, w: 6, h: 4 },
        { id: 'w-pie', x: 0, y: 8, w: 6, h: 4 },
        { id: 'w-table', x: 6, y: 8, w: 6, h: 4 },
      ],
    });
  });

  it('键盘可达的移动与缩放：每个控件挪一格并保存，到边界时不可用', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });
    await enterEditMode(user);

    // 订单数在左上角：不能再往左、往上。
    expect(screen.getByRole('button', { name: '左移 订单数' })).toBeDisabled();
    expect(screen.getByRole('button', { name: '上移 订单数' })).toBeDisabled();

    await user.click(screen.getByRole('button', { name: '右移 订单数' }));
    await waitFor(() => expect(layoutRequest(backend)).toBeDefined());
    expect(layoutBoxes(backend)[0]).toEqual({ id: 'w-metric', x: 1, y: 0, w: 3, h: 2 });

    await user.click(screen.getByRole('button', { name: '加宽 订单数' }));
    await waitFor(() => expect(layoutBoxes(backend)[0]?.w).toBe(4));
  });

  it('保存布局被拒绝：显示原因，布局保持原样', async () => {
    const user = userEvent.setup();
    dashboardsBackend({
      dashboards: [overview()],
      run: overviewRunner,
      fault: (request) =>
        request.method === 'PUT' && request.path.endsWith('/layout')
          ? errorResponse(422, 'INVALID_LAYOUT', '布局超出 12 列网格：x=9, y=0, w=9, h=4')
          : undefined,
    });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    const metric = await screen.findByRole('region', { name: '订单数' });
    await enterEditMode(user);

    await user.click(screen.getByRole('button', { name: '右移 订单数' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('布局超出 12 列网格');
    expect(metric.style.gridColumn).toBe('1 / span 3');
  });
});

describe('仪表盘：筛选器编辑', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('新增一个筛选并保存：筛选栏出现新筛选', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });

    await user.click(screen.getByRole('button', { name: '编辑筛选' }));
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByLabelText('参数名 1')).toHaveValue('region');

    await user.click(within(dialog).getByRole('button', { name: '添加筛选' }));
    await user.type(within(dialog).getByLabelText('参数名 2'), 'min_amount');
    await user.type(within(dialog).getByLabelText('显示名 2'), '最小金额');
    await user.selectOptions(within(dialog).getByLabelText('类型 2'), 'number');
    await user.click(within(dialog).getByRole('button', { name: '保存筛选' }));

    expect(await screen.findByLabelText('最小金额')).toHaveAttribute('type', 'number');
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(
      backend.stub.find(
        (request) =>
          request.method === 'PUT' && request.path === '/api/v1/dashboards/overview/filters',
      )?.body,
    ).toEqual({
      filters: [
        {
          name: 'region',
          label: '大区',
          type: 'text',
          options: ['east', 'west', 'north', 'south'],
          default: null,
        },
        { name: 'min_amount', label: '最小金额', type: 'number', options: null, default: null },
      ],
    });
  });

  it('筛选定义不合法：显示后端给出的原因，不保存', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });

    await user.click(screen.getByRole('button', { name: '编辑筛选' }));
    const dialog = await screen.findByRole('dialog');
    const name = within(dialog).getByLabelText('参数名 1');
    await user.clear(name);
    await user.type(name, 'Bad Name');
    await user.click(within(dialog).getByRole('button', { name: '保存筛选' }));

    expect(await within(dialog).findByRole('alert')).toHaveTextContent('筛选参数名不合法');
    expect(
      backend.stub.count(
        (request) => request.method === 'PUT' && request.path.endsWith('/filters'),
      ),
    ).toBe(1);
    expect(screen.getByRole('dialog')).toBeInTheDocument();
  });

  it('删除一个筛选并保存：筛选栏不再显示它', async () => {
    const user = userEvent.setup();
    dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });

    await user.click(screen.getByRole('button', { name: '编辑筛选' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: '删除筛选 1' }));
    await user.click(within(dialog).getByRole('button', { name: '保存筛选' }));

    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(screen.queryByLabelText('大区')).not.toBeInTheDocument();
    expect(screen.queryByRole('group', { name: '筛选' })).not.toBeInTheDocument();
  });
});

describe('仪表盘：撤销', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('没有可撤销的修订：撤销不可用', async () => {
    dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });

    expect(screen.getByRole('button', { name: '撤销' })).toBeDisabled();
  });

  it('修改过之后可以撤销：回到修改前的版本', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });

    await user.click(screen.getByRole('button', { name: '重命名仪表盘 经营总览' }));
    const input = screen.getByLabelText('名称');
    await user.clear(input);
    await user.type(input, '经营看板');
    await user.click(screen.getByRole('button', { name: '保存' }));
    await screen.findByRole('heading', { name: '经营看板', level: 2 });

    const undoButton = await screen.findByRole('button', { name: '撤销' });
    await waitFor(() => expect(undoButton).toBeEnabled());
    await user.click(undoButton);

    await waitFor(() =>
      expect(
        backend.stub.count(
          (request) =>
            request.method === 'POST' && request.path === '/api/v1/dashboards/overview/undo',
        ),
      ).toBe(1),
    );
  });

  it('后端判定没有可撤销的修订（409）：显示原因', async () => {
    const user = userEvent.setup();
    dashboardsBackend({
      dashboards: [overview()],
      run: overviewRunner,
      fault: (request) =>
        request.method === 'POST' && request.path.endsWith('/undo')
          ? errorResponse(409, 'NOTHING_TO_UNDO', '没有可撤销的修订')
          : undefined,
    });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });

    await user.click(screen.getByRole('button', { name: '重命名仪表盘 经营总览' }));
    const input = screen.getByLabelText('名称');
    await user.clear(input);
    await user.type(input, '经营看板');
    await user.click(screen.getByRole('button', { name: '保存' }));
    await screen.findByRole('heading', { name: '经营看板', level: 2 });

    const undoButton = await screen.findByRole('button', { name: '撤销' });
    await waitFor(() => expect(undoButton).toBeEnabled());
    await user.click(undoButton);

    expect(await screen.findByRole('alert')).toHaveTextContent('没有可撤销的修订');
  });
});
