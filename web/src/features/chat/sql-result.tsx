import { useState } from 'react';
import { Button } from '@/components/ui/button';
import type { ChatSqlResultEvent } from '@/lib/api';
import { planChart } from './chart-plan';
import { KeepResultDialog } from './keep-result';
import { CHART_KINDS, type ChartKind, ResultChart } from './result-chart';
import { ResultTable } from './result-table';

export interface SqlResultViewProps {
  result: ChatSqlResultEvent;
  /** 这一轮的问题：加入仪表盘时作为组件标题的默认值。 */
  question?: string;
}

type View = 'table' | 'chart';

/**
 * 一次查询的结果：成功时是结果表格，可切换为图表；被拒绝或失败时是错误信息，不显示结果表。
 * 表格始终是可达的读法，图表只是同一份数据的另一种呈现。
 */
export function SqlResultView({ result, question }: SqlResultViewProps) {
  const [view, setView] = useState<View>('table');
  const [kind, setKind] = useState<ChartKind>('bar');
  const [keepOpen, setKeepOpen] = useState(false);

  if (result.error) {
    return (
      <p data-slot="sql-error" className="text-xs text-destructive">
        查询失败：{result.error}
      </p>
    );
  }

  if (result.columns.length === 0) {
    return <p className="text-xs text-muted-foreground">查询没有返回列。</p>;
  }

  const plan = planChart(result.columns, result.rows);

  return (
    <div className="flex min-w-0 flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2">
        <fieldset
          aria-label="结果视图"
          className="m-0 flex min-w-0 items-center gap-1 border-0 p-0"
        >
          <Button
            size="sm"
            variant={view === 'table' ? 'secondary' : 'ghost'}
            aria-pressed={view === 'table'}
            onClick={() => setView('table')}
          >
            表格
          </Button>
          <Button
            size="sm"
            variant={view === 'chart' ? 'secondary' : 'ghost'}
            aria-pressed={view === 'chart'}
            disabled={!plan.ok}
            onClick={() => setView('chart')}
          >
            图表
          </Button>
        </fieldset>
        {plan.ok && view === 'chart' && (
          <fieldset
            aria-label="图表类型"
            className="m-0 flex min-w-0 items-center gap-1 border-0 p-0"
          >
            {CHART_KINDS.map((item) => (
              <Button
                key={item.kind}
                size="sm"
                variant={kind === item.kind ? 'secondary' : 'ghost'}
                aria-pressed={kind === item.kind}
                onClick={() => setKind(item.kind)}
              >
                {item.label}
              </Button>
            ))}
          </fieldset>
        )}
        <span className="ml-auto text-xs text-muted-foreground">共 {result.row_count} 行</span>
        <Button size="sm" variant="outline" onClick={() => setKeepOpen(true)}>
          加入仪表盘
        </Button>
      </div>

      {!plan.ok && <p className="text-xs text-muted-foreground">{plan.reason}</p>}
      {result.truncated && (
        <p className="text-xs text-warning">
          已截断：结果达到行数上限，仅返回前 {result.row_count} 行。
        </p>
      )}

      {view === 'chart' && plan.ok ? (
        <ResultChart kind={kind} plan={plan} rows={result.rows} />
      ) : (
        <ResultTable columns={result.columns} rows={result.rows} />
      )}

      {keepOpen && (
        <KeepResultDialog
          open={keepOpen}
          onOpenChange={setKeepOpen}
          question={question ?? '问数结果'}
          sql={result.sql}
          plan={plan}
          chartKind={view === 'chart' && plan.ok ? kind : null}
        />
      )}
    </div>
  );
}
