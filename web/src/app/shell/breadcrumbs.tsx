import { Link, useRouterState } from '@tanstack/react-router';
import { ChevronRight } from 'lucide-react';
import { surfaceByPath } from '../routes';

export function Breadcrumbs() {
  const location = useRouterState({
    select: (state) => ({ pathname: state.location.pathname, search: state.location.search }),
  });
  const surface = surfaceByPath(location.pathname);
  const search = location.search as Record<string, string | undefined>;
  const selected = surface?.objectParam ? search[surface.objectParam] : undefined;

  return (
    <nav aria-label="面包屑" className="flex min-w-0 items-center gap-1.5 text-sm">
      <span className="shrink-0 text-muted-foreground">工作台</span>
      {surface && (
        <>
          <ChevronRight className="size-3.5 shrink-0 text-muted-foreground" />
          {selected ? (
            <Link
              to={surface.path}
              className="shrink-0 text-muted-foreground hover:text-foreground"
            >
              {surface.label}
            </Link>
          ) : (
            <span aria-current="page" className="shrink-0 text-foreground">
              {surface.label}
            </span>
          )}
        </>
      )}
      {surface && selected && (
        <>
          <ChevronRight className="size-3.5 shrink-0 text-muted-foreground" />
          <span aria-current="page" className="truncate font-mono text-foreground">
            {selected}
          </span>
        </>
      )}
    </nav>
  );
}
