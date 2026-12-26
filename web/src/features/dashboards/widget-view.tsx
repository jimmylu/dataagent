import { ErrorState, LoadingState } from '@/components/feedback';
import type { ChartPlan } from '@/features/chat/chart-plan';
import { type ChartKind, ResultChart } from '@/features/chat/result-chart';
import { formatCell, ResultTable } from '@/features/chat/result-table';
import type { DashboardWidget, WidgetData, WidgetResult, WidgetType } from '@/lib/api';
import { widgetFailure } from './errors';

/** 组件类型的显示名；与后端 `WIDGET_TYPES` 一一对应。 */
export const WIDGET_TYPE_LABELS: Record<WidgetType, string> = {
  table: '表格',
  bar: '柱状图',
  line: '折线图',
  area: '面积图',
  pie: '饼图',
  metric: '指标卡',
};

type Plan = Extract<ChartPlan, { ok: true }>;

/** 按组件保存的字段映射决定画什么：分类轴与数值轴都必须在结果列里。 */
function planFor(widget: DashboardWidget, data: WidgetData): Plan | { ok: false; reason: string } {
  const { mapping } = widget;
  const dimension = widget.type === 'pie' ? mapping.category : mapping.x;
  const value = widget.type === 'pie' ? mapping.value : mapping.y;
  if (!dimension || !value) {
    return { ok: false, reason: '组件没有配置字段映射。' };
  }
  const missing = [dimension, value].filter((column) => !data.columns.includes(column));
  if (missing.length > 0) {
    return { ok: false, reason: `结果里没有映射的列：${missing.join('、')}` };
  }
  return { ok: true, dimension, series: [value], droppedSeries: [] };
}

function WidgetDataView({ widget, data }: { widget: DashboardWidget; data: WidgetData }) {
  const footer = (
    <p className="mt-2 text-xs text-muted-foreground tabular-nums">
      {data.row_count} 行 · {data.elapsed_ms} ms
      {data.truncated && <span className="text-warning"> · 已截断（达到行数上限）</span>}
    </p>
  );

  if (data.rows.length === 0) {
    return (
      <div>
        <p className="text-xs text-muted-foreground">查询没有返回数据。</p>
        {footer}
      </div>
    );
  }

  if (widget.type === 'table') {
    return (
      <div>
        <ResultTable columns={data.columns} rows={data.rows} />
        {footer}
      </div>
    );
  }

  if (widget.type === 'metric') {
    const column = widget.mapping.value;
    if (!column || !data.columns.includes(column)) {
      return (
        <p className="text-xs text-muted-foreground">
          结果里没有映射的列：{column ?? '（未配置）'}
        </p>
      );
    }
    return (
      <div className="flex flex-col gap-1">
        <p className="text-3xl font-semibold tracking-tight tabular-nums">
          {formatCell(data.rows[0][column])}
        </p>
        <p className="text-xs text-muted-foreground">{column}</p>
        {footer}
      </div>
    );
  }

  const plan = planFor(widget, data);
  if (!plan.ok) {
    return <p className="text-xs text-muted-foreground">{plan.reason}</p>;
  }
  return (
    <div>
      <ResultChart kind={widget.type as ChartKind} plan={plan} rows={data.rows} />
      {footer}
    </div>
  );
}

export interface WidgetBodyProps {
  widget: DashboardWidget;
  /** 这个组件的取数结果；还没有结果时为 undefined。 */
  result: WidgetResult | undefined;
  /** 正在取数：没有结果的组件显示骨架。 */
  fetching: boolean;
  onRetry: () => void;
}

/**
 * 一个组件的内容：加载骨架、组件级错误或数据。
 * 取数是一个请求，失败只落在出错的组件上，其他组件照常显示。
 */
export function WidgetBody({ widget, result, fetching, onRetry }: WidgetBodyProps) {
  if (!result) {
    return fetching ? (
      <LoadingState variant="text" rows={3} label={`加载 ${widget.title}`} />
    ) : (
      <p className="text-xs text-muted-foreground">还没有取到数据。</p>
    );
  }
  if (result.status === 'error') {
    return <ErrorState error={widgetFailure(result.error)} onRetry={onRetry} />;
  }
  return <WidgetDataView widget={widget} data={result} />;
}
