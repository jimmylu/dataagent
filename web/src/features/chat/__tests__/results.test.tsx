import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Row } from '@/features/chat/columns';
import { ResultTable } from '@/features/chat/result-table';
import { SqlResultView } from '@/features/chat/sql-result';
import type { ChatSqlResultEvent } from '@/lib/api';
import { sqlResultEvent } from '@/test/chat-fixtures';

function result(overrides: Partial<ChatSqlResultEvent> = {}): ChatSqlResultEvent {
  return sqlResultEvent('m1', 1, overrides);
}

const BY_REGION = result();

function rowValues(column: string): string[] {
  const table = screen.getByRole('table');
  return within(table)
    .getAllByRole('row')
    .slice(1)
    .map((row) => within(row).getAllByRole('cell')[column === 'region' ? 0 : 1].textContent ?? '');
}

function bodyRows(): HTMLElement[] {
  return within(screen.getByRole('table')).getAllByRole('row').slice(1);
}

function firstRowRegion(): string {
  return within(bodyRows()[0]).getAllByRole('cell')[0].textContent ?? '';
}

function manyRows(count: number): Row[] {
  return Array.from({ length: count }, (_, index) => ({ region: `r${index}`, n: index }));
}

/**
 * jsdom 没有布局：给表格的滚动容器一个高度、给数据行一个行高，虚拟列表才能量出可见窗口。
 * 真实浏览器里这两个值来自布局。
 */
function stubTableLayout(height: number, rowHeight: number): void {
  vi.spyOn(Element.prototype, 'clientHeight', 'get').mockImplementation(function (this: Element) {
    return this.getAttribute('data-slot') === 'table-wrapper' ? height : 0;
  });
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.tagName === 'TR' ? rowHeight : 0;
  });
}

describe('问数：结果表格', () => {
  it('显示列名与所有返回行', () => {
    render(<SqlResultView result={BY_REGION} />);

    const table = screen.getByRole('table');
    expect(within(table).getByRole('columnheader', { name: 'region' })).toBeInTheDocument();
    expect(within(table).getByRole('columnheader', { name: 'n' })).toBeInTheDocument();
    expect(rowValues('region')).toEqual(['east', 'west']);
    expect(rowValues('n')).toEqual(['52', '31']);
  });

  it('按列排序：点击表头按该列排序，再次点击切换升降序', async () => {
    const user = userEvent.setup();
    render(
      <SqlResultView
        result={result({
          rows: [
            { region: 'west', n: 31 },
            { region: 'east', n: 52 },
            { region: 'north', n: 7 },
          ],
          row_count: 3,
        })}
      />,
    );

    const table = screen.getByRole('table');
    await user.click(within(table).getByRole('button', { name: 'n' }));
    expect(rowValues('n')).toEqual(['7', '31', '52']);
    expect(within(table).getByRole('columnheader', { name: 'n' })).toHaveAttribute(
      'aria-sort',
      'ascending',
    );

    await user.click(within(table).getByRole('button', { name: 'n' }));
    expect(rowValues('n')).toEqual(['52', '31', '7']);
    expect(within(table).getByRole('columnheader', { name: 'n' })).toHaveAttribute(
      'aria-sort',
      'descending',
    );

    // 换一列排序：文本列按字典序。
    await user.click(within(table).getByRole('button', { name: 'region' }));
    expect(rowValues('region')).toEqual(['east', 'north', 'west']);
  });

  it('空值排在最后，不随升降序跑到前面', async () => {
    const user = userEvent.setup();
    render(
      <SqlResultView
        result={result({
          rows: [
            { region: 'east', n: null },
            { region: 'west', n: 31 },
            { region: 'north', n: 7 },
          ],
          row_count: 3,
        })}
      />,
    );

    const table = screen.getByRole('table');
    await user.click(within(table).getByRole('button', { name: 'n' }));
    expect(rowValues('n')).toEqual(['7', '31', '—']);
    await user.click(within(table).getByRole('button', { name: 'n' }));
    expect(rowValues('n')).toEqual(['31', '7', '—']);
  });

  it('达到行数上限：显示已截断的提示与实际返回行数', () => {
    render(<SqlResultView result={result({ truncated: true, row_count: 1000 })} />);

    expect(screen.getByText(/已截断/)).toHaveTextContent('1000');
    expect(screen.getByRole('table')).toBeInTheDocument();
  });

  it('未截断时不显示截断提示', () => {
    render(<SqlResultView result={BY_REGION} />);

    expect(screen.queryByText(/已截断/)).not.toBeInTheDocument();
  });
});

describe('问数：结果表格（大数据量）', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('超过 100 行：只渲染可见窗口里的行，窗口外的数据不进入页面', async () => {
    stubTableLayout(330, 33);
    render(<ResultTable columns={['region', 'n']} rows={manyRows(500)} />);

    await waitFor(() => expect(bodyRows().length).toBeLessThan(100));
    expect(bodyRows().length).toBeGreaterThan(0);
    expect(screen.getByText('r0')).toBeInTheDocument();
    expect(screen.queryByText('r499')).not.toBeInTheDocument();
    // 表格声明总行数、每行带行号，读屏软件才知道窗口外还有数据。
    expect(screen.getByRole('table')).toHaveAttribute('aria-rowcount', '501');
    expect(bodyRows()[0]).toHaveAttribute('aria-rowindex', '2');
  });

  it('恰好 100 行：仍直接渲染全部行', () => {
    stubTableLayout(330, 33);
    render(<ResultTable columns={['region', 'n']} rows={manyRows(100)} />);

    expect(bodyRows()).toHaveLength(100);
    expect(screen.getByText('r99')).toBeInTheDocument();
  });

  it('超过 100 行时排序作用于全部行：窗口首行是全局最值，而不是未排序时的首行', async () => {
    stubTableLayout(330, 33);
    const user = userEvent.setup();
    const rows = manyRows(500);
    // 全局最小值与最大值都放在数据末尾，排序前的可见窗口里看不到它们。
    rows[499] = { region: 'min', n: -1 };
    rows[498] = { region: 'max', n: 999 };
    render(<ResultTable columns={['region', 'n']} rows={rows} />);
    await waitFor(() => expect(bodyRows().length).toBeLessThan(100));
    expect(firstRowRegion()).toBe('r0');

    await user.click(screen.getByRole('button', { name: 'n' }));
    expect(firstRowRegion()).toBe('min');
    await user.click(screen.getByRole('button', { name: 'n' }));
    expect(firstRowRegion()).toBe('max');
  });
});

describe('问数：结果图表', () => {
  it('切换为图表：按所选类型绘制，维度列为分类轴，数值列为数值轴', async () => {
    const user = userEvent.setup();
    const { container } = render(<SqlResultView result={BY_REGION} />);

    await user.click(screen.getByRole('button', { name: '图表' }));

    const chart = screen.getByRole('img', { name: /柱状图/ });
    expect(chart).toHaveAccessibleName(/region/);
    expect(chart).toHaveAccessibleName(/n/);
    // 分类轴刻度来自维度列。
    const ticks = [...container.querySelectorAll('.recharts-xAxis-tick-labels text')].map(
      (tick) => tick.textContent,
    );
    expect(ticks).toEqual(['east', 'west']);
    expect(container.querySelectorAll('g.recharts-bar-rectangle')).toHaveLength(2);
    expect(screen.queryByRole('table')).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '折线图' }));
    expect(screen.getByRole('img', { name: /折线图/ })).toBeInTheDocument();
    expect(container.querySelectorAll('path.recharts-line-curve')).toHaveLength(1);
    expect(container.querySelectorAll('g.recharts-bar-rectangle')).toHaveLength(0);

    await user.click(screen.getByRole('button', { name: '面积图' }));
    expect(screen.getByRole('img', { name: /面积图/ })).toBeInTheDocument();
    expect(container.querySelectorAll('g.recharts-area')).toHaveLength(1);

    await user.click(screen.getByRole('button', { name: '饼图' }));
    expect(screen.getByRole('img', { name: /饼图/ })).toBeInTheDocument();
    expect(container.querySelectorAll('g.recharts-pie-sector')).toHaveLength(2);
  });

  it('切回表格：再次显示结果表格', async () => {
    const user = userEvent.setup();
    render(<SqlResultView result={BY_REGION} />);

    await user.click(screen.getByRole('button', { name: '图表' }));
    expect(screen.queryByRole('table')).not.toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '表格' }));
    expect(screen.getByRole('table')).toBeInTheDocument();
    expect(screen.queryByRole('img')).not.toBeInTheDocument();
  });

  it('多个数值列：每个数值列是一条系列，并给出图例', async () => {
    const user = userEvent.setup();
    const { container } = render(
      <SqlResultView
        result={result({
          columns: ['region', 'orders', 'revenue'],
          rows: [
            { region: 'east', orders: 52, revenue: 1200 },
            { region: 'west', orders: 31, revenue: 800 },
          ],
          row_count: 2,
        })}
      />,
    );

    await user.click(screen.getByRole('button', { name: '图表' }));

    expect(container.querySelectorAll('g.recharts-bar-rectangle')).toHaveLength(4);
    expect(screen.getByText('orders')).toBeInTheDocument();
    expect(screen.getByText('revenue')).toBeInTheDocument();
  });

  it('只有数值列：图表入口不可用并说明原因', () => {
    render(
      <SqlResultView
        result={result({
          columns: ['orders', 'revenue'],
          rows: [{ orders: 1, revenue: 2 }],
          row_count: 1,
        })}
      />,
    );

    expect(screen.getByRole('button', { name: '图表' })).toBeDisabled();
    expect(screen.getByText(/只有数值列/)).toBeInTheDocument();
  });

  it('只有一列：图表入口不可用并说明原因', () => {
    render(
      <SqlResultView
        result={result({ columns: ['region'], rows: [{ region: 'east' }], row_count: 1 })}
      />,
    );

    expect(screen.getByRole('button', { name: '图表' })).toBeDisabled();
    expect(screen.getByText(/只有一列/)).toBeInTheDocument();
  });

  it('没有数值列：图表入口不可用并说明原因', () => {
    render(
      <SqlResultView
        result={result({
          columns: ['region', 'city'],
          rows: [{ region: 'east', city: '上海' }],
          row_count: 1,
        })}
      />,
    );

    expect(screen.getByRole('button', { name: '图表' })).toBeDisabled();
    expect(screen.getByText(/没有数值列/)).toBeInTheDocument();
  });
});
