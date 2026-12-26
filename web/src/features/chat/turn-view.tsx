import type { ReactNode } from 'react';
import { Badge } from '@/components/ui/badge';
import type { ChatTurn } from '@/lib/api';
import { type TurnBlock, toBlocks } from './blocks';
import { FollowUps } from './follow-ups';
import { CodeBlock, MarkdownView } from './markdown';
import { SqlResultView } from './sql-result';

export interface TurnViewProps {
  turn: ChatTurn;
  /** 把一个追问作为新的一轮发送；一轮进行中时不提供。 */
  onAsk?: (question: string) => void;
}

function formatParams(params: Record<string, unknown>): string {
  return Object.entries(params)
    .map(([name, value]) => `${name}=${String(value)}`)
    .join(', ');
}

function BlockView({ block, question }: { block: TurnBlock; question: string }): ReactNode {
  switch (block.kind) {
    case 'text':
      return <MarkdownView text={block.text} />;
    case 'agent':
      return (
        <p data-slot="agent-hit" className="text-xs text-muted-foreground">
          <Badge variant="info">已委派给 {block.name}</Badge>
          <span className="ml-1.5 font-mono">{block.agentId}</span>
        </p>
      );
    case 'delegation_failed':
      return (
        <p data-slot="delegation-failed" className="text-xs text-warning">
          无法委派给 agent <span className="font-mono">{block.agentId}</span>
          ：它不存在或当前身份无权访问，未执行任何查询。
        </p>
      );
    case 'sql_call':
      return (
        <div className="flex min-w-0 flex-col gap-1">
          {block.tool === 'run_trusted_asset' ? (
            <span className="text-xs text-muted-foreground">
              可信资产：<span className="font-mono">{block.asset}</span>（参数：
              <span className="font-mono">{formatParams(block.params)}</span>）
            </span>
          ) : (
            <span className="text-xs text-muted-foreground">SQL（{block.tool}）</span>
          )}
          <CodeBlock code={block.sql} />
        </div>
      );
    case 'sql_result':
      return <SqlResultView result={block.result} question={question} />;
    case 'error':
      return (
        <p data-slot="turn-error" className="text-xs text-destructive">
          {block.message}
        </p>
      );
  }
}

/** 一轮问答：问题、所用身份、事件块、结束状态与追问。 */
export function TurnView({ turn, onAsk }: TurnViewProps) {
  const blocks = toBlocks(turn.events);

  return (
    <article data-slot="turn" className="flex flex-col gap-2">
      <div className="flex flex-col items-end gap-1">
        <p className="max-w-[85%] rounded-lg border border-border bg-secondary px-3 py-2 text-sm text-secondary-foreground">
          {turn.question}
        </p>
        <Badge variant="outline" className="font-mono">
          身份：{turn.user_id}
        </Badge>
      </div>
      <div className="flex min-w-0 flex-col gap-2">
        {blocks.map((block) => (
          <BlockView key={block.key} block={block} question={turn.question} />
        ))}
        {turn.status === 'stopped' && (
          <p className="text-xs text-muted-foreground">已停止：已生成的内容保留。</p>
        )}
        {turn.status === 'failed' && <p className="text-xs text-destructive">本轮失败。</p>}
        {turn.status === 'completed' && onAsk && <FollowUps turn={turn} onPick={onAsk} />}
      </div>
    </article>
  );
}
