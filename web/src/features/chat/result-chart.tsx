import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Area,
  AreaChart,
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  Legend,
  Line,
  LineChart,
  Pie,
  PieChart,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { type ChartPlan, pieSlices } from './chart-plan';
import type { Row } from './columns';
import { formatCell } from './result-table';

export type ChartKind = 'bar' | 'line' | 'area' | 'pie';

export const CHART_KINDS: readonly { kind: ChartKind; label: string }[] = [
  { kind: 'bar', label: '柱状图' },
  { kind: 'line', label: '折线图' },
  { kind: 'area', label: '面积图' },
  { kind: 'pie', label: '饼图' },
];

export function chartKindLabel(kind: ChartKind): string {
  return CHART_KINDS.find((item) => item.kind === kind)?.label ?? kind;
}

const CHART_HEIGHT = 260;
const FALLBACK_WIDTH = 640;
/** 分类色按固定顺序取自主题 token（深色表面上已校验），组件里不写死颜色。 */
const SERIES_COLOR = (index: number): string => `var(--chart-${index + 1})`;
const AXIS_TICK = { fill: 'var(--muted-foreground)', fontSize: 12 };
const AXIS_LINE = { stroke: 'var(--border)' };

const plainFormat = new Intl.NumberFormat('zh-CN');
const compactFormat = new Intl.NumberFormat('zh-CN', {
  notation: 'compact',
  maximumFractionDigits: 1,
});

/** 容器宽度：ResizeObserver 不可用或尚未测量时用兜底宽度，图表始终能画出来。 */
function useElementWidth(): { ref: React.RefObject<HTMLDivElement | null>; width: number } {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(FALLBACK_WIDTH);

  useEffect(() => {
    const node = ref.current;
    if (!node || typeof ResizeObserver === 'undefined') {
      return;
    }
    const observer = new ResizeObserver((entries) => {
      const next = entries.at(-1)?.contentRect.width;
      if (next && next > 0) {
        setWidth(Math.floor(next));
      }
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  return { ref, width };
}

interface TooltipEntry {
  dataKey?: string | number;
  name?: string;
  value?: unknown;
  color?: string;
}

interface ChartTooltipProps {
  active?: boolean;
  payload?: TooltipEntry[];
  label?: string;
}

/** 悬停读数：数值在前、系列名在后，用短线段标识系列，文字只用文字 token。 */
function ChartTooltip({ active, payload, label }: ChartTooltipProps) {
  if (!active || !payload?.length) {
    return null;
  }
  return (
    <div className="rounded-md border border-border bg-popover px-2 py-1.5 text-xs shadow-md">
      {label !== undefined && label !== '' && <p className="mb-1 text-muted-foreground">{label}</p>}
      {payload.map((entry, index) => (
        <div key={String(entry.dataKey ?? index)} className="flex items-center gap-2">
          <span
            aria-hidden="true"
            className="h-0.5 w-3 shrink-0"
            style={{ backgroundColor: entry.color }}
          />
          <span className="font-medium tabular-nums text-foreground">
            {formatCell(entry.value)}
          </span>
          <span className="text-muted-foreground">{entry.name}</span>
        </div>
      ))}
    </div>
  );
}

function legendFormatter(value: unknown): React.ReactNode {
  return <span className="text-xs text-muted-foreground">{String(value)}</span>;
}

export interface ResultChartProps {
  kind: ChartKind;
  plan: Extract<ChartPlan, { ok: true }>;
  rows: readonly Row[];
}

/**
 * 结果图表：维度列是分类轴，数值列是数值轴，单一数值轴。
 * 表格视图始终可用，图表只是同一份数据的另一种读法。
 */
export function ResultChart({ kind, plan, rows }: ResultChartProps) {
  const { ref, width } = useElementWidth();
  const { dimension, series, droppedSeries } = plan;

  const compactAxis = useMemo(() => {
    let max = 0;
    for (const row of rows) {
      for (const column of series) {
        const value = row[column];
        if (typeof value === 'number' && Number.isFinite(value)) {
          max = Math.max(max, Math.abs(value));
        }
      }
    }
    return max >= 10_000;
  }, [rows, series]);

  const tickFormatter = (value: number): string =>
    compactAxis ? compactFormat.format(value) : plainFormat.format(value);

  const frame = { width, height: CHART_HEIGHT, margin: { top: 8, right: 12, bottom: 4, left: 0 } };
  const legend =
    series.length > 1 ? (
      <Legend formatter={legendFormatter} iconType={kind === 'line' ? 'line' : 'rect'} />
    ) : null;

  const cartesian = (children: React.ReactNode): React.ReactNode => (
    <>
      {/* 网格与轴线是比表面亮一级的实线细线，不抢数据的戏。 */}
      <CartesianGrid vertical={false} stroke="var(--border)" />
      <XAxis
        dataKey={dimension}
        tick={AXIS_TICK}
        tickLine={false}
        axisLine={AXIS_LINE}
        minTickGap={16}
      />
      <YAxis
        tick={AXIS_TICK}
        tickLine={false}
        axisLine={false}
        width={52}
        tickFormatter={tickFormatter}
      />
      {children}
    </>
  );

  const slices = useMemo(
    () => (kind === 'pie' ? pieSlices(rows, dimension, series[0]) : []),
    [kind, rows, dimension, series],
  );

  return (
    <div className="flex min-w-0 flex-col gap-1">
      <div
        ref={ref}
        role="img"
        aria-label={`${chartKindLabel(kind)}：分类轴 ${dimension}，数值轴 ${series.join('、')}`}
        className="min-w-0"
      >
        {kind === 'bar' && (
          <BarChart {...frame} data={rows as Row[]} barGap={2}>
            {cartesian(
              <>
                <Tooltip content={<ChartTooltip />} cursor={{ fill: 'var(--muted)' }} />
                {legend}
                {series.map((column, index) => (
                  <Bar
                    key={column}
                    dataKey={column}
                    name={column}
                    fill={SERIES_COLOR(index)}
                    maxBarSize={24}
                    radius={[4, 4, 0, 0]}
                    isAnimationActive={false}
                  />
                ))}
              </>,
            )}
          </BarChart>
        )}
        {kind === 'line' && (
          <LineChart {...frame} data={rows as Row[]}>
            {cartesian(
              <>
                <Tooltip content={<ChartTooltip />} cursor={{ stroke: 'var(--border)' }} />
                {legend}
                {series.map((column, index) => (
                  <Line
                    key={column}
                    type="monotone"
                    dataKey={column}
                    name={column}
                    stroke={SERIES_COLOR(index)}
                    strokeWidth={2}
                    dot={{
                      r: 4,
                      fill: SERIES_COLOR(index),
                      stroke: 'var(--card)',
                      strokeWidth: 2,
                    }}
                    activeDot={{ r: 5 }}
                    isAnimationActive={false}
                  />
                ))}
              </>,
            )}
          </LineChart>
        )}
        {kind === 'area' && (
          <AreaChart {...frame} data={rows as Row[]}>
            {cartesian(
              <>
                <Tooltip content={<ChartTooltip />} cursor={{ stroke: 'var(--border)' }} />
                {legend}
                {series.map((column, index) => (
                  <Area
                    key={column}
                    type="monotone"
                    dataKey={column}
                    name={column}
                    stroke={SERIES_COLOR(index)}
                    fill={SERIES_COLOR(index)}
                    fillOpacity={0.1}
                    strokeWidth={2}
                    isAnimationActive={false}
                  />
                ))}
              </>,
            )}
          </AreaChart>
        )}
        {kind === 'pie' && (
          <PieChart width={width} height={CHART_HEIGHT}>
            <Pie
              data={slices}
              dataKey="value"
              nameKey="name"
              outerRadius={CHART_HEIGHT / 2 - 40}
              stroke="var(--card)"
              strokeWidth={2}
              isAnimationActive={false}
            >
              {slices.map((slice, index) => (
                <Cell
                  key={slice.name}
                  fill={slice.other ? 'var(--muted-foreground)' : SERIES_COLOR(index)}
                />
              ))}
            </Pie>
            <Tooltip content={<ChartTooltip />} />
            <Legend formatter={legendFormatter} iconType="rect" />
          </PieChart>
        )}
      </div>
      {kind === 'pie' && series.length > 1 && (
        <p className="text-xs text-muted-foreground">饼图只画第一个数值列。</p>
      )}
      {droppedSeries.length > 0 && (
        <p className="text-xs text-muted-foreground">
          数值列超过八列，只画前八列（另有 {droppedSeries.length} 列未画）。
        </p>
      )}
    </div>
  );
}
