import { useMutation, useQueryClient } from '@tanstack/react-query';
import { api } from '@/app/api';
import { AsyncBoundary } from '@/app/async-boundary';
import { type DataColumn, DataTable } from '@/components/data/data-table';
import { EmptyState, LoadingState } from '@/components/feedback';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { formatCell } from '@/features/chat/result-table';
import type { Benchmark, BenchmarkResult, EvaluationStatus, EvaluationSummary } from '@/lib/api';
import { isApiError } from '@/lib/api';
import { formatDateTime } from '@/lib/format';
import { formatAccuracy } from './definition';
import { agentKeys, useEvaluationQuery, useEvaluationsQuery } from './queries';

const STATUS: Record<
  EvaluationStatus,
  { label: string; variant: 'info' | 'success' | 'destructive' }
> = {
  running: { label: '进行中', variant: 'info' },
  completed: { label: '已完成', variant: 'success' },
  failed: { label: '失败', variant: 'destructive' },
};

function StatusBadge({ status }: { status: EvaluationStatus }) {
  return <Badge variant={STATUS[status].variant}>{STATUS[status].label}</Badge>;
}

export interface EvaluationsPanelProps {
  agentId: string;
  /** 已保存定义里的基准题；评测按已保存的定义运行。 */
  benchmarks: readonly Benchmark[];
  /** 定义是否已保存。 */
  exists: boolean;
  accessible: boolean;
  /** 地址里要定位的评测；不在历史里时忽略。 */
  evaluationId?: string;
  /** 用户改为查看另一次评测：写回地址。 */
  onSelect: (evaluationId: string) => void;
}

function startProblem(error: unknown): string {
  if (isApiError(error) && error.status === 403) {
    return `无权访问：${error.message}`;
  }
  return error instanceof Error ? error.message : String(error);
}

/** 评测页签：开始评测、历史记录与逐题结果。 */
export function EvaluationsPanel({
  agentId,
  benchmarks,
  exists,
  accessible,
  evaluationId,
  onSelect,
}: EvaluationsPanelProps) {
  const queryClient = useQueryClient();
  const history = useEvaluationsQuery(agentId, exists);
  const evaluations = history.data ?? [];
  const running = evaluations.some((evaluation) => evaluation.status === 'running');
  const activeId =
    evaluations.find((evaluation) => evaluation.id === evaluationId)?.id ??
    evaluations[0]?.id ??
    null;
  const detail = useEvaluationQuery(agentId, activeId);
  const start = useMutation({
    mutationFn: () => api.agentDefinitions.startEvaluation(agentId),
    onSuccess: (evaluation) => {
      onSelect(evaluation.id);
      void queryClient.invalidateQueries({ queryKey: agentKeys.evaluations(agentId) });
    },
  });

  const hint = !exists
    ? '保存定义后才能运行评测'
    : !accessible
      ? '当前身份无权访问该 agent，无法运行评测'
      : benchmarks.length === 0
        ? '该 agent 没有基准题，无法评测；请先在「配置」中添加基准题并保存。'
        : '评测按已保存的定义运行；草稿需先保存。';
  const canStart = exists && accessible && benchmarks.length > 0 && !running;

  const columns: DataColumn<EvaluationSummary>[] = [
    {
      key: 'started_at',
      header: '开始时间',
      cell: (item) => <span className="font-mono text-xs">{formatDateTime(item.started_at)}</span>,
    },
    { key: 'status', header: '状态', cell: (item) => <StatusBadge status={item.status} /> },
    {
      key: 'accuracy',
      header: '准确率',
      numeric: true,
      cell: (item) => formatAccuracy(item.accuracy),
    },
    { key: 'passed', header: '通过', numeric: true, cell: (item) => item.passed },
    { key: 'total', header: '总题数', numeric: true, cell: (item) => item.total },
    {
      key: 'actions',
      header: '操作',
      cell: (item) => (
        <Button
          variant="ghost"
          size="sm"
          aria-pressed={item.id === activeId}
          aria-label={`查看评测 ${item.id}`}
          onClick={() => onSelect(item.id)}
        >
          查看
        </Button>
      ),
    },
  ];

  return (
    <div className="flex min-w-0 flex-col gap-4">
      <div className="flex flex-wrap items-center gap-3">
        <Button size="sm" disabled={!canStart || start.isPending} onClick={() => start.mutate()}>
          开始评测
        </Button>
        <p className="text-xs text-muted-foreground">{hint}</p>
      </div>
      {start.isError && (
        <p role="alert" className="text-xs text-destructive">
          {startProblem(start.error)}
        </p>
      )}

      {/* 定义还没保存时没有可评测的对象，历史与详情都无从谈起。 */}
      {exists && (
        <AsyncBoundary
          query={history}
          isEmpty={(items) => items.length === 0}
          loading={<LoadingState variant="table" rows={2} columns={5} />}
          empty={
            <EmptyState title="还没有评测记录" description="运行一次评测后，结果会保存在这里。" />
          }
        >
          {(items) => (
            <DataTable
              columns={columns}
              rows={items}
              getRowKey={(item) => item.id}
              selectedKey={activeId ?? undefined}
              caption="评测历史"
            />
          )}
        </AsyncBoundary>
      )}

      {activeId !== null && (
        <section aria-label="评测详情" className="flex min-w-0 flex-col gap-3">
          <AsyncBoundary query={detail} loading={<LoadingState variant="text" rows={4} />}>
            {(evaluation) => (
              <>
                <header className="flex flex-wrap items-center gap-2">
                  <h3 className="text-sm font-medium">评测详情</h3>
                  <StatusBadge status={evaluation.status} />
                  <span className="font-mono text-sm tabular-nums">
                    {formatAccuracy(evaluation.accuracy)}
                  </span>
                  <span className="text-xs text-muted-foreground">
                    通过 {evaluation.passed} / {evaluation.total}，已完成 {evaluation.completed}
                  </span>
                  <span className="text-xs text-muted-foreground">
                    开始于 {formatDateTime(evaluation.started_at)}
                  </span>
                </header>
                {evaluation.error && (
                  <p role="alert" className="text-xs text-destructive">
                    {evaluation.error}
                  </p>
                )}
                {evaluation.results.length === 0 ? (
                  <p className="text-xs text-muted-foreground">评测进行中，还没有结果。</p>
                ) : (
                  <ol aria-label="逐题结果" className="flex min-w-0 flex-col gap-2">
                    {evaluation.results.map((result, index) => (
                      <ResultItem
                        // biome-ignore lint/suspicious/noArrayIndexKey: 同一道题在一轮评测里只出现一次。
                        key={`${evaluation.id}-${index}`}
                        result={result}
                        expectedSql={
                          benchmarks.find((benchmark) => benchmark.question === result.question)
                            ?.expected_sql ?? null
                        }
                      />
                    ))}
                  </ol>
                )}
              </>
            )}
          </AsyncBoundary>
        </section>
      )}
    </div>
  );
}

function RowsTable({ columns, rows }: { columns: readonly string[]; rows: readonly unknown[][] }) {
  return (
    <Table>
      <TableHeader>
        <TableRow>
          {columns.map((column) => (
            <TableHead key={column}>{column}</TableHead>
          ))}
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row, index) => (
          // 结果行没有稳定的标识，按位置标识。
          // biome-ignore lint/suspicious/noArrayIndexKey: 行按位置标识
          <TableRow key={index}>
            {row.map((cell, position) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: 单元格按位置标识
              <TableCell key={position}>{formatCell(cell)}</TableCell>
            ))}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

function ResultItem({
  result,
  expectedSql,
}: {
  result: BenchmarkResult;
  expectedSql: string | null;
}) {
  const hasRows = result.columns.length > 0 || result.expected_columns.length > 0;
  return (
    <li className="flex min-w-0 flex-col gap-2 rounded-md border border-border p-3">
      <div className="flex flex-wrap items-center gap-2">
        <Badge variant={result.passed ? 'success' : 'destructive'}>
          {result.passed ? '通过' : '失败'}
        </Badge>
        <span className="text-sm text-foreground">{result.question}</span>
        <span className="ml-auto font-mono text-xs tabular-nums text-muted-foreground">
          返回 {result.row_count} 行，期望 {result.expected_row_count} 行
        </span>
      </div>
      {result.error && (
        <p role="alert" className="text-xs text-destructive">
          出错：{result.error}
        </p>
      )}
      <p className="text-xs text-muted-foreground">{result.detail}</p>
      <div className="grid min-w-0 gap-2 lg:grid-cols-2">
        <div className="flex min-w-0 flex-col gap-1">
          <span className="text-xs font-medium text-muted-foreground">生成的 SQL</span>
          <pre className="overflow-x-auto rounded-sm bg-muted px-2 py-1.5 font-mono text-xs text-foreground">
            {result.generated_sql ?? '（没有执行 SQL）'}
          </pre>
        </div>
        <div className="flex min-w-0 flex-col gap-1">
          <span className="text-xs font-medium text-muted-foreground">期望 SQL</span>
          <pre className="overflow-x-auto rounded-sm bg-muted px-2 py-1.5 font-mono text-xs text-foreground">
            {expectedSql ?? '（未提供）'}
          </pre>
        </div>
      </div>
      {hasRows && (
        <details className="flex min-w-0 flex-col gap-2">
          <summary className="cursor-pointer text-xs text-muted-foreground">结果对比</summary>
          {result.columns.length > 0 && (
            <div className="flex min-w-0 flex-col gap-1">
              <span className="text-xs text-muted-foreground">生成的结果</span>
              <RowsTable columns={result.columns} rows={result.rows} />
            </div>
          )}
          {result.expected_columns.length > 0 && (
            <div className="flex min-w-0 flex-col gap-1">
              <span className="text-xs text-muted-foreground">期望的结果</span>
              <RowsTable columns={result.expected_columns} rows={result.expected_rows} />
            </div>
          )}
        </details>
      )}
    </li>
  );
}
