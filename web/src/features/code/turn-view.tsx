import type { ReactNode } from 'react';
import { productSurfaces } from '@/app/routes';
import { Badge } from '@/components/ui/badge';
import { MarkdownView } from '@/features/chat/markdown';
import type { CodeStep, CodeTurn } from '@/lib/api';
import { type CodeBlock, toCodeBlocks } from './blocks';
import { StepCard } from './step-card';

export interface CodeTurnViewProps {
  turn: CodeTurn;
  /** 本轮还在生成：步骤的操作等这一轮结束后再做。 */
  locked: boolean;
  onResolved: (step: CodeStep) => void;
}

function pageLabel(page: string): string {
  return productSurfaces.find((surface) => surface.id === page)?.label ?? page;
}

function BlockView({
  block,
  turnId,
  locked,
  onResolved,
}: {
  block: CodeBlock;
  turnId: string;
  locked: boolean;
  onResolved: (step: CodeStep) => void;
}): ReactNode {
  switch (block.kind) {
    case 'text':
      return <MarkdownView text={block.text} />;
    case 'step':
      return <StepCard turnId={turnId} step={block.step} locked={locked} onResolved={onResolved} />;
    case 'error':
      return (
        <p data-slot="turn-error" className="text-xs text-destructive">
          {block.message}
        </p>
      );
  }
}

/** 一轮 Genie Code 对话：消息、它来自哪个页面、回答文本与动作步骤。 */
export function CodeTurnView({ turn, locked, onResolved }: CodeTurnViewProps) {
  const blocks = toCodeBlocks(turn.events, turn.steps);
  const hasErrorEvent = blocks.some((block) => block.kind === 'error');

  return (
    <article data-slot="code-turn" className="flex flex-col gap-2">
      <div className="flex flex-col items-end gap-1">
        <p className="max-w-[85%] rounded-lg border border-border bg-secondary px-3 py-2 text-sm text-secondary-foreground">
          {turn.text}
        </p>
        <Badge variant="outline">{pageLabel(turn.page)}</Badge>
      </div>
      <div className="flex min-w-0 flex-col gap-2">
        {blocks.map((block) => (
          <BlockView
            key={block.key}
            block={block}
            turnId={turn.id}
            locked={locked}
            onResolved={onResolved}
          />
        ))}
        {turn.error && !hasErrorEvent && <p className="text-xs text-destructive">{turn.error}</p>}
        {turn.status === 'stopped' && (
          <p className="text-xs text-muted-foreground">已停止：已完成的步骤保留。</p>
        )}
      </div>
    </article>
  );
}
