import { Pencil, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { AsyncBoundary, type AsyncBoundaryQuery } from '@/app/async-boundary';
import { EmptyState, LoadingState } from '@/components/feedback';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import type { ChatSessionSummary } from '@/lib/api';
import { cn } from '@/lib/utils';
import { useDeleteSession, useUpdateSession } from './queries';

export function sessionLabel(session: ChatSessionSummary): string {
  return session.title.trim() || '未命名会话';
}

function entryLabel(session: ChatSessionSummary): string {
  if (session.entry === 'one') {
    return 'Genie One';
  }
  return session.agent_name ?? session.agent_id ?? 'Agent';
}

export interface SessionListProps {
  query: AsyncBoundaryQuery<ChatSessionSummary[]>;
  selectedId: string | null;
  onSelect: (sessionId: string) => void;
  onCreate: () => void;
  canCreate: boolean;
  creating: boolean;
  /** 被删除的会话；父组件据此清掉选中状态。 */
  onDeleted: (sessionId: string) => void;
}

export function SessionList({
  query,
  selectedId,
  onSelect,
  onCreate,
  canCreate,
  creating,
  onDeleted,
}: SessionListProps) {
  return (
    <section aria-label="会话" className="flex max-h-1/2 min-h-0 flex-col">
      <div className="flex h-12 shrink-0 items-center justify-between border-b border-border px-3">
        <h2 className="text-sm font-medium">会话</h2>
        <Button size="sm" variant="secondary" onClick={onCreate} disabled={!canCreate || creating}>
          新建会话
        </Button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto p-2">
        <AsyncBoundary
          query={query}
          isEmpty={(sessions) => sessions.length === 0}
          loading={<LoadingState variant="list" rows={3} />}
          empty={<EmptyState title="还没有会话" description="新建一个会话开始提问。" />}
        >
          {(sessions) => (
            <ul aria-label="会话列表" className="flex flex-col gap-1">
              {sessions.map((session) => (
                <SessionItem
                  key={session.id}
                  session={session}
                  selected={session.id === selectedId}
                  onSelect={() => onSelect(session.id)}
                  onDeleted={() => onDeleted(session.id)}
                />
              ))}
            </ul>
          )}
        </AsyncBoundary>
      </div>
    </section>
  );
}

interface SessionItemProps {
  session: ChatSessionSummary;
  selected: boolean;
  onSelect: () => void;
  onDeleted: () => void;
}

function SessionItem({ session, selected, onSelect, onDeleted }: SessionItemProps) {
  const update = useUpdateSession();
  const remove = useDeleteSession();
  const [draft, setDraft] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const label = sessionLabel(session);

  const save = (): void => {
    const title = draft?.trim() ?? '';
    if (!title) {
      return;
    }
    update.mutate({ sessionId: session.id, title }, { onSuccess: () => setDraft(null) });
  };

  return (
    <li
      data-selected={selected ? 'true' : undefined}
      className={cn(
        'flex items-start gap-1 rounded-md border border-transparent p-1 transition-colors',
        selected && 'border-border bg-accent',
      )}
    >
      {draft !== null ? (
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <Input
            aria-label="会话名称"
            value={draft}
            autoFocus
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') {
                event.preventDefault();
                save();
              }
              if (event.key === 'Escape') {
                event.preventDefault();
                setDraft(null);
              }
            }}
          />
          <div className="flex items-center gap-1">
            <Button size="sm" onClick={save} disabled={!draft.trim() || update.isPending}>
              保存
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setDraft(null)}>
              取消
            </Button>
          </div>
        </div>
      ) : confirming ? (
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <p className="text-xs text-muted-foreground">删除后无法恢复。</p>
          <div className="flex items-center gap-1">
            <Button
              size="sm"
              variant="destructive"
              disabled={remove.isPending}
              onClick={() =>
                remove.mutate(session.id, {
                  onSuccess: () => {
                    setConfirming(false);
                    onDeleted();
                  },
                })
              }
            >
              确认删除
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setConfirming(false)}>
              取消
            </Button>
          </div>
        </div>
      ) : (
        <>
          <button
            type="button"
            aria-label={label}
            aria-current={selected ? 'true' : undefined}
            onClick={onSelect}
            className={cn(
              'flex min-w-0 flex-1 flex-col gap-0.5 rounded-sm px-1.5 py-1 text-left outline-none',
              'hover:bg-accent focus-visible:ring-1 focus-visible:ring-ring',
            )}
          >
            <span className="truncate text-sm text-foreground">{label}</span>
            <span className="truncate text-xs text-muted-foreground">{entryLabel(session)}</span>
          </button>
          <Button
            variant="ghost"
            size="icon"
            aria-label={`重命名会话 ${label}`}
            onClick={() => setDraft(label)}
          >
            <Pencil />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            aria-label={`删除会话 ${label}`}
            onClick={() => setConfirming(true)}
          >
            <Trash2 />
          </Button>
        </>
      )}
    </li>
  );
}
