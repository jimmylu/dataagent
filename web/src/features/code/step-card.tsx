import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import type { CodeStep, CodeStepStatus } from '@/lib/api';
import { ObjectLink } from './object-link';
import { useResolveStep } from './queries';

const STATUS: Record<
  CodeStepStatus,
  { label: string; variant: 'info' | 'success' | 'warning' | 'destructive' | 'outline' }
> = {
  running: { label: '进行中', variant: 'info' },
  done: { label: '已完成', variant: 'success' },
  failed: { label: '失败', variant: 'destructive' },
  pending_confirmation: { label: '待确认', variant: 'warning' },
  cancelled: { label: '已取消', variant: 'outline' },
  undone: { label: '已撤销', variant: 'outline' },
};

export interface StepCardProps {
  turnId: string;
  step: CodeStep;
  /** 本轮还在生成：步骤的操作等这一轮结束后再做。 */
  locked: boolean;
  onResolved: (step: CodeStep) => void;
}

/**
 * 一个动作步骤：动作名称、入参摘要、结果摘要与它指向的对象；
 * 删除类动作先待确认，用户确认后才执行；写动作完成后可以撤销。
 */
export function StepCard({ turnId, step, locked, onResolved }: StepCardProps) {
  const resolve = useResolveStep(onResolved);
  const status = STATUS[step.status] ?? { label: step.status, variant: 'outline' as const };
  const pending = step.status === 'pending_confirmation';
  const busy = locked || resolve.isPending;

  const decide = (decision: 'confirm' | 'cancel' | 'undo'): void => {
    resolve.mutate({ turnId, stepId: step.id, decision });
  };

  return (
    <div
      data-slot="code-step"
      className="flex min-w-0 flex-col gap-1.5 rounded-md border border-border bg-background p-2"
    >
      <div className="flex flex-wrap items-center gap-1.5">
        <span className="font-mono text-xs text-foreground">{step.action}</span>
        <Badge variant={status.variant}>{status.label}</Badge>
        {step.destructive && <Badge variant="warning">删除类</Badge>}
      </div>

      <span className="text-xs text-muted-foreground">入参</span>
      <pre
        data-slot="step-params"
        className="overflow-x-auto rounded-sm bg-muted/40 px-2 py-1 font-mono text-xs leading-relaxed"
      >
        {JSON.stringify(step.params)}
      </pre>

      {step.summary && <p className="text-xs text-foreground">结果：{step.summary}</p>}
      {step.error && <p className="text-xs text-destructive">{step.error}</p>}

      {step.affected.length > 0 && (
        <ul aria-label="步骤影响的对象" className="flex flex-wrap gap-x-3 gap-y-1">
          {step.affected.map((reference) => (
            <li key={`${reference.type}:${reference.id ?? ''}`}>
              <ObjectLink reference={reference} params={step.params} />
            </li>
          ))}
        </ul>
      )}

      {(pending || step.undoable) && (
        <div className="flex flex-wrap items-center gap-2">
          {pending && (
            <>
              <Button size="sm" disabled={busy} onClick={() => decide('confirm')}>
                确认
              </Button>
              <Button size="sm" variant="ghost" disabled={busy} onClick={() => decide('cancel')}>
                取消
              </Button>
            </>
          )}
          {step.undoable && (
            <Button size="sm" variant="outline" disabled={busy} onClick={() => decide('undo')}>
              撤销
            </Button>
          )}
          {locked && <span className="text-xs text-muted-foreground">本轮生成结束后可操作。</span>}
        </div>
      )}

      {resolve.isError && (
        <p className="text-xs text-destructive">{(resolve.error as Error).message}</p>
      )}
    </div>
  );
}
