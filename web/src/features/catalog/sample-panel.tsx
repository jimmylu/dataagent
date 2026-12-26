import { AsyncBoundary } from '@/app/async-boundary';
import { EmptyState, LoadingState } from '@/components/feedback';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { ResultTable } from '@/features/chat/result-table';
import type { TableSample } from '@/lib/api';
import { formatNumber } from '@/lib/format';
import { useTableSampleQuery } from './queries';

/** 样例上限说明：显示的是样例而不是全量；表里还有没显示出来的行时给出上限、返回的行数与表的行数。 */
export function describeSample(sample: TableSample): string {
  const rows = formatNumber(sample.row_count);
  const limit = formatNumber(sample.limit);
  return sample.total_rows > sample.limit
    ? `样例上限 ${limit} 行：已显示 ${rows} 行，表中共有 ${formatNumber(sample.total_rows)} 行；这里显示的是样例，不是全量。`
    : `样例 ${rows} 行（上限 ${limit} 行）；这里显示的是样例，不是全量。`;
}

export interface SamplePanelProps {
  table: string;
}

/** 样例行：加载与失败只影响这一块，列信息始终可见。 */
export function SamplePanel({ table }: SamplePanelProps) {
  const sample = useTableSampleQuery(table);
  return (
    <section aria-label="样例行" className="flex min-w-0 flex-col">
      <Card>
        <CardHeader>
          <CardTitle>样例行</CardTitle>
          <CardDescription>样例按当前身份的数据策略读取，行过滤与列掩码同样生效。</CardDescription>
        </CardHeader>
        <CardContent>
          <AsyncBoundary
            query={sample}
            isEmpty={(data) => data.rows.length === 0}
            loading={<LoadingState variant="table" rows={3} columns={3} />}
            empty={<EmptyState title="没有样例行" description="当前身份在这张表里看不到任何行。" />}
          >
            {(data) => (
              <div className="flex min-w-0 flex-col gap-2">
                <p className="text-xs text-muted-foreground">{describeSample(data)}</p>
                <ResultTable columns={data.columns} rows={data.rows} />
              </div>
            )}
          </AsyncBoundary>
        </CardContent>
      </Card>
    </section>
  );
}
