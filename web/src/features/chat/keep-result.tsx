import { useMutation, useQueryClient } from '@tanstack/react-query';
import { Link, useNavigate } from '@tanstack/react-router';
import { useEffect, useId, useState } from 'react';
import { api } from '@/app/api';
import { queryKeys, useDashboardsQuery } from '@/app/queries';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { isApiError, type KeptResult, type WidgetType } from '@/lib/api';
import { cn } from '@/lib/utils';
import type { ChartPlan } from './chart-plan';
import { CHART_KINDS, type ChartKind } from './result-chart';

export interface KeepResultDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** 组件标题的默认值：这一轮的问题。 */
  question: string;
  sql: string;
  /** 结果能否画图，以及画图用哪些列。 */
  plan: ChartPlan;
  /** 打开时所处的图表类型；表格视图为 null。 */
  chartKind: ChartKind | null;
  /** 结果来自哪个页面：决定提交走哪一组页面动作；默认问数页。 */
  source?: 'chat' | 'sql';
}

type Target = 'existing' | 'new';

const TYPE_LABELS: Record<WidgetType, string> = {
  table: '表格',
  bar: '柱状图',
  line: '折线图',
  area: '面积图',
  pie: '饼图',
  metric: '指标卡',
};

/** 组件类型 → 字段映射；结果不适合画图时只有表格。 */
export function mappingFor(type: WidgetType, plan: ChartPlan): Record<string, string> {
  if (type === 'table' || !plan.ok) {
    return {};
  }
  if (type === 'pie') {
    return { category: plan.dimension, value: plan.series[0] };
  }
  return { x: plan.dimension, y: plan.series[0] };
}

function errorMessage(error: unknown): string {
  return isApiError(error) ? error.message : '加入仪表盘失败，请稍后重试。';
}

const control = cn(
  'flex h-control w-full rounded-md border border-input bg-transparent px-2.5 py-1 text-sm text-foreground',
  'outline-none focus-visible:border-ring focus-visible:ring-1 focus-visible:ring-ring',
  'disabled:cursor-not-allowed disabled:opacity-50',
);

/**
 * 把一条结果留在仪表盘上：加入已有仪表盘，或新建一个仪表盘并把它作为第一个组件。
 * 提交走结果所在页面的动作（问数页 `chat.add_to_dashboard` / `chat.create_dashboard`，
 * SQL 工作区 `sql.add_to_dashboard` / `sql.create_dashboard`），与 Genie Code 用的是同一实现。
 */
export function KeepResultDialog({
  open,
  onOpenChange,
  question,
  sql,
  plan,
  chartKind,
  source = 'chat',
}: KeepResultDialogProps) {
  const id = useId();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const dashboards = useDashboardsQuery();
  const [title, setTitle] = useState(question);
  const [type, setType] = useState<WidgetType>(chartKind ?? 'table');
  const [target, setTarget] = useState<Target | null>(null);
  const [dashboardId, setDashboardId] = useState('');
  const [dashboardTitle, setDashboardTitle] = useState('');
  const [kept, setKept] = useState<KeptResult | null>(null);

  // 每次打开都从当前视图重新起头。
  useEffect(() => {
    if (open) {
      setTitle(question);
      setType(chartKind ?? 'table');
      setTarget(null);
      setDashboardId('');
      setDashboardTitle('');
      setKept(null);
    }
  }, [open, question, chartKind]);

  const options = dashboards.data ?? [];
  const hasDashboards = options.length > 0;
  const mode: Target = target ?? (hasDashboards ? 'existing' : 'new');
  const selectedId = dashboardId || options[0]?.id || '';
  const types: WidgetType[] = plan.ok
    ? ['table', ...CHART_KINDS.map((item) => item.kind)]
    : ['table'];

  const keep = useMutation({
    mutationFn: (target: Target): Promise<KeptResult> => {
      const widget = { title: title.trim(), type, sql, mapping: mappingFor(type, plan) };
      const page = source === 'sql' ? api.queries : api.chat;
      return target === 'existing'
        ? page.addResultToDashboard(selectedId, widget)
        : page.createDashboardFromResult(dashboardTitle.trim(), widget);
    },
    onSuccess: (result, target) => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.dashboards });
      if (target === 'new') {
        // 新建的仪表盘就是目的地：创建成功后直接打开它，不停留在结果页。
        onOpenChange(false);
        void navigate({ to: '/dashboards', search: { id: result.dashboard.id } });
        return;
      }
      setKept(result);
    },
  });

  const ready =
    title.trim().length > 0 &&
    (mode === 'existing' ? selectedId.length > 0 : dashboardTitle.trim().length > 0);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>加入仪表盘</DialogTitle>
          <DialogDescription>
            把这条结果保存为仪表盘组件，组件的数据随仪表盘刷新。
          </DialogDescription>
        </DialogHeader>

        {kept ? (
          <div className="flex flex-col gap-3">
            <p className="text-sm">
              已加入仪表盘{' '}
              <Link
                to="/dashboards"
                search={{ id: kept.dashboard.id }}
                className="text-info underline underline-offset-2"
              >
                {kept.dashboard.title}
              </Link>
              。
            </p>
            <div className="flex justify-end">
              <Button onClick={() => onOpenChange(false)}>完成</Button>
            </div>
          </div>
        ) : (
          <div className="flex flex-col gap-3">
            <div className="flex flex-col gap-1">
              <label htmlFor={`${id}-title`} className="text-xs text-muted-foreground">
                组件标题
              </label>
              <Input
                id={`${id}-title`}
                value={title}
                maxLength={200}
                onChange={(event) => setTitle(event.target.value)}
              />
            </div>

            <div className="flex flex-col gap-1">
              <label htmlFor={`${id}-type`} className="text-xs text-muted-foreground">
                组件类型
              </label>
              <select
                id={`${id}-type`}
                className={control}
                value={type}
                onChange={(event) => setType(event.target.value as WidgetType)}
              >
                {types.map((item) => (
                  <option key={item} value={item}>
                    {TYPE_LABELS[item]}
                  </option>
                ))}
              </select>
              {!plan.ok && <p className="text-xs text-muted-foreground">{plan.reason}</p>}
            </div>

            {dashboards.isPending && (
              <p className="text-xs text-muted-foreground">正在加载仪表盘…</p>
            )}
            {dashboards.isError && (
              <p role="alert" className="text-xs text-destructive">
                {errorMessage(dashboards.error)}
              </p>
            )}

            {dashboards.isSuccess && (
              <fieldset className="m-0 flex min-w-0 flex-col gap-2 border-0 p-0">
                <legend className="text-xs text-muted-foreground">放到哪里</legend>
                {hasDashboards && (
                  <div className="flex flex-col gap-1">
                    <label className="flex cursor-pointer items-center gap-2 text-sm">
                      <input
                        type="radio"
                        name={`${id}-target`}
                        className="accent-foreground"
                        checked={mode === 'existing'}
                        onChange={() => setTarget('existing')}
                      />
                      加入已有仪表盘
                    </label>
                    {mode === 'existing' && (
                      <select
                        aria-label="仪表盘"
                        className={control}
                        value={selectedId}
                        onChange={(event) => setDashboardId(event.target.value)}
                      >
                        {options.map((dashboard) => (
                          <option key={dashboard.id} value={dashboard.id}>
                            {dashboard.title}
                          </option>
                        ))}
                      </select>
                    )}
                  </div>
                )}
                <div className="flex flex-col gap-1">
                  <label className="flex cursor-pointer items-center gap-2 text-sm">
                    <input
                      type="radio"
                      name={`${id}-target`}
                      className="accent-foreground"
                      checked={mode === 'new'}
                      onChange={() => setTarget('new')}
                    />
                    新建仪表盘
                  </label>
                  {mode === 'new' && (
                    <Input
                      aria-label="仪表盘名称"
                      value={dashboardTitle}
                      maxLength={200}
                      placeholder="例如：客户洞察"
                      onChange={(event) => setDashboardTitle(event.target.value)}
                    />
                  )}
                </div>
              </fieldset>
            )}

            {keep.isError && (
              <p role="alert" className="text-xs text-destructive">
                {errorMessage(keep.error)}
              </p>
            )}

            <div className="flex justify-end gap-2">
              <Button variant="ghost" onClick={() => onOpenChange(false)}>
                取消
              </Button>
              <Button onClick={() => keep.mutate(mode)} disabled={!ready || keep.isPending}>
                {keep.isPending ? '正在加入…' : '加入'}
              </Button>
            </div>
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
