import { useNavigate } from '@tanstack/react-router';
import { AsyncBoundary } from '@/app/async-boundary';
import { type DataColumn, DataTable } from '@/components/data/data-table';
import { ErrorState, LoadingState } from '@/components/feedback';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { tableQuery, writeSqlHandoff } from '@/features/sql/handoff';
import { type ColumnMeta, isApiError } from '@/lib/api';
import { formatNumber } from '@/lib/format';
import { useTableDetailQuery } from './queries';
import { QuestionsPanel } from './questions-panel';
import { SamplePanel } from './sample-panel';

const COLUMN_COLUMNS: DataColumn<ColumnMeta>[] = [
  {
    key: 'name',
    header: '列名',
    cell: (column) => <span className="font-mono">{column.name}</span>,
  },
  {
    key: 'type',
    header: '类型',
    cell: (column) => <span className="font-mono text-muted-foreground">{column.type}</span>,
  },
  {
    key: 'comment',
    header: '注释',
    cell: (column) => <span className="text-muted-foreground">{column.comment ?? '—'}</span>,
  },
];

export interface TableDetailProps {
  name: string;
}

/** 一张表的详情：列、样例行、推荐问题，以及跳到 SQL 与问数的入口。 */
export function TableDetail({ name }: TableDetailProps) {
  const navigate = useNavigate();
  const detail = useTableDetailQuery(name);

  const openInSql = (): void => {
    writeSqlHandoff({ sql: tableQuery(name), table: name });
    void navigate({ to: '/sql' });
  };

  return (
    <section aria-label="表详情" className="flex min-w-0 flex-col gap-4">
      {detail.isError && isApiError(detail.error) && detail.error.status === 404 ? (
        <ErrorState error={detail.error} title="未找到" />
      ) : (
        <AsyncBoundary query={detail} loading={<LoadingState variant="text" rows={3} />}>
          {(table) => (
            <>
              <header className="flex flex-wrap items-start gap-3">
                <div className="flex min-w-0 flex-col gap-1">
                  <h2 className="font-mono text-sm font-medium">{table.name}</h2>
                  <p className="text-xs text-muted-foreground">
                    {table.comment ?? '没有注释'} · {formatNumber(table.column_count)} 列
                  </p>
                </div>
                <Button size="sm" variant="outline" className="ml-auto" onClick={openInSql}>
                  用 SQL 打开
                </Button>
              </header>
              <Card>
                <CardHeader>
                  <CardTitle>列</CardTitle>
                  <CardDescription>列名、数据类型与注释。</CardDescription>
                </CardHeader>
                <CardContent>
                  <DataTable
                    columns={COLUMN_COLUMNS}
                    rows={table.columns}
                    getRowKey={(column) => column.name}
                    caption="列"
                  />
                </CardContent>
              </Card>
              <SamplePanel table={table.name} />
              <QuestionsPanel key={table.name} table={table.name} />
            </>
          )}
        </AsyncBoundary>
      )}
    </section>
  );
}
