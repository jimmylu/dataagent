import type { Dashboard, DashboardFilter, DashboardWidget } from '@/lib/api';
import type { QueryRunner } from '@/test/workspace-backend';

/** 仪表盘页测试用的数据：每个用例都现造一份，避免用例之间共享被桩改过的对象。 */

export function makeWidget(
  overrides: Partial<DashboardWidget> & Pick<DashboardWidget, 'id' | 'title' | 'type'>,
): DashboardWidget {
  return {
    sql: 'SELECT 1 AS n',
    mapping: {},
    layout: { x: 0, y: 0, w: 6, h: 4 },
    ...overrides,
  };
}

export function makeDashboard(
  overrides: Partial<Dashboard> & Pick<Dashboard, 'id' | 'title'>,
): Dashboard {
  return {
    owner: 'alice',
    widgets: [],
    filters: [],
    created_at: '2026-12-24T00:00:00.000000Z',
    updated_at: '2026-12-24T08:30:00.000000Z',
    ...overrides,
  };
}

export const REGION_FILTER: DashboardFilter = {
  name: 'region',
  label: '大区',
  type: 'text',
  options: ['east', 'west', 'north', 'south'],
  default: null,
};

export const AMOUNT_FILTER: DashboardFilter = {
  name: 'min_amount',
  label: '最小金额',
  type: 'number',
  options: null,
  default: null,
};

export const SINCE_FILTER: DashboardFilter = {
  name: 'since',
  label: '起始日期',
  type: 'date',
  options: null,
  default: null,
};

/** 六种组件各一个，铺在 12 列栅格上，互不重叠。 */
export function overview(): Dashboard {
  return makeDashboard({
    id: 'overview',
    title: '经营总览',
    filters: [REGION_FILTER],
    widgets: [
      makeWidget({
        id: 'w-metric',
        title: '订单数',
        type: 'metric',
        sql: 'SELECT COUNT(*) AS n FROM sales.orders',
        mapping: { value: 'n' },
        layout: { x: 0, y: 0, w: 3, h: 2 },
      }),
      makeWidget({
        id: 'w-bar',
        title: '各区客户数',
        type: 'bar',
        sql: 'SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1',
        mapping: { x: 'region', y: 'n' },
        layout: { x: 3, y: 0, w: 9, h: 4 },
      }),
      makeWidget({
        id: 'w-line',
        title: '月度订单',
        type: 'line',
        sql: 'SELECT month, n FROM sales.orders',
        mapping: { x: 'month', y: 'n' },
        layout: { x: 0, y: 4, w: 6, h: 4 },
      }),
      makeWidget({
        id: 'w-area',
        title: '营收趋势',
        type: 'area',
        sql: 'SELECT month, revenue FROM sales.orders',
        mapping: { x: 'month', y: 'revenue' },
        layout: { x: 6, y: 4, w: 6, h: 4 },
      }),
      makeWidget({
        id: 'w-pie',
        title: '品类占比',
        type: 'pie',
        sql: 'SELECT category, revenue FROM sales.products',
        mapping: { category: 'category', value: 'revenue' },
        layout: { x: 0, y: 8, w: 6, h: 4 },
      }),
      makeWidget({
        id: 'w-table',
        title: '订单明细',
        type: 'table',
        sql: 'SELECT id, amount FROM sales.orders',
        mapping: {},
        layout: { x: 6, y: 8, w: 6, h: 4 },
      }),
    ],
  });
}

/** 按组件 SQL 给一份确定的行；列名与组件的字段映射对应。 */
export const overviewRunner: QueryRunner = (sql) => {
  if (/region/.test(sql)) {
    return {
      columns: ['region', 'n'],
      rows: [
        { region: 'east', n: 52 },
        { region: 'west', n: 31 },
      ],
    };
  }
  if (/COUNT\(\*\)/i.test(sql)) {
    return { columns: ['n'], rows: [{ n: 52 }] };
  }
  if (/month, n/.test(sql)) {
    return {
      columns: ['month', 'n'],
      rows: [
        { month: '2026-01', n: 10 },
        { month: '2026-02', n: 14 },
      ],
    };
  }
  if (/month, revenue/.test(sql)) {
    return {
      columns: ['month', 'revenue'],
      rows: [
        { month: '2026-01', revenue: 1000 },
        { month: '2026-02', revenue: 1400 },
      ],
    };
  }
  if (/category/.test(sql)) {
    return {
      columns: ['category', 'revenue'],
      rows: [
        { category: 'A', revenue: 60 },
        { category: 'B', revenue: 40 },
      ],
    };
  }
  return {
    columns: ['id', 'amount'],
    rows: [
      { id: 1, amount: 100 },
      { id: 2, amount: 200 },
    ],
  };
};
