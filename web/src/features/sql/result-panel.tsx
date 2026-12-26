import { useState } from 'react';
import { EmptyState, ErrorState, LoadingState } from '@/components/feedback';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { planChart } from '@/features/chat/chart-plan';
import { KeepResultDialog } from '@/features/chat/keep-result';
import { ResultTable } from '@/features/chat/result-table';
import { isApiError, type QueryResult } from '@/lib/api';
import { formatNumber } from '@/lib/format';
import { fieldErrorText } from './field-errors';

const RUN_ERROR_TITLES: Record<string, string> = {
  QUERY_REJECTED: '查询被拒绝',
  UNKNOWN_TABLE: '表不存在',
  QUERY_FAILED: '数据库报错',
  QUERY_TIMEOUT: '查询超时',
  VALIDATION_ERROR: '参数校验失败',
  FORBIDDEN: '无权访问',
};

/** 执行失败时的标题；没有对应错误码时交给 ErrorState 自己判断。 */
export function describeRunError(error: unknown): string | undefined {
  return isApiError(error) ? RUN_ERROR_TITLES[error.code] : undefined;
}

export interface ResultPanelProps {
  result: QueryResult | null;
  error: unknown;
  isRunning: boolean;
  /** 当前身份，用来提示结果是不是上一位身份跑出来的。 */
  userId: string;
  onRun: () => void;
  /** 产生这份结果的查询原文（用户提交的那条），留在仪表盘上时组件存的就是它。 */
  sql: string;
  /** 组件标题的默认值：已保存查询的名称；临时查询为「查询结果」。 */
  title: string;
}

/** 查询结果：引导、运行中、失败原因、结果表，以及结果的身份标注与截断提示。 */
export function ResultPanel({
  result,
  error,
  isRunning,
  userId,
  onRun,
  sql,
  title,
}: ResultPanelProps) {
  const [keepOpen, setKeepOpen] = useState(false);
  const sqlFieldError = fieldErrorText(error, 'sql');
  const stale = result !== null && result.user_id !== userId;
  const canKeep = result !== null && !error && !isRunning;
  const plan = result ? planChart(result.columns, result.rows) : null;

  return (
    <section aria-label="查询结果" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex h-9 shrink-0 items-center gap-3 border-b border-border px-3">
        <h2 className="text-sm font-medium">查询结果</h2>
        {result && (
          <>
            <span className="font-mono text-xs tabular-nums text-muted-foreground">
              共 {formatNumber(result.row_count)} 行
            </span>
            <span className="font-mono text-xs tabular-nums text-muted-foreground">
              耗时 {formatNumber(result.elapsed_ms)} ms
            </span>
            <Badge variant="outline">
              执行身份 <span className="font-mono">{result.user_id}</span>
            </Badge>
          </>
        )}
        {canKeep && (
          <Button size="sm" variant="outline" className="ml-auto" onClick={() => setKeepOpen(true)}>
            加入仪表盘
          </Button>
        )}
      </div>

      {result && plan && (
        <KeepResultDialog
          open={keepOpen}
          onOpenChange={setKeepOpen}
          question={title}
          sql={sql}
          plan={plan}
          chartKind={plan.ok ? 'bar' : null}
          source="sql"
        />
      )}

      <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-3">
        {isRunning ? (
          <LoadingState variant="table" rows={4} columns={3} label="正在执行查询" />
        ) : error ? (
          <>
            <ErrorState error={error} title={describeRunError(error)} />
            {sqlFieldError && <p className="text-xs text-destructive">{sqlFieldError}</p>}
          </>
        ) : result ? (
          <>
            {stale && (
              <p role="status" className="text-xs text-warning">
                该结果来自之前的身份 {result.user_id}；当前身份是 {userId}，重新运行后才会更新。
              </p>
            )}
            {result.truncated && (
              <p role="status" className="text-xs text-muted-foreground">
                已截断：结果达到行数上限，只返回了前 {formatNumber(result.row_count)} 行。
              </p>
            )}
            <ResultTable columns={result.columns} rows={result.rows} />
          </>
        ) : (
          <EmptyState
            title="尚未运行查询"
            description="写好 SQL 后点「运行查询」，或按 ⌘/Ctrl + Enter 运行。"
            action={
              <Button size="sm" onClick={onRun} disabled={isRunning}>
                运行查询
              </Button>
            }
          />
        )}
      </div>
    </section>
  );
}
