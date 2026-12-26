import { useState } from 'react';
import { AsyncBoundary, type AsyncBoundaryQuery } from '@/app/async-boundary';
import { EmptyState, LoadingState } from '@/components/feedback';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import type { QueryHistoryEntry, QueryRunStatus } from '@/lib/api';
import { formatDateTime, formatNumber } from '@/lib/format';
import { cn } from '@/lib/utils';
import { useClearHistory } from './queries';

const STATUS_LABELS: Record<QueryRunStatus, string> = {
  succeeded: '成功',
  rejected: '被拒绝',
  failed: '失败',
};

const STATUS_VARIANTS: Record<QueryRunStatus, 'success' | 'warning' | 'destructive'> = {
  succeeded: 'success',
  rejected: 'warning',
  failed: 'destructive',
};

export interface HistoryPanelProps {
  query: AsyncBoundaryQuery<QueryHistoryEntry[]>;
  /** 点击一条历史：把它的 SQL 填进编辑器。 */
  onPick: (sql: string) => void;
  /** 地址里要定位的历史条目：标出它。 */
  locatedId?: string;
}

/** 执行历史：按时间倒序列出每次尝试，点一条就回填编辑器；清空需要确认。 */
export function HistoryPanel({ query, onPick, locatedId }: HistoryPanelProps) {
  const [confirming, setConfirming] = useState(false);
  const clear = useClearHistory();
  const hasEntries = (query.data?.length ?? 0) > 0;

  return (
    <section aria-label="执行历史" className="flex min-h-0 flex-1 flex-col border-t border-border">
      <div className="flex h-9 shrink-0 items-center justify-between gap-2 px-3">
        <h2 className="text-sm font-medium">执行历史</h2>
        {confirming ? (
          <div className="flex items-center gap-1">
            <Button
              size="sm"
              variant="destructive"
              disabled={clear.isPending}
              onClick={() => {
                clear.mutate();
                setConfirming(false);
              }}
            >
              确认清空
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setConfirming(false)}>
              取消
            </Button>
          </div>
        ) : (
          <Button
            size="sm"
            variant="ghost"
            disabled={!hasEntries}
            onClick={() => setConfirming(true)}
          >
            清空历史
          </Button>
        )}
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto p-2">
        <AsyncBoundary
          query={query}
          isEmpty={(entries) => entries.length === 0}
          loading={<LoadingState variant="list" rows={3} />}
          empty={
            <EmptyState title="还没有执行记录" description="每次运行都会在这里留下一条记录。" />
          }
        >
          {(entries) => (
            <ul aria-label="历史列表" className="flex flex-col gap-1">
              {entries.map((entry) => (
                <li key={entry.id}>
                  <button
                    type="button"
                    aria-current={entry.id === locatedId ? 'true' : undefined}
                    onClick={() => onPick(entry.sql)}
                    className={cn(
                      'flex w-full flex-col gap-1 rounded-md border border-transparent px-1.5 py-1.5 text-left outline-none transition-colors hover:bg-accent focus-visible:ring-1 focus-visible:ring-ring',
                      entry.id === locatedId && 'border-border bg-accent',
                    )}
                  >
                    <span className="line-clamp-2 break-all font-mono text-xs text-foreground">
                      {entry.sql}
                    </span>
                    <span className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground">
                      <Badge variant={STATUS_VARIANTS[entry.status]}>
                        {STATUS_LABELS[entry.status]}
                      </Badge>
                      <span className="font-mono">{entry.user_id}</span>
                      <span className="font-mono tabular-nums">
                        {formatDateTime(entry.executed_at)}
                      </span>
                      <span className="tabular-nums">{formatNumber(entry.row_count)} 行</span>
                      <span className="tabular-nums">{formatNumber(entry.elapsed_ms)} ms</span>
                    </span>
                    {entry.error && (
                      <span className="line-clamp-2 text-xs text-destructive">{entry.error}</span>
                    )}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </AsyncBoundary>
      </div>
    </section>
  );
}
