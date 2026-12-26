import { Pencil, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { AsyncBoundary, type AsyncBoundaryQuery } from '@/app/async-boundary';
import { EmptyState, LoadingState } from '@/components/feedback';
import { Button } from '@/components/ui/button';
import type { Dashboard, DashboardSummary } from '@/lib/api';
import { formatDateTime } from '@/lib/format';
import { cn } from '@/lib/utils';
import { ConfirmDialog, NameDialog } from './dialogs';
import { useCreateDashboard, useDeleteDashboard, useRenameDashboard } from './queries';

export interface DashboardListProps {
  query: AsyncBoundaryQuery<DashboardSummary[]>;
  selectedId: string | null;
  onSelect: (dashboardId: string) => void;
  /** 新建的仪表盘：页面打开它。 */
  onCreated: (dashboard: Dashboard) => void;
  onDeleted: (dashboardId: string) => void;
}

interface DashboardItemProps {
  dashboard: DashboardSummary;
  selected: boolean;
  onSelect: () => void;
  onRename: () => void;
  onDelete: () => void;
}

function DashboardItem({ dashboard, selected, onSelect, onRename, onDelete }: DashboardItemProps) {
  return (
    <li
      data-selected={selected ? 'true' : undefined}
      className={cn(
        'flex items-start gap-1 rounded-md border border-transparent p-1 transition-colors',
        selected && 'border-border bg-accent',
      )}
    >
      <button
        type="button"
        aria-current={selected ? 'true' : undefined}
        onClick={onSelect}
        className={cn(
          'flex min-w-0 flex-1 flex-col gap-0.5 rounded-sm px-1.5 py-1 text-left outline-none',
          'hover:bg-accent focus-visible:ring-1 focus-visible:ring-ring',
        )}
      >
        <span className="truncate text-sm text-foreground">{dashboard.title}</span>
        <span className="truncate text-xs text-muted-foreground">
          <span className="tabular-nums">{dashboard.widget_count}</span> 个组件 ·{' '}
          <span className="font-mono tabular-nums">{formatDateTime(dashboard.updated_at)}</span>
        </span>
      </button>
      <Button
        variant="ghost"
        size="icon"
        aria-label={`重命名仪表盘 ${dashboard.title}`}
        onClick={onRename}
      >
        <Pencil />
      </Button>
      <Button
        variant="ghost"
        size="icon"
        aria-label={`删除仪表盘 ${dashboard.title}`}
        onClick={onDelete}
      >
        <Trash2 />
      </Button>
    </li>
  );
}

/** 仪表盘列表：标题、组件数、更新时间；新建、重命名与删除（删除需确认）。 */
export function DashboardList({
  query,
  selectedId,
  onSelect,
  onCreated,
  onDeleted,
}: DashboardListProps) {
  const [creating, setCreating] = useState(false);
  const [renaming, setRenaming] = useState<DashboardSummary | null>(null);
  const [deleting, setDeleting] = useState<DashboardSummary | null>(null);
  const create = useCreateDashboard();
  const rename = useRenameDashboard();
  const remove = useDeleteDashboard();

  return (
    <section
      aria-label="仪表盘列表"
      className="flex w-72 shrink-0 flex-col border-r border-border bg-card"
    >
      <div className="flex h-12 shrink-0 items-center justify-between border-b border-border px-3">
        <h2 className="text-sm font-medium">仪表盘</h2>
        <Button
          size="sm"
          variant="secondary"
          onClick={() => {
            create.reset();
            setCreating(true);
          }}
        >
          新建仪表盘
        </Button>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto p-2">
        <AsyncBoundary
          query={query}
          isEmpty={(dashboards) => dashboards.length === 0}
          loading={<LoadingState variant="list" rows={3} />}
          empty={<EmptyState title="还没有仪表盘" description="新建一个仪表盘，然后添加组件。" />}
        >
          {(dashboards) => (
            <ul aria-label="仪表盘" className="flex flex-col gap-1">
              {dashboards.map((dashboard) => (
                <DashboardItem
                  key={dashboard.id}
                  dashboard={dashboard}
                  selected={dashboard.id === selectedId}
                  onSelect={() => onSelect(dashboard.id)}
                  onRename={() => {
                    rename.reset();
                    setRenaming(dashboard);
                  }}
                  onDelete={() => {
                    remove.reset();
                    setDeleting(dashboard);
                  }}
                />
              ))}
            </ul>
          )}
        </AsyncBoundary>
      </div>

      <NameDialog
        open={creating}
        title="新建仪表盘"
        description="新建的仪表盘是空的，添加组件后才会显示数据。"
        label="名称"
        submitLabel="创建"
        pending={create.isPending}
        error={create.error}
        onOpenChange={setCreating}
        onSubmit={(title) => {
          create.mutate(title, {
            onSuccess: (dashboard) => {
              setCreating(false);
              onCreated(dashboard);
            },
          });
        }}
      />

      <NameDialog
        open={renaming !== null}
        title="重命名仪表盘"
        description="新名称会显示在列表与页面标题上。"
        label="名称"
        initialValue={renaming?.title}
        submitLabel="保存"
        pending={rename.isPending}
        error={rename.error}
        onOpenChange={(open) => {
          if (!open) {
            setRenaming(null);
          }
        }}
        onSubmit={(title) => {
          if (!renaming) {
            return;
          }
          rename.mutate(
            { dashboardId: renaming.id, title },
            {
              onSuccess: () => {
                setRenaming(null);
              },
            },
          );
        }}
      />

      <ConfirmDialog
        open={deleting !== null}
        title="删除仪表盘"
        description={`删除「${deleting?.title ?? ''}」后无法恢复。`}
        pending={remove.isPending}
        error={remove.error}
        onOpenChange={(open) => {
          if (!open) {
            setDeleting(null);
          }
        }}
        onConfirm={() => {
          if (!deleting) {
            return;
          }
          remove.mutate(deleting.id, {
            onSuccess: () => {
              setDeleting(null);
              onDeleted(deleting.id);
            },
          });
        }}
      />
    </section>
  );
}
