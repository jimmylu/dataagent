import type { ApiClient, RequestOptions } from '../client';
import type {
  Dashboard,
  DashboardData,
  DashboardFilter,
  DashboardRevision,
  DashboardSummary,
  DashboardWidget,
  WidgetInput,
  WidgetLayout,
  WidgetResult,
} from '../types';

export type { WidgetInput };

/** 仪表盘接口（`/api/v1/dashboards`）。 */

export function listDashboards(
  client: ApiClient,
  options: RequestOptions = {},
): Promise<DashboardSummary[]> {
  return client
    .get<{ dashboards: DashboardSummary[] }>('/dashboards', options)
    .then((body) => body.dashboards);
}

export function createDashboard(
  client: ApiClient,
  title: string,
  options: RequestOptions = {},
): Promise<Dashboard> {
  return client.post<Dashboard>('/dashboards', { title }, options);
}

export function getDashboard(
  client: ApiClient,
  dashboardId: string,
  options: RequestOptions = {},
): Promise<Dashboard> {
  return client.get<Dashboard>(`/dashboards/${dashboardId}`, options);
}

export function renameDashboard(
  client: ApiClient,
  dashboardId: string,
  title: string,
  options: RequestOptions = {},
): Promise<Dashboard> {
  return client.patch<Dashboard>(`/dashboards/${dashboardId}`, { title }, options);
}

export function deleteDashboard(
  client: ApiClient,
  dashboardId: string,
  options: RequestOptions = {},
): Promise<void> {
  return client.delete<void>(`/dashboards/${dashboardId}`, options);
}

export interface SavedWidget {
  dashboard: Dashboard;
  widget: DashboardWidget;
}

export function addWidget(
  client: ApiClient,
  dashboardId: string,
  input: WidgetInput,
  options: RequestOptions = {},
): Promise<SavedWidget> {
  return client.post<SavedWidget>(`/dashboards/${dashboardId}/widgets`, input, options);
}

export type WidgetPatch = Partial<Omit<WidgetInput, 'layout'>> & { layout?: WidgetLayout };

export function updateWidget(
  client: ApiClient,
  dashboardId: string,
  widgetId: string,
  patch: WidgetPatch,
  options: RequestOptions = {},
): Promise<SavedWidget> {
  return client.put<SavedWidget>(`/dashboards/${dashboardId}/widgets/${widgetId}`, patch, options);
}

export function removeWidget(
  client: ApiClient,
  dashboardId: string,
  widgetId: string,
  options: RequestOptions = {},
): Promise<void> {
  return client.delete<void>(`/dashboards/${dashboardId}/widgets/${widgetId}`, options);
}

export interface LayoutItem extends WidgetLayout {
  id: string;
}

/** 布局必须包含仪表盘的全部组件，且每个组件只出现一次。 */
export function setLayout(
  client: ApiClient,
  dashboardId: string,
  layout: LayoutItem[],
  options: RequestOptions = {},
): Promise<Dashboard> {
  return client
    .put<{ dashboard: Dashboard }>(`/dashboards/${dashboardId}/layout`, { layout }, options)
    .then((body) => body.dashboard);
}

export function setFilters(
  client: ApiClient,
  dashboardId: string,
  filters: DashboardFilter[],
  options: RequestOptions = {},
): Promise<Dashboard> {
  return client.put<Dashboard>(`/dashboards/${dashboardId}/filters`, { filters }, options);
}

/** 回到最近一次修改之前的版本。 */
export function undo(
  client: ApiClient,
  dashboardId: string,
  options: RequestOptions = {},
): Promise<Dashboard> {
  return client.post<Dashboard>(`/dashboards/${dashboardId}/undo`, undefined, options);
}

export function listRevisions(
  client: ApiClient,
  dashboardId: string,
  options: RequestOptions = {},
): Promise<DashboardRevision[]> {
  return client
    .get<{ revisions: DashboardRevision[] }>(`/dashboards/${dashboardId}/revisions`, options)
    .then((body) => body.revisions);
}

export type FilterValues = Record<string, string | number | null | undefined>;

/** 每个组件的数据；一个组件失败不影响其他组件。 */
export function fetchData(
  client: ApiClient,
  dashboardId: string,
  filters: FilterValues = {},
  options: RequestOptions = {},
): Promise<DashboardData> {
  return client.post<DashboardData>(`/dashboards/${dashboardId}/data`, { filters }, options);
}

/** 一个组件的数据（重试）：只重新执行这一个组件的查询，带上已应用的筛选。 */
export function fetchWidgetData(
  client: ApiClient,
  dashboardId: string,
  widgetId: string,
  filters: FilterValues = {},
  options: RequestOptions = {},
): Promise<WidgetResult> {
  return client.post<WidgetResult>(
    `/dashboards/${dashboardId}/widgets/${widgetId}/data`,
    { filters },
    options,
  );
}
