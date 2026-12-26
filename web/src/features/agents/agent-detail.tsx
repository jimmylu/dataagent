import { useMutation } from '@tanstack/react-query';
import { useRouter } from '@tanstack/react-router';
import { useState } from 'react';
import { api } from '@/app/api';
import { ErrorState, LoadingState } from '@/components/feedback';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import type { Benchmark } from '@/lib/api';
import { formatDateTime } from '@/lib/format';
import { describeError } from './definition';
import { DefinitionForm } from './definition-form';
import { EvaluationsPanel } from './evaluations';
import { ErrorBanner } from './fields';
import type { AgentEditor, DefinitionSource } from './use-agent-editor';

const SOURCE_BADGE: Record<
  DefinitionSource,
  { label: string; variant: 'success' | 'warning' | 'outline' }
> = {
  saved: { label: '已保存', variant: 'success' },
  draft: { label: '草稿', variant: 'warning' },
  new: { label: '未保存', variant: 'outline' },
};

type Tab = 'config' | 'evaluations';

const TABS: { id: Tab; label: string }[] = [
  { id: 'config', label: '配置' },
  { id: 'evaluations', label: '评测' },
];

/** 草稿自动保存的状态说明。 */
function draftLine(editor: AgentEditor): string {
  if (editor.draftStatus === 'saving' || editor.draftStatus === 'pending') {
    return '正在保存草稿…';
  }
  if (editor.draftStatus === 'error') {
    const reason = editor.draftError instanceof Error ? editor.draftError.message : '未知错误';
    return `草稿保存失败：${reason}`;
  }
  if (editor.source === 'draft') {
    return editor.draftUpdatedAt
      ? `草稿已自动保存（${formatDateTime(editor.draftUpdatedAt)}）。`
      : '草稿已自动保存。';
  }
  if (editor.source === 'new') {
    return '尚未保存为正式定义。';
  }
  return '定义已保存，没有草稿。';
}

export interface AgentDetailProps {
  editor: AgentEditor;
  /** 地址里的页签：只有 `evaluations` 打开评测，其余为配置。 */
  tab?: string;
  /** 地址里要定位的评测。 */
  evaluation?: string;
}

/** 一个 agent 的详情：状态、保存与放弃草稿、试用入口，以及「配置」「评测」两个页签。 */
export function AgentDetail({ editor, tab, evaluation }: AgentDetailProps) {
  const router = useRouter();
  const [discardOpen, setDiscardOpen] = useState(false);
  // 页签与查看的评测都跟着地址走：步骤里的引用跳过来时据此定位，手动切换也写回地址。
  const activeTab: Tab = tab === 'evaluations' ? 'evaluations' : 'config';
  const locate = (next: Partial<Record<'tab' | 'evaluation', string>>): void => {
    void router.navigate({
      to: '/agents',
      search: (previous) => ({ ...previous, ...next }),
      replace: true,
    });
  };
  const tryAgent = useMutation({
    mutationFn: () => api.chat.createSession({ entry: 'agent', agent_id: editor.agentId }),
    onSuccess: (session) => {
      void router.navigate({ to: '/chat', search: { session: session.id } });
    },
  });

  if (editor.isLoading) {
    return <LoadingState variant="text" rows={6} />;
  }
  if (editor.loadError) {
    return <ErrorState error={editor.loadError} onRetry={editor.reload} />;
  }
  const values = editor.values;
  if (!values) {
    return null;
  }

  const canTry = editor.exists && editor.accessible;
  const tryHint = !editor.exists
    ? '保存后即可试用'
    : !editor.accessible
      ? '当前身份无权访问该 agent，无法试用'
      : null;
  const saveError = editor.saveError
    ? describeError(editor.saveError, editor.saveFieldErrorCount)
    : null;
  const discardError = editor.discardError ? describeError(editor.discardError) : null;
  const savedBenchmarks: readonly Benchmark[] | null = editor.saved?.benchmarks ?? null;

  return (
    <div className="flex min-w-0 flex-col gap-4">
      <Card>
        <CardHeader className="flex-row items-start gap-3">
          <div className="flex min-w-0 flex-col gap-1">
            <div className="flex flex-wrap items-center gap-2">
              <CardTitle className="text-base">{values.name || '未命名 Agent'}</CardTitle>
              <span className="font-mono text-xs text-muted-foreground">{editor.agentId}</span>
              {editor.source && (
                <Badge variant={SOURCE_BADGE[editor.source].variant}>
                  {SOURCE_BADGE[editor.source].label}
                </Badge>
              )}
              <Badge variant={editor.accessible ? 'success' : 'outline'}>
                {editor.accessible ? '可访问' : '不可访问'}
              </Badge>
            </div>
            <CardDescription>{draftLine(editor)}</CardDescription>
          </div>
          <div className="ml-auto flex shrink-0 items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              disabled={!canTry || tryAgent.isPending}
              onClick={() => tryAgent.mutate()}
            >
              试用
            </Button>
            {editor.source === 'draft' && (
              <Button
                variant="ghost"
                size="sm"
                disabled={editor.isDiscarding}
                onClick={() => setDiscardOpen(true)}
              >
                放弃草稿
              </Button>
            )}
            <Button size="sm" disabled={editor.isSaving} onClick={editor.save}>
              保存
            </Button>
          </div>
        </CardHeader>
        <CardContent className="flex flex-col gap-2">
          {editor.hasUnsaved && <p className="text-xs text-warning">有未保存的修改</p>}
          {tryHint && <p className="text-xs text-muted-foreground">{tryHint}</p>}
          {tryAgent.isError && (
            <p role="alert" className="text-xs text-destructive">
              {describeError(tryAgent.error).message}
            </p>
          )}
        </CardContent>
      </Card>

      {saveError && <ErrorBanner title={saveError.title} message={saveError.message} />}
      {discardError && <ErrorBanner title={discardError.title} message={discardError.message} />}

      <div
        role="tablist"
        aria-label="Agent 详情"
        className="flex items-center gap-1 border-b border-border"
      >
        {TABS.map((item) => (
          <button
            key={item.id}
            type="button"
            role="tab"
            id={`agent-tab-${item.id}`}
            aria-selected={activeTab === item.id}
            aria-controls={`agent-panel-${item.id}`}
            onClick={() => locate({ tab: item.id })}
            className={
              activeTab === item.id
                ? '-mb-px border-b border-foreground px-3 py-1.5 text-sm text-foreground outline-none focus-visible:ring-1 focus-visible:ring-ring'
                : '-mb-px border-b border-transparent px-3 py-1.5 text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring'
            }
          >
            {item.label}
          </button>
        ))}
      </div>

      <div
        role="tabpanel"
        id={`agent-panel-${activeTab}`}
        aria-labelledby={`agent-tab-${activeTab}`}
        className="flex min-w-0 flex-col"
      >
        {activeTab === 'config' ? (
          <DefinitionForm form={editor.form} />
        ) : editor.exists && savedBenchmarks === null ? (
          <LoadingState variant="text" rows={3} />
        ) : (
          <EvaluationsPanel
            agentId={editor.agentId}
            benchmarks={savedBenchmarks ?? []}
            exists={editor.exists}
            accessible={editor.accessible}
            evaluationId={evaluation}
            onSelect={(evaluationId) => locate({ evaluation: evaluationId })}
          />
        )}
      </div>

      <Dialog open={discardOpen} onOpenChange={setDiscardOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>放弃草稿</DialogTitle>
            <DialogDescription>
              草稿里的修改将被丢弃，表单恢复为已保存的定义；新建的 agent 回到空白表单。
            </DialogDescription>
          </DialogHeader>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setDiscardOpen(false)}>
              取消
            </Button>
            <Button
              variant="destructive"
              disabled={editor.isDiscarding}
              onClick={() => {
                setDiscardOpen(false);
                editor.discard();
              }}
            >
              确认放弃
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  );
}
