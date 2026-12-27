import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { formatDateTime } from '@/lib/format';
import { errorResponse } from '@/test/api-stub';
import { renderApp } from '@/test/utils';
import { dashboardsBackend } from './backend';
import {
  AMOUNT_FILTER,
  makeDashboard,
  makeWidget,
  overview,
  overviewRunner,
  REGION_FILTER,
  SINCE_FILTER,
} from './fixtures';

describe('仪表盘：列表', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('列出标题、组件数与更新时间', async () => {
    dashboardsBackend({
      dashboards: [
        makeDashboard({
          id: 'overview',
          title: '经营总览',
          widgets: [makeWidget({ id: 'w1', title: '订单数', type: 'metric' })],
        }),
      ],
      run: overviewRunner,
    });
    renderApp({ initialEntries: ['/dashboards'] });

    const item = await within(await screen.findByRole('list', { name: '仪表盘' })).findByRole(
      'listitem',
    );
    expect(item).toHaveTextContent('经营总览');
    expect(item).toHaveTextContent('1 个组件');
    expect(item).toHaveTextContent(formatDateTime('2026-12-24T08:30:00.000000Z'));
  });

  it('没有仪表盘：显示空状态与新建入口', async () => {
    dashboardsBackend({ dashboards: [] });
    renderApp({ initialEntries: ['/dashboards'] });

    expect(await screen.findByText('还没有仪表盘')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '新建仪表盘' })).toBeEnabled();
  });

  it('点击列表项：打开该仪表盘并显示其组件', async () => {
    const user = userEvent.setup();
    dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    const { router } = renderApp({ initialEntries: ['/dashboards'] });

    const list = await screen.findByRole('list', { name: '仪表盘' });
    await user.click(within(list).getByRole('button', { name: /^经营总览/ }));

    expect(await screen.findByRole('region', { name: '订单数' })).toBeInTheDocument();
    expect((router.state.location.search as { id?: string }).id).toBe('overview');
  });
});

describe('仪表盘：查看', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('按 12 列栅格渲染六种组件：指标卡显示数值，图表按字段映射绘制，表格显示结果', async () => {
    dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });

    const metric = await screen.findByRole('region', { name: '订单数' });
    expect(await within(metric).findByText('52')).toBeInTheDocument();
    // 布局位置与大小来自保存的布局。
    expect(metric.style.gridColumn).toBe('1 / span 3');
    expect(metric.style.gridRow).toBe('1 / span 2');

    const bar = screen.getByRole('region', { name: '各区客户数' });
    expect(await within(bar).findByRole('img', { name: /柱状图/ })).toHaveAccessibleName(/region/);
    expect(bar.style.gridColumn).toBe('4 / span 9');
    expect(bar.style.gridRow).toBe('1 / span 4');

    expect(
      await within(screen.getByRole('region', { name: '月度订单' })).findByRole('img', {
        name: /折线图/,
      }),
    ).toBeInTheDocument();
    expect(
      await within(screen.getByRole('region', { name: '营收趋势' })).findByRole('img', {
        name: /面积图/,
      }),
    ).toBeInTheDocument();
    expect(
      await within(screen.getByRole('region', { name: '品类占比' })).findByRole('img', {
        name: /饼图/,
      }),
    ).toBeInTheDocument();

    const table = screen.getByRole('region', { name: '订单明细' });
    expect(await within(table).findByRole('columnheader', { name: 'id' })).toBeInTheDocument();
    expect(within(table).getByRole('cell', { name: '100' })).toBeInTheDocument();
  });

  it('空仪表盘：显示如何添加组件的引导', async () => {
    dashboardsBackend({ dashboards: [makeDashboard({ id: 'empty', title: '空的' })] });
    renderApp({ initialEntries: ['/dashboards?id=empty'] });

    expect(await screen.findByText('这个仪表盘还没有组件')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '添加组件' })).toBeInTheDocument();
  });

  it('组件取数中：每个组件显示自己的加载骨架，数据到达后替换', async () => {
    const gate = dataGate();
    dashboardsBackend({ dashboards: [overview()], run: overviewRunner, waitForData: gate.wait });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });

    const metric = await screen.findByRole('region', { name: '订单数' });
    expect(within(metric).getByRole('status', { name: '加载 订单数' })).toBeInTheDocument();
    expect(
      within(screen.getByRole('region', { name: '各区客户数' })).getByRole('status', {
        name: '加载 各区客户数',
      }),
    ).toBeInTheDocument();

    gate.release();
    expect(await within(metric).findByText('52')).toBeInTheDocument();
    expect(within(metric).queryByRole('status')).not.toBeInTheDocument();
  });

  it('一个组件被拒绝或失败：只在该组件内显示原因与重试，其他组件正常', async () => {
    const user = userEvent.setup();
    let failing = true;
    dashboardsBackend({
      dashboards: [overview()],
      run: overviewRunner,
      widgetError: (widget) =>
        failing && widget.id === 'w-bar'
          ? { code: 'FORBIDDEN', message: '无权访问表 sales.customers' }
          : undefined,
    });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });

    const bar = await screen.findByRole('region', { name: '各区客户数' });
    const alert = await within(bar).findByRole('alert');
    expect(alert).toHaveTextContent('无权访问');
    expect(alert).toHaveTextContent('无权访问表 sales.customers');
    // 其他组件不受影响。
    expect(
      await within(screen.getByRole('region', { name: '订单数' })).findByText('52'),
    ).toBeInTheDocument();
    expect(
      await within(screen.getByRole('region', { name: '月度订单' })).findByRole('img', {
        name: /折线图/,
      }),
    ).toBeInTheDocument();

    failing = false;
    await user.click(within(alert).getByRole('button', { name: '重试' }));

    expect(await within(bar).findByRole('img', { name: /柱状图/ })).toBeInTheDocument();
    expect(within(bar).queryByRole('alert')).not.toBeInTheDocument();
  });

  it('点击重试：只重新执行该组件的查询并带上已应用的筛选，其他组件不重新取数', async () => {
    const user = userEvent.setup();
    let failing = true;
    const backend = dashboardsBackend({
      dashboards: [overview()],
      run: overviewRunner,
      widgetError: (widget) =>
        failing && widget.id === 'w-bar'
          ? { code: 'QUERY_FAILED', message: '数据库连接中断' }
          : undefined,
    });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });

    const bar = await screen.findByRole('region', { name: '各区客户数' });
    await within(bar).findByRole('alert');

    await user.selectOptions(screen.getByLabelText('大区'), 'west');
    await waitFor(() =>
      expect(backend.dataRequests.at(-1)?.body).toEqual({ filters: { region: 'west' } }),
    );
    const wholePage = backend.dataRequests.length;

    failing = false;
    await user.click(within(bar).getByRole('button', { name: '重试' }));

    expect(await within(bar).findByRole('img', { name: /柱状图/ })).toBeInTheDocument();
    expect(backend.widgetDataRequests).toHaveLength(1);
    expect(backend.widgetDataRequests[0].path).toBe(
      '/api/v1/dashboards/overview/widgets/w-bar/data',
    );
    expect(backend.widgetDataRequests[0].body).toEqual({ filters: { region: 'west' } });
    expect(backend.dataRequests).toHaveLength(wholePage);
  });

  it('重试请求本身失败：该组件显示这次失败的原因，仍可再试', async () => {
    const user = userEvent.setup();
    dashboardsBackend({
      dashboards: [overview()],
      run: overviewRunner,
      widgetError: (widget) =>
        widget.id === 'w-bar' ? { code: 'QUERY_FAILED', message: '数据库连接中断' } : undefined,
      fault: (request) =>
        request.method === 'POST' &&
        request.path === '/api/v1/dashboards/overview/widgets/w-bar/data'
          ? errorResponse(503, 'UNAVAILABLE', '服务暂时不可用')
          : undefined,
    });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });

    const bar = await screen.findByRole('region', { name: '各区客户数' });
    const alert = await within(bar).findByRole('alert');
    expect(alert).toHaveTextContent('数据库连接中断');

    await user.click(within(alert).getByRole('button', { name: '重试' }));

    expect(await within(bar).findByText('服务暂时不可用')).toBeInTheDocument();
    expect(within(bar).getByRole('button', { name: '重试' })).toBeInTheDocument();
  });

  it('数据按当前身份获取；切换身份后所有组件按新身份重新取数', async () => {
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });

    expect(await screen.findByText(/数据按当前身份/)).toHaveTextContent('alice');

    act(() => {
      useIdentityStore.setState({ userId: 'bob' });
    });

    await waitFor(() => expect(screen.getByText(/数据按当前身份/)).toHaveTextContent('bob'));
    await waitFor(() => expect(backend.dataRequests.at(-1)?.userId).toBe('bob'));
  });

  it('仪表盘不存在：显示未找到', async () => {
    dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=missing'] });

    expect(await screen.findByText('未找到')).toBeInTheDocument();
  });

  it('无权访问该仪表盘：显示无权访问', async () => {
    dashboardsBackend({
      dashboards: [overview()],
      run: overviewRunner,
      fault: (request) =>
        request.method === 'GET' && request.path === '/api/v1/dashboards/overview'
          ? errorResponse(403, 'FORBIDDEN', '无权访问仪表盘 overview')
          : undefined,
    });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });

    expect(await screen.findByText('无权访问')).toBeInTheDocument();
  });
});

describe('仪表盘：筛选', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('按定义渲染筛选；改筛选后按新值重新取数，清除后不带筛选', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    await screen.findByRole('region', { name: '订单数' });

    const region = screen.getByLabelText('大区');
    expect(
      within(region)
        .getAllByRole('option')
        .map((option) => option.textContent),
    ).toEqual(['全部', 'east', 'west', 'north', 'south']);

    await user.selectOptions(region, 'west');

    await waitFor(() =>
      expect(backend.dataRequests.at(-1)?.body).toEqual({ filters: { region: 'west' } }),
    );

    await user.click(screen.getByRole('button', { name: '清除筛选' }));

    await waitFor(() =>
      expect(backend.dataRequests.at(-1)?.body).toEqual({ filters: { region: null } }),
    );
  });

  it('数字与日期筛选：按类型渲染输入框，取值按类型发送', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({
      dashboards: [
        makeDashboard({
          id: 'typed',
          title: '带筛选的',
          filters: [AMOUNT_FILTER, SINCE_FILTER],
          widgets: [
            makeWidget({ id: 'w1', title: '订单数', type: 'metric', mapping: { value: 'n' } }),
          ],
        }),
      ],
      run: overviewRunner,
    });
    renderApp({ initialEntries: ['/dashboards?id=typed'] });
    await screen.findByRole('region', { name: '订单数' });

    const amount = screen.getByLabelText('最小金额');
    const since = screen.getByLabelText('起始日期');
    expect(amount).toHaveAttribute('type', 'number');
    expect(since).toHaveAttribute('type', 'date');

    await user.type(amount, '100');
    await waitFor(() =>
      expect(backend.dataRequests.at(-1)?.body).toEqual({
        filters: { min_amount: 100, since: null },
      }),
    );

    await user.type(since, '2026-01-01');
    await waitFor(() =>
      expect(backend.dataRequests.at(-1)?.body).toEqual({
        filters: { min_amount: 100, since: '2026-01-01' },
      }),
    );
  });

  it('应用筛选后地址栏包含已应用的筛选值', async () => {
    const user = userEvent.setup();
    dashboardsBackend({ dashboards: [typedDashboard()], run: overviewRunner });
    const { router } = renderApp({ initialEntries: ['/dashboards?id=typed'] });
    await screen.findByRole('region', { name: '订单数' });

    await user.selectOptions(screen.getByLabelText('大区'), 'west');
    await user.type(screen.getByLabelText('最小金额'), '100');
    await user.type(screen.getByLabelText('起始日期'), '2026-01-01');

    await waitFor(() =>
      expect(router.state.location.search).toEqual({
        id: 'typed',
        f_region: 'west',
        f_min_amount: '100',
        f_since: '2026-01-01',
      }),
    );
  });

  it('刷新后按地址栏中的筛选值取数，显示与刷新前一致', async () => {
    const backend = dashboardsBackend({ dashboards: [typedDashboard()], run: overviewRunner });
    renderApp({
      initialEntries: ['/dashboards?id=typed&f_region=west&f_min_amount=100&f_since=2026-01-01'],
    });
    await screen.findByRole('region', { name: '订单数' });

    await waitFor(() =>
      expect(backend.dataRequests[0]?.body).toEqual({
        filters: { region: 'west', min_amount: 100, since: '2026-01-01' },
      }),
    );
    expect(screen.getByLabelText('大区')).toHaveValue('west');
    expect(screen.getByLabelText('最小金额')).toHaveValue(100);
    expect(screen.getByLabelText('起始日期')).toHaveValue('2026-01-01');
  });

  it('清除筛选后地址栏不再包含筛选值，组件恢复为不带筛选的数据', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    const { router } = renderApp({
      initialEntries: ['/dashboards?id=overview&f_region=west'],
    });
    await screen.findByRole('region', { name: '订单数' });
    await waitFor(() =>
      expect(backend.dataRequests.at(-1)?.body).toEqual({ filters: { region: 'west' } }),
    );

    await user.click(screen.getByRole('button', { name: '清除筛选' }));

    await waitFor(() => expect(router.state.location.search).toEqual({ id: 'overview' }));
    await waitFor(() =>
      expect(backend.dataRequests.at(-1)?.body).toEqual({ filters: { region: null } }),
    );
  });

  it('地址栏里不属于当前仪表盘的筛选参数不参与取数，改筛选时一并清掉', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    const { router } = renderApp({
      initialEntries: ['/dashboards?id=overview&f_min_amount=100'],
    });
    await screen.findByRole('region', { name: '订单数' });
    await waitFor(() =>
      expect(backend.dataRequests[0]?.body).toEqual({ filters: { region: null } }),
    );

    await user.selectOptions(screen.getByLabelText('大区'), 'west');

    await waitFor(() =>
      expect(router.state.location.search).toEqual({ id: 'overview', f_region: 'west' }),
    );
  });

  it('没有定义筛选时不显示筛选栏', async () => {
    dashboardsBackend({
      dashboards: [
        makeDashboard({
          id: 'plain',
          title: '无筛选',
          widgets: [
            makeWidget({ id: 'w1', title: '订单数', type: 'metric', mapping: { value: 'n' } }),
          ],
        }),
      ],
      run: overviewRunner,
    });
    renderApp({ initialEntries: ['/dashboards?id=plain'] });
    await screen.findByRole('region', { name: '订单数' });

    expect(screen.queryByRole('group', { name: '筛选' })).not.toBeInTheDocument();
  });
});

/** 三种类型的筛选各一个，组件是一个指标卡。 */
function typedDashboard() {
  return makeDashboard({
    id: 'typed',
    title: '带筛选的',
    filters: [REGION_FILTER, AMOUNT_FILTER, SINCE_FILTER],
    widgets: [makeWidget({ id: 'w1', title: '订单数', type: 'metric', mapping: { value: 'n' } })],
  });
}

/** 取数请求的闸门：放行之前请求一直挂起，进行中状态不会因为机器慢而一闪而过。 */
function dataGate(): { wait: () => Promise<void>; release: () => void } {
  let release!: () => void;
  const opened = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { wait: () => opened, release };
}

describe('仪表盘：刷新', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('手动刷新：重新取数，期间显示进行中状态', async () => {
    const user = userEvent.setup();
    const gate = dataGate();
    let requests = 0;
    const backend = dashboardsBackend({
      dashboards: [overview()],
      run: overviewRunner,
      // 首次取数立即返回；刷新触发的取数先挂起，放行前「刷新中」一直在。
      waitForData: () => (++requests === 1 ? Promise.resolve() : gate.wait()),
    });
    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    const metric = await screen.findByRole('region', { name: '订单数' });
    expect(await within(metric).findByText('52')).toBeInTheDocument();
    expect(screen.queryByText('刷新中')).not.toBeInTheDocument();
    const before = backend.dataRequests.length;

    await user.click(screen.getByRole('button', { name: '刷新' }));

    expect(await screen.findByText('刷新中')).toBeInTheDocument();
    await waitFor(() => expect(backend.dataRequests.length).toBe(before + 1));
    gate.release();
    // 刷新结束后数值可能与刷新前相同，没有稳定的正向文本可等；这里等的是「刷新结束」这一
    // 正向状态迁移，不是「不该发生的事」，所以保留 waitFor（与本文件另两处移出的写法不同）。
    await waitFor(() => expect(screen.queryByText('刷新中')).not.toBeInTheDocument());
  });

  it('自动刷新：按所选间隔定时重新取数并显示已启用，关闭后不再定时取数', async () => {
    const user = userEvent.setup();
    const backend = dashboardsBackend({ dashboards: [overview()], run: overviewRunner });
    // 受控时钟：只接管长间隔的定时器（记录下来、清掉时抹掉），其余照常走真实定时器。
    const active = new Map<number, { callback: () => void; delay: number }>();
    const realSetInterval = globalThis.setInterval;
    const realClearInterval = globalThis.clearInterval;
    vi.spyOn(globalThis, 'setInterval').mockImplementation(((
      callback: TimerHandler,
      delay?: number,
      ...args: unknown[]
    ) => {
      if (typeof delay === 'number' && delay >= 1000) {
        const handle = 5000 + active.size;
        active.set(handle, { callback: callback as () => void, delay });
        return handle as unknown as ReturnType<typeof setInterval>;
      }
      return realSetInterval(callback, delay, ...args);
    }) as typeof setInterval);
    vi.spyOn(globalThis, 'clearInterval').mockImplementation(((handle: unknown) => {
      active.delete(handle as number);
      realClearInterval(handle as ReturnType<typeof setInterval>);
    }) as typeof clearInterval);

    renderApp({ initialEntries: ['/dashboards?id=overview'] });
    const metric = await screen.findByRole('region', { name: '订单数' });
    expect(await within(metric).findByText('52')).toBeInTheDocument();
    expect(screen.queryByText('刷新中')).not.toBeInTheDocument();
    const before = backend.dataRequests.length;

    await user.selectOptions(screen.getByLabelText('自动刷新'), '30000');

    expect(await screen.findByText(/已启用自动刷新/)).toHaveTextContent('30 秒');
    const timer = [...active.values()].find((item) => item.delay === 30000);
    expect(timer).toBeDefined();

    act(() => {
      timer?.callback();
    });
    await waitFor(() => expect(backend.dataRequests.length).toBe(before + 1));

    await user.selectOptions(screen.getByLabelText('自动刷新'), '0');

    expect(screen.queryByText(/已启用自动刷新/)).not.toBeInTheDocument();
    // 定时器已清掉，之后不会再定时取数。
    expect(active.size).toBe(0);
  });
});
