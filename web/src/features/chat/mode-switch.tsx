import type { ChatMode, ChatSessionSummary } from '@/lib/api';
import { cn } from '@/lib/utils';
import { useUpdateSession } from './queries';

const MODES: { mode: ChatMode; label: string }[] = [
  { mode: 'chat', label: 'Chat' },
  { mode: 'agent', label: 'Agent' },
];

export interface ModeSwitchProps {
  session: ChatSessionSummary;
}

/**
 * 模式切换：Genie Agent 会话在 Chat 与 Agent 两种模式间切换，切换在下一轮生效，
 * 对话上下文保留。Genie One 固定走路由，不提供切换。
 */
export function ModeSwitch({ session }: ModeSwitchProps) {
  const update = useUpdateSession();

  if (session.entry === 'one') {
    return (
      <span className="shrink-0 text-xs text-muted-foreground">Genie One 固定使用路由模式</span>
    );
  }

  return (
    <div className="flex min-w-0 flex-col items-end gap-1">
      <div role="radiogroup" aria-label="模式" className="flex items-center gap-1">
        {MODES.map((item) => (
          <label
            key={item.mode}
            className={cn(
              'flex cursor-pointer items-center gap-1.5 rounded-md border border-border px-2 py-1 text-xs transition-colors',
              'hover:bg-accent',
              session.mode === item.mode && 'bg-accent',
            )}
          >
            <input
              type="radio"
              name={`chat-mode-${session.id}`}
              className="accent-foreground"
              checked={session.mode === item.mode}
              disabled={update.isPending}
              onChange={() => update.mutate({ sessionId: session.id, mode: item.mode })}
            />
            <span>{item.label}</span>
          </label>
        ))}
      </div>
      {update.isError && (
        <p className="text-xs text-destructive">{(update.error as Error).message}</p>
      )}
    </div>
  );
}
