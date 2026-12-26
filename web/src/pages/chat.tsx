import { useNavigate, useSearch } from '@tanstack/react-router';
import { useEffect, useState } from 'react';
import { AsyncBoundary } from '@/app/async-boundary';
import { useAgentsQuery } from '@/app/queries';
import { getSurface } from '@/app/routes';
import { useIdentityStore } from '@/app/state/identity';
import { EmptyState, LoadingState } from '@/components/feedback';
import { Composer } from '@/features/chat/composer';
import { type EntryChoice, EntryPicker } from '@/features/chat/entry-picker';
import { lastSql } from '@/features/chat/follow-ups';
import { ModeSwitch } from '@/features/chat/mode-switch';
import { useCreateSession, useSessionsQuery } from '@/features/chat/queries';
import { SessionList, sessionLabel } from '@/features/chat/session-list';
import { Suggestions } from '@/features/chat/suggestions';
import { TurnView } from '@/features/chat/turn-view';
import { useChatTurns } from '@/features/chat/use-chat-turns';
import { usePageContext } from '@/features/code/page-context';

export function ChatPage() {
  const surface = getSurface('chat');
  const agents = useAgentsQuery();
  const sessions = useSessionsQuery();
  // 选中的会话就是地址里的 ?session=：选中、新建、删除都改地址，刷新后按地址栏回到该会话；
  // ?q= 是从目录页带过来的问题，预填进输入框。
  const { session: sessionParam, q: questionParam } = useSearch({ from: '/chat' });
  const navigate = useNavigate();
  const selectedId = sessionParam ?? null;
  const [choice, setChoice] = useState<EntryChoice>({ entry: 'one', agentId: null });
  const create = useCreateSession();
  const { turns, session, isRunning, send, stop } = useChatTurns(selectedId);

  const agentList = agents.data ?? [];
  const canCreate = agents.isSuccess && agentList.length > 0;
  // 详情比列表早到时以详情为准（模式切换后两边都会重新拉取）。
  const active = session.data ?? sessions.data?.find((item) => item.id === selectedId) ?? null;

  const select = (sessionId: string | null): void => {
    void navigate({
      to: '/chat',
      search: (previous) => {
        const next = { ...previous };
        if (sessionId) {
          next.session = sessionId;
        } else {
          delete next.session;
        }
        return next;
      },
    });
  };

  // 切换身份：地址里的会话属于上一身份，不再选中它。订阅在 setUserId 的同时触发，
  // 早于页面按新身份重新渲染；地址用 replace 改写，后退不会回到上一身份的会话。
  useEffect(
    () =>
      useIdentityStore.subscribe((state, previous) => {
        if (state.userId !== previous.userId) {
          void navigate({ to: '/chat', search: {}, replace: true });
        }
      }),
    [navigate],
  );

  // 入口列表标出当前会话所属的入口；换了会话就跟着换。
  useEffect(() => {
    if (!active) {
      return;
    }
    setChoice((current) =>
      current.entry === active.entry && current.agentId === active.agent_id
        ? current
        : { entry: active.entry, agentId: active.agent_id },
    );
  }, [active]);

  // 最近一轮的问题与 SQL 随上下文给 Genie Code：它据此把结果加入仪表盘、生成追问。
  const last = turns.at(-1);

  usePageContext({
    page: 'chat',
    title: active ? sessionLabel(active) : undefined,
    selection: active ? { type: 'chat_session', id: active.id } : undefined,
    summary: active
      ? {
          entry: active.entry,
          agent_id: active.agent_id,
          mode: active.mode,
          turns: turns.length,
          last_question: last?.question,
          last_sql: lastSql(last),
        }
      : undefined,
  });

  const ask = (text: string): void => {
    send(text);
    if (questionParam) {
      // 预填的问题已经发出：地址里不再保留它，刷新后不会再次预填。
      void navigate({
        to: '/chat',
        search: (previous) => ({ session: previous.session }),
        replace: true,
      });
    }
  };

  const createSession = (): void => {
    create.mutate(
      { entry: choice.entry, agent_id: choice.agentId, mode: 'chat' },
      { onSuccess: (created) => select(created.id) },
    );
  };

  return (
    <div className="flex h-full min-w-0 flex-col">
      <header className="flex shrink-0 items-center gap-3 border-b border-border px-6 py-3">
        <h1 className="text-base font-semibold tracking-tight">{surface.label}</h1>
        <p className="max-w-2xl truncate text-xs text-muted-foreground">{surface.description}</p>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside className="flex w-64 shrink-0 flex-col border-r border-border bg-card">
          <SessionList
            query={sessions}
            selectedId={selectedId}
            onSelect={select}
            onCreate={createSession}
            canCreate={canCreate}
            creating={create.isPending}
            onDeleted={(sessionId) => {
              if (sessionId === selectedId) {
                select(null);
              }
            }}
          />
          {/* 入口列表始终显示：打开已有会话时标出它所属的入口，换一个入口再新建会话。 */}
          <section
            aria-label="入口"
            className="flex min-h-0 flex-1 flex-col border-t border-border"
          >
            <div className="flex h-9 shrink-0 items-center px-3">
              <h2 className="text-sm font-medium">入口</h2>
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto p-2">
              <AsyncBoundary
                query={agents}
                isEmpty={(data) => data.length === 0}
                loading={<LoadingState variant="list" rows={2} />}
                empty={
                  <EmptyState
                    title="Genie One 暂时无法使用"
                    description="当前身份没有可访问的 agent。"
                    className="py-4"
                  />
                }
              >
                {(data) => <EntryPicker agents={data} value={choice} onChange={setChoice} />}
              </AsyncBoundary>
            </div>
          </section>
        </aside>

        <div className="flex min-w-0 flex-1 flex-col">
          {active ? (
            <>
              <div className="flex shrink-0 items-center gap-2 border-b border-border px-4 py-2">
                <h2 className="truncate text-sm font-medium">{sessionLabel(active)}</h2>
                <span className="shrink-0 text-xs text-muted-foreground">
                  {active.entry === 'one'
                    ? 'Genie One'
                    : (active.agent_name ?? active.agent_id ?? 'Agent')}
                </span>
                <div className="ml-auto min-w-0">
                  <ModeSwitch key={active.id} session={active} />
                </div>
              </div>
              <div className="min-h-0 flex-1 overflow-y-auto p-4">
                <AsyncBoundary
                  query={session}
                  isEmpty={() => turns.length === 0}
                  loading={<LoadingState variant="text" rows={4} />}
                  empty={
                    <div className="flex flex-col gap-4">
                      <EmptyState
                        title="开始提问"
                        description="用自然语言提问，Genie 会给出 SQL、结果与图表。"
                      />
                      <Suggestions entry={active.entry} agentId={active.agent_id} onPick={send} />
                    </div>
                  }
                >
                  {() => (
                    <div className="flex flex-col gap-6">
                      {turns.map((turn) => (
                        <TurnView key={turn.id} turn={turn} onAsk={isRunning ? undefined : send} />
                      ))}
                    </div>
                  )}
                </AsyncBoundary>
              </div>
              <Composer
                key={active.id}
                disabled={false}
                running={isRunning}
                onSend={ask}
                onStop={() => void stop()}
                initialText={active.id === sessionParam ? questionParam : undefined}
              />
            </>
          ) : (
            <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-6">
              <h2 className="text-sm font-medium">新建会话</h2>
              <p className="text-xs text-muted-foreground">在左侧选择入口，然后点「新建会话」。</p>
              {create.isError && (
                <p className="text-xs text-destructive">{(create.error as Error).message}</p>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
