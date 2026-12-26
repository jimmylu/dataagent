import {
  type Column,
  createColumnHelper,
  createSortedRowModel,
  type ReactTable,
  rowSortingFeature,
  type SortFn,
  type SortingState,
  tableFeatures,
  useTable,
} from '@tanstack/react-table';
import { useVirtualizer, type Virtualizer } from '@tanstack/react-virtual';
import { ArrowDown, ArrowUp, ArrowUpDown } from 'lucide-react';
import { useMemo, useRef, useState } from 'react';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { formatNumber } from '@/lib/format';
import { cn } from '@/lib/utils';
import { isNumericColumn, type Row } from './columns';

export function formatCell(value: unknown): string {
  if (value === null || value === undefined) {
    return '—';
  }
  if (typeof value === 'number') {
    return Number.isFinite(value) ? formatNumber(value) : String(value);
  }
  if (typeof value === 'string') {
    return value;
  }
  if (typeof value === 'boolean') {
    return value ? '是' : '否';
  }
  return JSON.stringify(value);
}

/** 行数超过这个阈值才启用行虚拟化；阈值以下直接渲染全部行，行为不变。 */
const VIRTUAL_THRESHOLD = 100;
/** 虚拟化时滚动区域的最高高度（约十二行），超过后在区域内滚动。 */
const VIRTUAL_MAX_HEIGHT = 'max-h-[26rem]';
/** 行高（px）：20px 行高 + 上下各 6px 内边距 + 1px 下边框。 */
const ROW_HEIGHT = 33;
/** 可见窗口上下各多渲染的行数。 */
const OVERSCAN = 5;
/** 单元格两侧内边距（px-3）。 */
const CELL_PADDING_PX = 24;
/** 表头里的排序图标与间距。 */
const HEAD_EXTRA_PX = 16;
/** 一个字符的估算宽度（px）：表头 12px 字号，文本单元格与等宽数字 14px 字号。 */
const HEAD_UNIT_PX = 6.6;
const TEXT_UNIT_PX = 7.6;
const NUMERIC_UNIT_PX = 8.4;

const features = tableFeatures({
  rowSortingFeature,
  sortedRowModel: createSortedRowModel(),
});
const helper = createColumnHelper<typeof features, Row>();
type ResultTableInstance = ReactTable<typeof features, Row>;

function compareValues(a: unknown, b: unknown): number {
  if (typeof a === 'number' && typeof b === 'number') {
    return a - b;
  }
  return String(a).localeCompare(String(b), 'zh-CN');
}

/** 只比较有值的单元格；空值由列上的 sortUndefined 处理，升降序都排在最后。 */
const sortByValue: SortFn<typeof features, Row> = (rowA, rowB, columnId) =>
  compareValues(rowA.getValue(columnId), rowB.getValue(columnId));

function buildColumns(columns: readonly string[]) {
  return helper.columns(
    columns.map((column) =>
      helper.accessor((row) => row[column] ?? undefined, {
        id: column,
        header: column,
        cell: ({ getValue }) => formatCell(getValue()),
        sortFn: sortByValue,
        // 空值（null 与 undefined）统一成 undefined：无论升序降序都排在最后。
        sortUndefined: 'last',
      }),
    ),
  );
}

/** 文本的显示宽度：半角算 1，全角（中日韩文字与全角标点）算 2。 */
function textUnits(text: string): number {
  let units = 0;
  for (const char of text) {
    units += (char.codePointAt(0) ?? 0) > 0x2e7f ? 2 : 1;
  }
  return units;
}

/**
 * 虚拟化时的列宽（px）：按表头与全部单元格文本里最长的值估算。
 * 虚拟化的行按绝对定位排布，不参与表格的列宽计算，所以列宽必须先定下来。
 */
function columnWidths(
  columns: readonly string[],
  rows: readonly Row[],
  numeric: ReadonlySet<string>,
): Map<string, number> {
  const widths = new Map<string, number>();
  for (const column of columns) {
    const unit = numeric.has(column) ? NUMERIC_UNIT_PX : TEXT_UNIT_PX;
    let units = (textUnits(column) * HEAD_UNIT_PX) / unit;
    for (const row of rows) {
      units = Math.max(units, textUnits(formatCell(row[column])));
    }
    widths.set(column, Math.ceil(units * unit) + CELL_PADDING_PX + HEAD_EXTRA_PX);
  }
  return widths;
}

interface SortHeadProps {
  column: Column<typeof features, Row>;
  numeric: boolean;
  /** 虚拟化时的固定列宽；直接渲染时列宽由表格自己算。 */
  width?: number;
}

function SortHead({ column, numeric, width }: SortHeadProps) {
  const sorted = column.getIsSorted();
  const Icon = sorted === 'asc' ? ArrowUp : sorted === 'desc' ? ArrowDown : ArrowUpDown;
  return (
    <TableHead
      numeric={numeric}
      aria-sort={sorted === 'asc' ? 'ascending' : sorted === 'desc' ? 'descending' : 'none'}
      className={cn(width !== undefined && 'grow shrink-0 basis-auto')}
      style={width === undefined ? undefined : { width }}
    >
      <button
        type="button"
        onClick={column.getToggleSortingHandler()}
        className={cn(
          'inline-flex items-center gap-1 rounded-sm outline-none hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring',
          numeric && 'flex-row-reverse',
        )}
      >
        {column.id}
        <Icon aria-hidden="true" className="size-3 opacity-60" />
      </button>
    </TableHead>
  );
}

interface BodyProps {
  table: ResultTableInstance;
  numeric: ReadonlySet<string>;
}

/** 阈值以下：直接渲染全部行。 */
function DirectBody({ table, numeric }: BodyProps) {
  return (
    <TableBody>
      {table.getRowModel().rows.map((row) => (
        // 结果行没有标识，表格按位置生成行号作为键。
        <TableRow key={row.id}>
          {row.getAllCells().map((cell) => (
            <TableCell key={cell.id} numeric={numeric.has(cell.column.id)}>
              <table.FlexRender cell={cell} />
            </TableCell>
          ))}
        </TableRow>
      ))}
    </TableBody>
  );
}

interface VirtualBodyProps extends BodyProps {
  widths: ReadonlyMap<string, number>;
  virtualizer: Virtualizer<HTMLDivElement, Element>;
}

/** 超过阈值：只渲染可见窗口里的行，滚动时由虚拟列表换入换出；排序作用于全部行。 */
function VirtualBody({ table, numeric, widths, virtualizer }: VirtualBodyProps) {
  const rows = table.getRowModel().rows;

  return (
    <TableBody className="relative grid" style={{ height: virtualizer.getTotalSize() }}>
      {virtualizer.getVirtualItems().map((item) => {
        const row = rows[item.index];
        return (
          <TableRow
            key={row.id}
            ref={virtualizer.measureElement}
            data-index={item.index}
            aria-rowindex={item.index + 2}
            className="absolute top-0 left-0 flex w-full border-0 border-b"
            style={{ transform: `translateY(${item.start}px)` }}
          >
            {row.getAllCells().map((cell) => (
              <TableCell
                key={cell.id}
                numeric={numeric.has(cell.column.id)}
                className="grow shrink-0 basis-auto whitespace-nowrap"
                style={{ width: widths.get(cell.column.id) }}
              >
                <table.FlexRender cell={cell} />
              </TableCell>
            ))}
          </TableRow>
        );
      })}
    </TableBody>
  );
}

export interface ResultTableProps {
  columns: readonly string[];
  rows: readonly Row[];
}

/** 查询结果表格：列名与数据行，按列排序，数值列右对齐、等宽数字。 */
export function ResultTable({ columns, rows }: ResultTableProps) {
  const [sorting, setSorting] = useState<SortingState>([]);
  const scrollRef = useRef<HTMLDivElement>(null);
  const numeric = useMemo(
    () => new Set(columns.filter((column) => isNumericColumn(rows, column))),
    [columns, rows],
  );
  const columnDefs = useMemo(() => buildColumns(columns), [columns]);
  const virtual = rows.length > VIRTUAL_THRESHOLD;
  const widths = useMemo(
    () => (virtual ? columnWidths(columns, rows, numeric) : null),
    [columns, rows, numeric, virtual],
  );
  const table = useTable({
    features,
    columns: columnDefs,
    data: rows,
    state: { sorting },
    onSortingChange: setSorting,
    // 首次点击升序，再次点击降序，不回到未排序；一次只按一列排序。
    enableSortingRemoval: false,
    enableMultiSort: false,
    sortDescFirst: false,
  });
  const modelRows = table.getRowModel().rows;
  // 虚拟列表要读滚动容器，钩子必须放在渲染这个容器的组件里：容器是先于本组件的
  // 布局副作用挂上 ref 的，放到渲染表体的子组件里会读不到它。
  const virtualizer = useVirtualizer({
    enabled: virtual,
    count: virtual ? modelRows.length : 0,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    getItemKey: (index) => modelRows[index].id,
    overscan: OVERSCAN,
  });

  return (
    <Table
      containerRef={virtual ? scrollRef : undefined}
      containerClassName={cn(virtual && `${VIRTUAL_MAX_HEIGHT} overflow-auto`)}
      className={cn(virtual && 'grid w-max min-w-full')}
      aria-rowcount={virtual ? rows.length + 1 : undefined}
    >
      <TableHeader className={cn(virtual && 'sticky top-0 z-10 grid bg-background')}>
        {table.getHeaderGroups().map((group) => (
          <TableRow key={group.id} className={cn(virtual && 'flex w-full border-0')}>
            {group.headers.map((header) => (
              <SortHead
                key={header.id}
                column={header.column}
                numeric={numeric.has(header.column.id)}
                width={widths?.get(header.column.id)}
              />
            ))}
          </TableRow>
        ))}
      </TableHeader>
      {virtual && widths ? (
        <VirtualBody table={table} numeric={numeric} widths={widths} virtualizer={virtualizer} />
      ) : (
        <DirectBody table={table} numeric={numeric} />
      )}
    </Table>
  );
}
