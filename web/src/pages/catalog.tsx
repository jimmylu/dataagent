import { useNavigate, useSearch } from '@tanstack/react-router';
import { Search } from 'lucide-react';
import { useState } from 'react';
import { getSurface } from '@/app/routes';
import { EmptyState } from '@/components/feedback';
import { Input } from '@/components/ui/input';
import { useTableSearchQuery } from '@/features/catalog/queries';
import { TableDetail } from '@/features/catalog/table-detail';
import { TableList } from '@/features/catalog/table-list';
import { usePageContext } from '@/features/code/page-context';

export function CatalogPage() {
  const surface = getSurface('catalog');
  const { table } = useSearch({ from: '/catalog' });
  const navigate = useNavigate();
  const [term, setTerm] = useState('');
  const tables = useTableSearchQuery(term);
  const needle = term.trim();

  usePageContext({
    page: 'catalog',
    title: table,
    selection: table ? { type: 'table', id: table } : undefined,
    summary: tables.data
      ? { tables: tables.data.map((item) => item.name), ...(needle ? { search: needle } : {}) }
      : undefined,
  });

  return (
    <div className="flex h-full min-w-0 flex-col">
      <header className="flex shrink-0 items-center gap-3 border-b border-border px-6 py-3">
        <h1 className="text-base font-semibold tracking-tight">{surface.label}</h1>
        <p className="max-w-2xl truncate text-xs text-muted-foreground">{surface.description}</p>
        <div className="relative ml-auto w-72 shrink-0">
          <Search
            aria-hidden="true"
            className="pointer-events-none absolute left-2.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground"
          />
          <Input
            type="search"
            aria-label="检索表"
            placeholder="按表名、列名或注释检索"
            className="pl-8"
            value={term}
            onChange={(event) => setTerm(event.target.value)}
          />
        </div>
      </header>

      <div className="flex min-h-0 flex-1">
        <TableList
          query={tables}
          selected={table ?? null}
          onSelect={(name) => void navigate({ to: '/catalog', search: { table: name } })}
          term={term}
        />
        <div className="min-w-0 flex-1 overflow-y-auto p-4">
          {table ? (
            <TableDetail key={table} name={table} />
          ) : (
            <EmptyState
              title="选择一张表"
              description="从左侧选择一张表，查看它的列、样例行与推荐问题。"
            />
          )}
        </div>
      </div>
    </div>
  );
}
