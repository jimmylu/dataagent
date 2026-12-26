import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { api } from '@/app/api';
import { queryKeys } from '@/app/queries';
import { useIdentityStore } from '@/app/state/identity';
import {
  type DashboardData,
  type DashboardFilter,
  type FilterValues,
  isApiError,
  type LayoutItem,
  type WidgetInput,
  type WidgetPatch,
  type WidgetResult,
} from '@/lib/api';

/**
 * 仪表盘的查询键：全部以 `['dashboards']` 开头，详情、数据与修订在后面带上对象标识。
 * Genie Code 改动仪表盘后（`features/code/invalidation.ts` 按资源类型失效第一段），
 * 列表、当前仪表盘、组件数据与修订会一起重新拉取。
 */
export const dashboardKeys = {
  list: queryKeys.dashboards,
  detail: (dashboardId: string) => ['dashboards', dashboardId] as const,
  data: (dashboardId: string, filters: FilterValues) =>
    ['dashboards', dashboardId, 'data', filters] as const,
  revisions: (dashboardId: string) => ['dashboards', dashboardId, 'revisions'] as const,
};

export function useDashboardQuery(dashboardId: string | null) {
  return useQuery({
    queryKey: dashboardKeys.detail(dashboardId ?? ''),
    queryFn: ({ signal }) => api.dashboards.getDashboard(dashboardId as string, { signal }),
    enabled: dashboardId !== null,
  });
}

/** 全部组件的数据；`intervalMs` 为自动刷新间隔，null 表示不定时取数。 */
export function useDashboardDataQuery(
  dashboardId: string | null,
  filters: FilterValues,
  intervalMs: number | null,
) {
  return useQuery({
    queryKey: dashboardKeys.data(dashboardId ?? '', filters),
    queryFn: ({ signal }) => api.dashboards.fetchData(dashboardId as string, filters, { signal }),
    enabled: dashboardId !== null,
    refetchInterval: intervalMs ?? false,
    // 自动刷新是用户明确开的：窗口失去焦点时也照常按间隔取数。
    refetchIntervalInBackground: true,
  });
}

/** 可撤销的修订；没有修订时撤销不可用。 */
export function useDashboardRevisionsQuery(dashboardId: string | null) {
  return useQuery({
    queryKey: dashboardKeys.revisions(dashboardId ?? ''),
    queryFn: ({ signal }) => api.dashboards.listRevisions(dashboardId as string, { signal }),
    enabled: dashboardId !== null,
  });
}

/** 写操作成功后让仪表盘相关的查询全部重取：列表、详情、数据与修订。 */
function useDashboardMutation<TData, TVariables>(
  mutationFn: (variables: TVariables) => Promise<TData>,
) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.dashboards });
    },
  });
}

export function useCreateDashboard() {
  return useDashboardMutation((title: string) => api.dashboards.createDashboard(title));
}

export interface RenameDashboardInput {
  dashboardId: string;
  title: string;
}

export function useRenameDashboard() {
  return useDashboardMutation(({ dashboardId, title }: RenameDashboardInput) =>
    api.dashboards.renameDashboard(dashboardId, title),
  );
}

export function useDeleteDashboard() {
  return useDashboardMutation((dashboardId: string) => api.dashboards.deleteDashboard(dashboardId));
}

export interface AddWidgetInput {
  dashboardId: string;
  input: WidgetInput;
}

export function useAddWidget() {
  return useDashboardMutation(({ dashboardId, input }: AddWidgetInput) =>
    api.dashboards.addWidget(dashboardId, input),
  );
}

export interface UpdateWidgetInput {
  dashboardId: string;
  widgetId: string;
  patch: WidgetPatch;
}

export function useUpdateWidget() {
  return useDashboardMutation(({ dashboardId, widgetId, patch }: UpdateWidgetInput) =>
    api.dashboards.updateWidget(dashboardId, widgetId, patch),
  );
}

export interface RemoveWidgetInput {
  dashboardId: string;
  widgetId: string;
}

export function useRemoveWidget() {
  return useDashboardMutation(({ dashboardId, widgetId }: RemoveWidgetInput) =>
    api.dashboards.removeWidget(dashboardId, widgetId),
  );
}

export interface SetLayoutInput {
  dashboardId: string;
  layout: LayoutItem[];
}

export function useSetLayout() {
  return useDashboardMutation(({ dashboardId, layout }: SetLayoutInput) =>
    api.dashboards.setLayout(dashboardId, layout),
  );
}

export interface SetFiltersInput {
  dashboardId: string;
  filters: DashboardFilter[];
}

export function useSetFilters() {
  return useDashboardMutation(({ dashboardId, filters }: SetFiltersInput) =>
    api.dashboards.setFilters(dashboardId, filters),
  );
}

export function useUndoDashboard() {
  return useDashboardMutation((dashboardId: string) => api.dashboards.undo(dashboardId));
}

export interface RetryWidgetInput {
  dashboardId: string;
  widgetId: string;
  filters: FilterValues;
  /** 发起重试时的身份；结果只写回同一身份的数据。 */
  userId: string;
}

/** 换掉某个组件的取数结果，其余组件原样保留。 */
function replaceWidget(
  data: DashboardData | undefined,
  widget: WidgetResult,
): DashboardData | undefined {
  if (!data) {
    return data;
  }
  return {
    ...data,
    widgets: data.widgets.map((current) => (current.id === widget.id ? widget : current)),
  };
}

/**
 * 组件级重试：只重新执行这一个组件的查询，结果写回当前取数缓存里该组件的位置；
 * 整页刷新与自动刷新仍走 `useDashboardDataQuery`。
 */
export function useRetryWidget() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ dashboardId, widgetId, filters }: RetryWidgetInput) =>
      api.dashboards.fetchWidgetData(dashboardId, widgetId, filters),
    onSuccess: (result, { dashboardId, filters, userId }) => {
      // 身份在途中切换过：结果属于上一身份，不写进新身份的数据。
      if (useIdentityStore.getState().userId !== userId) {
        return;
      }
      queryClient.setQueryData<DashboardData>(
        dashboardKeys.data(dashboardId, filters),
        (previous) => replaceWidget(previous, result),
      );
    },
    onError: (error, { dashboardId, widgetId, filters, userId }) => {
      if (useIdentityStore.getState().userId !== userId) {
        return;
      }
      const failure: WidgetResult = {
        id: widgetId,
        status: 'error',
        error: {
          code: isApiError(error) ? error.code : 'REQUEST_FAILED',
          message: error instanceof Error ? error.message : String(error),
        },
      };
      queryClient.setQueryData<DashboardData>(
        dashboardKeys.data(dashboardId, filters),
        (previous) => replaceWidget(previous, failure),
      );
    },
  });
}
