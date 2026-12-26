import { useNavigate, useSearch } from '@tanstack/react-router';
import { useDashboardsQuery } from '@/app/queries';
import { getSurface } from '@/app/routes';
import { EmptyState } from '@/components/feedback';
import { usePageContext } from '@/features/code/page-context';
import { DashboardList } from '@/features/dashboards/dashboard-list';
import { DashboardView } from '@/features/dashboards/dashboard-view';
import { useDashboardQuery } from '@/features/dashboards/queries';
import type { Dashboard } from '@/lib/api';

export function DashboardsPage() {
  const surface = getSurface('dashboards');
  // 地址里的 ?id= 是“当前打开的仪表盘”；Genie Code 步骤里的对象引用也靠它定位。
  const { id } = useSearch({ from: '/dashboards' });
  const navigate = useNavigate({ from: '/dashboards' });
  const dashboards = useDashboardsQuery();
  const detail = useDashboardQuery(id ?? null);

  const open = (dashboardId: string | null): void => {
    void navigate({ search: dashboardId ? { id: dashboardId } : {} });
  };

  usePageContext({
    page: 'dashboards',
    title: detail.data?.title ?? surface.label,
    selection: id ? { type: 'dashboard', id } : undefined,
    summary: {
      dashboards: (dashboards.data ?? []).map((dashboard) => ({
        id: dashboard.id,
        title: dashboard.title,
        widgetCount: dashboard.widget_count,
      })),
      ...(detail.data
        ? {
            widgets: detail.data.widgets.map((widget) => ({
              id: widget.id,
              title: widget.title,
              type: widget.type,
            })),
            filters: detail.data.filters.map((filter) => ({
              name: filter.name,
              label: filter.label,
              type: filter.type,
            })),
          }
        : {}),
    },
  });

  return (
    <div className="flex h-full min-w-0">
      <DashboardList
        query={dashboards}
        selectedId={id ?? null}
        onSelect={(dashboardId) => open(dashboardId)}
        onCreated={(dashboard: Dashboard) => open(dashboard.id)}
        onDeleted={(dashboardId) => {
          if (dashboardId === id) {
            open(null);
          }
        }}
      />

      {id ? (
        <DashboardView dashboardId={id} />
      ) : (
        <div className="flex min-w-0 flex-1 flex-col gap-4 p-6">
          <header className="flex flex-col gap-1">
            <h1 className="text-base font-semibold tracking-tight">{surface.label}</h1>
            <p className="max-w-2xl text-xs leading-relaxed text-muted-foreground">
              {surface.description}
            </p>
          </header>
          <EmptyState title="选择一个仪表盘" description="从左侧列表打开一个仪表盘，或新建一个。" />
        </div>
      )}
    </div>
  );
}
