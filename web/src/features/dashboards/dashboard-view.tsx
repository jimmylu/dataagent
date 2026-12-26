import { useNavigate, useSearch } from '@tanstack/react-router';
import { useCallback, useMemo, useRef, useState } from 'react';
import { useIdentityStore } from '@/app/state/identity';
import { EmptyState, ErrorState, LoadingState } from '@/components/feedback';
import { Button } from '@/components/ui/button';
import type {
  Dashboard,
  DashboardWidget,
  FilterValues,
  WidgetLayout,
  WidgetResult,
} from '@/lib/api';
import { selectClass } from './controls';
import { ConfirmDialog } from './dialogs';
import { errorTitle, formError } from './errors';
import { nextSearch, searchFromValues, valuesFromSearch } from './filter-search';
import { FiltersBar } from './filters-bar';
import { FiltersDialog } from './filters-dialog';
import {
  useDashboardDataQuery,
  useDashboardQuery,
  useDashboardRevisionsQuery,
  useRemoveWidget,
  useRetryWidget,
  useSetLayout,
  useUndoDashboard,
} from './queries';
import { WidgetDialog } from './widget-dialog';
import { WidgetGrid } from './widget-grid';

const AUTO_REFRESH: readonly { value: number; label: string }[] = [
  { value: 0, label: '关闭' },
  { value: 30_000, label: '30 秒' },
  { value: 60_000, label: '1 分钟' },
  { value: 300_000, label: '5 分钟' },
];

interface DashboardContentProps {
  dashboardId: string;
  dashboard: Dashboard;
  /** 有可撤销的修订。 */
  canUndo: boolean;
}

function DashboardContent({ dashboardId, dashboard, canUndo }: DashboardContentProps) {
  const userId = useIdentityStore((state) => state.userId);
  const search = useSearch({ from: '/dashboards' });
  const navigate = useNavigate({ from: '/dashboards' });
  // 筛选值以地址栏为准：打开或刷新时从这里恢复，改筛选时写回去。
  const [values, setValues] = useState<Record<string, string | number | null>>(() =>
    valuesFromSearch(dashboard.filters, search),
  );
  const opened = useRef(dashboardId);
  if (opened.current !== dashboardId) {
    // 换了仪表盘：上一个的筛选值不带过来。
    opened.current = dashboardId;
    setValues(valuesFromSearch(dashboard.filters, search));
  }

  const applyFilters = (next: Record<string, string | number | null>): void => {
    setValues(next);
    void navigate({
      search: (previous) => nextSearch(previous, searchFromValues(dashboard.filters, next)),
      replace: true,
    });
  };
  const [intervalMs, setIntervalMs] = useState(0);
  const [editing, setEditing] = useState(false);
  const [widgetDialog, setWidgetDialog] = useState<{
    open: boolean;
    widget: DashboardWidget | null;
  }>({ open: false, widget: null });
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [deleting, setDeleting] = useState<DashboardWidget | null>(null);

  const filterValues = useMemo<FilterValues>(() => {
    const result: FilterValues = {};
    for (const filter of dashboard.filters) {
      const value = filter.name in values ? values[filter.name] : (filter.default ?? null);
      // 显式发 null：即使筛选有默认值，清除后也不再生效。
      result[filter.name] = value === '' ? null : value;
    }
    return result;
  }, [dashboard.filters, values]);

  const data = useDashboardDataQuery(dashboardId, filterValues, intervalMs > 0 ? intervalMs : null);
  const setLayout = useSetLayout();
  const removeWidget = useRemoveWidget();
  const undo = useUndoDashboard();
  const retry = useRetryWidget();

  const results = useMemo(() => {
    const map = new Map<string, WidgetResult>();
    for (const result of data.data?.widgets ?? []) {
      map.set(result.id, result);
    }
    return map;
  }, [data.data]);

  const commitLayout = useCallback(
    (changed: Record<string, WidgetLayout>) => {
      setLayout.mutate({
        dashboardId,
        // 布局必须包含全部组件，且每个组件只出现一次。
        layout: dashboard.widgets.map((widget) => ({
          id: widget.id,
          ...(changed[widget.id] ?? widget.layout),
        })),
      });
    },
    [dashboardId, dashboard.widgets, setLayout],
  );

  const autoRefresh = AUTO_REFRESH.find((option) => option.value === intervalMs);

  return (
    <>
      <div className="flex shrink-0 flex-col gap-2 border-b border-border px-4 py-2">
        <p className="text-xs text-muted-foreground">
          数据按当前身份{' '}
          <span className="font-mono text-foreground">{data.data?.user_id ?? userId}</span>{' '}
          的数据权限获取
        </p>
        <div className="flex flex-wrap items-center gap-2">
          <Button
            size="sm"
            variant="secondary"
            disabled={data.isFetching}
            onClick={() => {
              void data.refetch();
            }}
          >
            刷新
          </Button>
          {data.isFetching && (
            <span aria-live="polite" className="text-xs text-muted-foreground">
              刷新中
            </span>
          )}
          <label htmlFor="dashboard-auto-refresh" className="text-xs text-muted-foreground">
            自动刷新
          </label>
          <select
            id="dashboard-auto-refresh"
            className={selectClass}
            value={intervalMs}
            onChange={(event) => setIntervalMs(Number(event.target.value))}
          >
            {AUTO_REFRESH.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
          {intervalMs > 0 && (
            <span className="text-xs text-success">已启用自动刷新（每 {autoRefresh?.label}）</span>
          )}

          <Button
            size="sm"
            variant="outline"
            aria-pressed={editing}
            onClick={() => setEditing((value) => !value)}
          >
            {editing ? '完成编辑' : '编辑布局'}
          </Button>
          <Button
            size="sm"
            variant="outline"
            onClick={() => setWidgetDialog({ open: true, widget: null })}
          >
            添加组件
          </Button>
          <Button size="sm" variant="outline" onClick={() => setFiltersOpen(true)}>
            编辑筛选
          </Button>
          <Button
            size="sm"
            variant="outline"
            disabled={!canUndo || undo.isPending}
            onClick={() => undo.mutate(dashboardId)}
          >
            撤销
          </Button>
        </div>
        {undo.isError && (
          <p role="alert" className="text-xs text-destructive">
            {formError(undo.error)}
          </p>
        )}
        {setLayout.isError && (
          <p role="alert" className="text-xs text-destructive">
            {formError(setLayout.error)}
          </p>
        )}
      </div>

      <FiltersBar
        filters={dashboard.filters}
        values={filterValues}
        onChange={(name, value) => applyFilters({ ...values, [name]: value })}
        onClear={() =>
          applyFilters(Object.fromEntries(dashboard.filters.map((filter) => [filter.name, null])))
        }
      />

      <div className="min-h-0 flex-1 overflow-auto p-4">
        {data.isError ? (
          <ErrorState
            title={errorTitle(data.error)}
            error={data.error}
            onRetry={() => {
              void data.refetch();
            }}
          />
        ) : dashboard.widgets.length === 0 ? (
          <EmptyState
            title="这个仪表盘还没有组件"
            description="点「添加组件」填入标题、查询、类型与字段映射，组件会出现在这里。"
          />
        ) : (
          <WidgetGrid
            widgets={dashboard.widgets}
            results={results}
            fetching={data.isPending || data.isFetching}
            editing={editing}
            onRetry={(widget) =>
              retry.mutate({ dashboardId, widgetId: widget.id, filters: filterValues, userId })
            }
            onCommitLayout={commitLayout}
            onEditWidget={(widget) => setWidgetDialog({ open: true, widget })}
            onDeleteWidget={setDeleting}
          />
        )}
      </div>

      <WidgetDialog
        open={widgetDialog.open}
        dashboardId={dashboardId}
        widget={widgetDialog.widget}
        onOpenChange={(open) => setWidgetDialog((previous) => ({ ...previous, open }))}
      />

      <FiltersDialog
        open={filtersOpen}
        dashboardId={dashboardId}
        filters={dashboard.filters}
        onOpenChange={setFiltersOpen}
      />

      <ConfirmDialog
        open={deleting !== null}
        title="删除组件"
        description={`删除组件「${deleting?.title ?? ''}」后无法恢复。`}
        pending={removeWidget.isPending}
        error={removeWidget.error}
        onOpenChange={(open) => {
          if (!open) {
            setDeleting(null);
          }
        }}
        onConfirm={() => {
          if (!deleting) {
            return;
          }
          removeWidget.mutate(
            { dashboardId, widgetId: deleting.id },
            { onSuccess: () => setDeleting(null) },
          );
        }}
      />
    </>
  );
}

export interface DashboardViewProps {
  dashboardId: string;
}

/**
 * 打开的仪表盘：标题与标识、身份标注、刷新与自动刷新、筛选栏与组件栅格。
 * 标识在详情到达之前就渲染，地址里的 `?id=` 立刻能在页面上看到。
 */
export function DashboardView({ dashboardId }: DashboardViewProps) {
  const detail = useDashboardQuery(dashboardId);
  const revisions = useDashboardRevisionsQuery(dashboardId);

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex shrink-0 items-center gap-2 border-b border-border px-4 py-3">
        <h2 className="truncate text-sm font-medium">{detail.data?.title ?? '仪表盘'}</h2>
        <span className="shrink-0 font-mono text-xs text-muted-foreground">{dashboardId}</span>
      </header>

      {detail.isPending ? (
        <div className="p-4">
          <LoadingState variant="text" rows={4} label="加载仪表盘" />
        </div>
      ) : detail.isError ? (
        <div className="p-4">
          <ErrorState
            title={errorTitle(detail.error)}
            error={detail.error}
            onRetry={() => {
              void detail.refetch();
            }}
          />
        </div>
      ) : (
        <DashboardContent
          dashboardId={dashboardId}
          dashboard={detail.data}
          canUndo={(revisions.data?.length ?? 0) > 0}
        />
      )}
    </div>
  );
}
