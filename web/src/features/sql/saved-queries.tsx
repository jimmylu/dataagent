import { Trash2 } from 'lucide-react';
import { useState } from 'react';
import { AsyncBoundary, type AsyncBoundaryQuery } from '@/app/async-boundary';
import { EmptyState, ErrorState, LoadingState } from '@/components/feedback';
import { Button } from '@/components/ui/button';
import { ApiError, isApiError, type SavedQuery } from '@/lib/api';
import { formatDateTime } from '@/lib/format';
import { cn } from '@/lib/utils';
import { useDeleteQuery } from './queries';

export interface SavedQueriesPanelProps {
  query: AsyncBoundaryQuery<SavedQuery[]>;
  /** 地址里选中的查询标识。 */
  selectedId: string | undefined;
  /** 地址里的查询在列表里找不到。 */
  missing: boolean;
  /** 当前身份：只有创建者本人能看到删除入口。 */
  userId: string;
  onOpen: (id: string) => void;
  onDeleted: (id: string) => void;
}

function errorMessage(error: unknown): string {
  return isApiError(error) ? error.message : '删除失败，请稍后重试';
}

/**
 * 已保存的查询：点一条就在编辑器里打开它；删除需要确认。
 * 查询对所有身份可见，但只有创建者能删除，别人的查询标为只读、不给删除入口。
 */
export function SavedQueriesPanel({
  query,
  selectedId,
  missing,
  userId,
  onOpen,
  onDeleted,
}: SavedQueriesPanelProps) {
  const [pendingDelete, setPendingDelete] = useState<string | null>(null);
  const remove = useDeleteQuery();

  return (
    <section aria-label="已保存的查询" className="flex max-h-1/2 min-h-0 flex-col">
      <div className="flex h-9 shrink-0 items-center justify-between gap-2 px-3">
        <h2 className="text-sm font-medium">已保存的查询</h2>
        {query.data && (
          <span className="font-mono text-xs tabular-nums text-muted-foreground">
            {query.data.length}
          </span>
        )}
      </div>

      <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto p-2">
        {missing && selectedId && (
          <ErrorState
            error={new ApiError(404, 'NOT_FOUND', `没有这个已保存的查询：${selectedId}`)}
            title="未找到"
          />
        )}
        {remove.error && (
          <p role="alert" className="px-1 text-xs text-destructive">
            {errorMessage(remove.error)}
          </p>
        )}
        <AsyncBoundary
          query={query}
          isEmpty={(queries) => queries.length === 0}
          loading={<LoadingState variant="list" rows={3} />}
          empty={
            <EmptyState
              title="暂无保存的查询"
              description="把写好的 SQL 保存为查询后，会出现在这里。"
            />
          }
        >
          {(queries) => (
            <ul className="flex flex-col gap-0.5">
              {queries.map((item) => (
                <li key={item.id}>
                  {pendingDelete === item.id ? (
                    <div className="flex items-center gap-1 rounded-md border border-border px-1.5 py-1">
                      <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground">
                        删除「{item.name}」？
                      </span>
                      <Button
                        size="sm"
                        variant="destructive"
                        disabled={remove.isPending}
                        onClick={() => {
                          remove.mutate(item.id, {
                            onSuccess: () => onDeleted(item.id),
                            onSettled: () => setPendingDelete(null),
                          });
                        }}
                      >
                        确认删除
                      </Button>
                      <Button size="sm" variant="ghost" onClick={() => setPendingDelete(null)}>
                        取消
                      </Button>
                    </div>
                  ) : (
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        aria-current={selectedId === item.id ? 'true' : undefined}
                        onClick={() => onOpen(item.id)}
                        className={cn(
                          'flex min-w-0 flex-1 flex-col gap-0.5 rounded-md border border-transparent px-1.5 py-1.5 text-left outline-none transition-colors',
                          'hover:bg-accent focus-visible:ring-1 focus-visible:ring-ring',
                          selectedId === item.id && 'border-border bg-accent',
                        )}
                      >
                        <span className="truncate text-sm text-foreground">{item.name}</span>
                        <span className="flex items-center gap-2 text-xs text-muted-foreground">
                          <span className="font-mono">{item.owner}</span>
                          <span className="font-mono tabular-nums">
                            {formatDateTime(item.updated_at)}
                          </span>
                        </span>
                      </button>
                      {item.owner === userId ? (
                        <Button
                          variant="ghost"
                          size="icon"
                          aria-label={`删除查询 ${item.name}`}
                          onClick={() => setPendingDelete(item.id)}
                        >
                          <Trash2 />
                        </Button>
                      ) : (
                        <span className="shrink-0 px-1 text-xs text-muted-foreground">只读</span>
                      )}
                    </div>
                  )}
                </li>
              ))}
            </ul>
          )}
        </AsyncBoundary>
      </div>
    </section>
  );
}
