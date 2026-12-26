import { AsyncBoundary, type AsyncBoundaryQuery } from '@/app/async-boundary';
import { EmptyState, LoadingState } from '@/components/feedback';
import type { TableSummary } from '@/lib/api';
import { formatNumber } from '@/lib/format';
import { cn } from '@/lib/utils';
import { groupBySchema } from './group';

export interface TableListProps {
  query: AsyncBoundaryQuery<TableSummary[]>;
  /** 地址里选中的表。 */
  selected: string | null;
  onSelect: (name: string) => void;
  /** 当前检索词：区分“没有可访问的表”与“没有匹配的表”。 */
  term: string;
}

/** 按库分组的表列表：表名、注释与列数。 */
export function TableList({ query, selected, onSelect, term }: TableListProps) {
  const needle = term.trim();
  return (
    <section
      aria-label="数据表"
      className="flex w-80 shrink-0 flex-col border-r border-border bg-card"
    >
      <div className="flex h-12 shrink-0 items-center justify-between border-b border-border px-3">
        <h2 className="text-sm font-medium">数据表</h2>
        {query.data && (
          <span className="font-mono text-xs tabular-nums text-muted-foreground">
            {formatNumber(query.data.length)} 张
          </span>
        )}
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto p-2">
        <AsyncBoundary
          query={query}
          isEmpty={(tables) => tables.length === 0}
          loading={<LoadingState variant="list" rows={4} />}
          empty={
            needle ? (
              <EmptyState
                title="没有匹配的表"
                description={`没有表名、列名或注释包含「${needle}」的表。`}
              />
            ) : (
              <EmptyState title="没有可访问的表" description="当前身份没有任何表权限。" />
            )
          }
        >
          {(tables) => (
            <div className="flex flex-col gap-3">
              {groupBySchema(tables).map((group) => (
                <section
                  key={group.schema}
                  aria-label={`库 ${group.schema}`}
                  className="flex flex-col gap-1"
                >
                  <h3 className="flex items-center justify-between px-1.5 text-xs font-medium text-muted-foreground">
                    <span className="font-mono">{group.schema}</span>
                    <span className="tabular-nums">{formatNumber(group.tables.length)}</span>
                  </h3>
                  <ul className="flex flex-col gap-0.5">
                    {group.tables.map((table) => (
                      <li key={table.name}>
                        <button
                          type="button"
                          aria-current={selected === table.name ? 'true' : undefined}
                          onClick={() => onSelect(table.name)}
                          className={cn(
                            'flex w-full items-center gap-2 rounded-md border border-transparent px-1.5 py-1.5 text-left outline-none transition-colors',
                            'hover:bg-accent focus-visible:ring-1 focus-visible:ring-ring',
                            selected === table.name && 'border-border bg-accent',
                          )}
                        >
                          <span className="flex min-w-0 flex-1 flex-col">
                            <span className="truncate font-mono text-sm text-foreground">
                              {table.name}
                            </span>
                            <span className="truncate text-xs text-muted-foreground">
                              {table.comment ?? '—'}
                            </span>
                          </span>
                          <span className="shrink-0 font-mono text-xs tabular-nums text-muted-foreground">
                            {formatNumber(table.column_count)} 列
                          </span>
                        </button>
                      </li>
                    ))}
                  </ul>
                </section>
              ))}
            </div>
          )}
        </AsyncBoundary>
      </div>
    </section>
  );
}
