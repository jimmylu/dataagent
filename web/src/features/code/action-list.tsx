import { AsyncBoundary, type AsyncBoundaryQuery } from '@/app/async-boundary';
import { LoadingState } from '@/components/feedback';
import { Badge } from '@/components/ui/badge';
import type { ActionDescription, CodePage } from '@/lib/api';
import { useActionsQuery } from './queries';

function ActionGroup({
  title,
  query,
}: {
  title: string;
  query: AsyncBoundaryQuery<ActionDescription[]>;
}) {
  return (
    <div className="mb-3 last:mb-0">
      <h3 className="mb-1 text-xs font-medium text-muted-foreground">{title}</h3>
      <AsyncBoundary
        query={query}
        isEmpty={(actions) => actions.length === 0}
        loading={<LoadingState variant="list" rows={2} />}
        empty={<p className="text-xs text-muted-foreground">（暂无）</p>}
      >
        {(actions) => (
          <ul className="flex flex-col gap-1.5">
            {actions.map((action) => (
              <li key={action.name} className="flex min-w-0 flex-col gap-0.5">
                <span className="flex flex-wrap items-center gap-1.5">
                  <span className="font-mono text-xs text-foreground">{action.name}</span>
                  {action.destructive && <Badge variant="warning">删除类</Badge>}
                  {!action.mutates && <Badge variant="outline">只读</Badge>}
                </span>
                <span className="text-xs text-muted-foreground">{action.description}</span>
              </li>
            ))}
          </ul>
        )}
      </AsyncBoundary>
    </div>
  );
}

export interface ActionListProps {
  page: CodePage | null;
}

/** 当前页面可用的动作及其说明：本页登记的动作，加上与页面无关的通用只读动作。 */
export function ActionList({ page }: ActionListProps) {
  const own = useActionsQuery(page ?? '', true);
  const common = useActionsQuery('common', true);

  return (
    <section
      aria-label="动作清单"
      className="max-h-64 shrink-0 overflow-y-auto border-b border-border p-3"
    >
      <ActionGroup title="本页动作" query={own} />
      <ActionGroup title="通用只读动作" query={common} />
    </section>
  );
}
