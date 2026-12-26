import { useSearch } from '@tanstack/react-router';
import { Play } from 'lucide-react';
import { useCallback, useState } from 'react';
import { getSurface } from '@/app/routes';
import { useIdentityStore } from '@/app/state/identity';
import { LoadingState } from '@/components/feedback';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { usePageContext } from '@/features/code/page-context';
import { useCodeSteps } from '@/features/code/step-results';
import { truncateSql } from '@/features/sql/context';
import { SqlEditor } from '@/features/sql/editor';
import { GenerateBar } from '@/features/sql/generate-bar';
import { HistoryPanel } from '@/features/sql/history-panel';
import { useHistoryQuery, useUpdateQuery } from '@/features/sql/queries';
import { ResultPanel } from '@/features/sql/result-panel';
import { SaveDialog } from '@/features/sql/save-dialog';
import { SavedQueriesPanel } from '@/features/sql/saved-queries';
import { useSqlCompletion } from '@/features/sql/use-completion';
import { useRunQuery } from '@/features/sql/use-run-query';
import { useRunShortcut } from '@/features/sql/use-run-shortcut';
import { type DraftStatus, useSqlWorkspace } from '@/features/sql/use-workspace';
import { isApiError } from '@/lib/api';
import { cn } from '@/lib/utils';

function errorMessage(error: unknown): string {
  return isApiError(error) ? error.message : '保存失败，请稍后重试';
}

const DRAFT_LABELS: Record<DraftStatus, string> = {
  idle: '',
  saving: '正在保存草稿…',
  saved: '草稿已保存',
  error: '草稿保存失败',
};

export function SqlPage() {
  const surface = getSurface('sql');
  const { query: selectedId, history: locatedHistory } = useSearch({ from: '/sql' });
  const userId = useIdentityStore((state) => state.userId);
  const workspace = useSqlWorkspace(selectedId);
  const completion = useSqlCompletion();
  const run = useRunQuery();
  const history = useHistoryQuery();
  const overwrite = useUpdateQuery();
  const [saveOpen, setSaveOpen] = useState(false);
  const selected = workspace.selected;
  // 已保存的查询人人可打开，但只有创建者能覆盖。
  const foreign = selected !== null && selected.owner !== userId;

  const runCurrent = useCallback(() => {
    run.run(workspace.sql);
  }, [run.run, workspace.sql]);
  useRunShortcut(runCurrent);

  // Genie Code 在本页生成查询后，编辑器换成生成的 SQL。
  useCodeSteps((step) => {
    if (step.page !== 'sql' || step.action !== 'sql.generate' || step.status !== 'done') {
      return;
    }
    const generated = step.result?.sql;
    if (typeof generated === 'string' && generated.length > 0) {
      workspace.setSql(generated);
    }
  });

  usePageContext({
    page: 'sql',
    title: workspace.selected?.name,
    selection: workspace.selected ? { type: 'query', id: workspace.selected.id } : undefined,
    summary: {
      sql: truncateSql(workspace.sql),
      ...(workspace.saved.data
        ? { queries: workspace.saved.data.map((item) => ({ id: item.id, name: item.name })) }
        : {}),
    },
  });

  const draftLabel = DRAFT_LABELS[workspace.draftStatus];

  return (
    <div className="flex h-full min-w-0 flex-col">
      <header className="flex shrink-0 items-center gap-3 border-b border-border px-6 py-3">
        <h1 className="text-base font-semibold tracking-tight">{surface.label}</h1>
        <p className="max-w-2xl truncate text-xs text-muted-foreground">{surface.description}</p>
        <div aria-live="polite" className="ml-auto shrink-0 text-xs text-muted-foreground">
          {draftLabel && (
            <span className={cn(workspace.draftStatus === 'error' && 'text-destructive')}>
              {draftLabel}
            </span>
          )}
        </div>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside className="flex w-72 shrink-0 flex-col border-r border-border bg-card">
          <SavedQueriesPanel
            query={workspace.saved}
            selectedId={selectedId}
            missing={workspace.missing}
            userId={userId}
            onOpen={workspace.open}
            onDeleted={(id) => {
              if (id === selectedId) {
                workspace.clearSelection();
              }
            }}
          />
          <HistoryPanel query={history} onPick={workspace.setSql} locatedId={locatedHistory} />
        </aside>

        <div className="flex min-w-0 flex-1 flex-col">
          <GenerateBar
            sql={workspace.sql}
            onGenerated={(generated) => workspace.setSql(generated.sql)}
          />

          <section
            aria-label="SQL 编辑区"
            className="flex h-64 shrink-0 flex-col border-b border-border"
          >
            <div className="flex h-10 shrink-0 items-center gap-2 border-b border-border px-3">
              <Button size="sm" onClick={runCurrent} disabled={run.isRunning}>
                <Play aria-hidden="true" />
                {run.isRunning ? '运行中…' : '运行'}
              </Button>
              <Button size="sm" variant="outline" onClick={() => setSaveOpen(true)}>
                保存为新查询
              </Button>
              {selected !== null && foreign ? (
                <span className="text-xs text-muted-foreground">
                  只读 · 由 {selected.owner} 保存
                </span>
              ) : (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={!workspace.dirty || overwrite.isPending}
                  onClick={() => {
                    if (selected) {
                      overwrite.mutate({
                        id: selected.id,
                        name: selected.name,
                        sql: workspace.sql,
                      });
                    }
                  }}
                >
                  覆盖保存
                </Button>
              )}
              {overwrite.error && (
                <p role="alert" className="min-w-0 truncate text-xs text-destructive">
                  {errorMessage(overwrite.error)}
                </p>
              )}
              <span className="ml-auto flex min-w-0 items-center gap-2">
                {workspace.selected && (
                  <Badge variant="outline" className="max-w-48 truncate">
                    {workspace.selected.name}
                  </Badge>
                )}
                <kbd className="shrink-0 font-mono text-xs text-muted-foreground">
                  ⌘/Ctrl + Enter
                </kbd>
              </span>
            </div>
            <div className="min-h-0 flex-1">
              {workspace.ready ? (
                <SqlEditor
                  value={workspace.sql}
                  onChange={workspace.setSql}
                  completion={completion}
                />
              ) : (
                <LoadingState variant="text" rows={4} label="正在载入编辑器" className="p-3" />
              )}
            </div>
          </section>

          <ResultPanel
            result={run.result}
            error={run.error}
            isRunning={run.isRunning}
            userId={userId}
            onRun={runCurrent}
            sql={run.sql}
            title={workspace.selected?.name ?? '查询结果'}
          />
        </div>
      </div>

      <SaveDialog
        open={saveOpen}
        onOpenChange={setSaveOpen}
        sql={workspace.sql}
        foreignSource={foreign ? selected : null}
        onSaved={(saved) => {
          setSaveOpen(false);
          workspace.open(saved.id);
        }}
      />
    </div>
  );
}
