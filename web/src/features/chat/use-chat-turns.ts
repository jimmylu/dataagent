import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { api } from '@/app/api';
import { openGenieStream } from '@/app/sse';
import { useIdentityStore } from '@/app/state/identity';
import type { ChatEvent, ChatTurn, TurnStatus } from '@/lib/api';
import { describeStreamError, type SseStream } from '@/lib/sse';
import { chatKeys, useSessionQuery } from './queries';

function localTurnId(): string {
  const random = globalThis.crypto?.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;
  return `local:${random}`;
}

/** 正在进行的一轮，连同它属于哪个会话：切换会话时不会把上一会话的轮次带过来。 */
interface LiveTurn {
  sessionId: string;
  turn: ChatTurn;
}

export interface ChatTurns {
  /** 已持久化的轮次，加上正在进行的那一轮。 */
  turns: ChatTurn[];
  /** 会话详情查询（加载、错误、重试）。 */
  session: ReturnType<typeof useSessionQuery>;
  isRunning: boolean;
  send: (question: string) => void;
  stop: () => Promise<void>;
}

/**
 * 一个会话的轮次：服务端持久化的历史 + 本地正在进行的一轮。
 * 流上的事件按到达顺序追加到本地轮次；收到 done 后让会话详情重新拉取，
 * 服务端的副本到达后本地轮次再退场，界面上不会闪烁或丢内容。
 */
export function useChatTurns(sessionId: string | null): ChatTurns {
  const queryClient = useQueryClient();
  const session = useSessionQuery(sessionId);
  const [live, setLive] = useState<LiveTurn | null>(null);
  const streamRef = useRef<{ sessionId: string; stream: SseStream } | null>(null);

  // 切换身份：进行中的流已由 openGenieStream 中止，本地这一轮也不再保留。
  useEffect(
    () =>
      useIdentityStore.subscribe((state, previous) => {
        if (state.userId !== previous.userId) {
          streamRef.current = null;
          setLive(null);
        }
      }),
    [],
  );

  // 离开会话时中止该会话仍在进行的流（服务端把连接断开当作停止请求）。
  useEffect(() => {
    const leaving = sessionId;
    return () => {
      if (streamRef.current?.sessionId === leaving) {
        streamRef.current.stream.cancel();
        streamRef.current = null;
      }
    };
  }, [sessionId]);

  const liveTurn = live?.sessionId === sessionId ? live.turn : null;

  // 服务端已保存这一轮后，本地轮次退场。
  useEffect(() => {
    if (!liveTurn || liveTurn.status === 'running' || !session.data) {
      return;
    }
    if (session.data.messages.some((turn) => turn.id === liveTurn.id)) {
      setLive(null);
    }
  }, [liveTurn, session.data]);

  const send = (question: string): void => {
    const trimmed = question.trim();
    if (!sessionId || !trimmed || streamRef.current) {
      return;
    }

    setLive({
      sessionId,
      turn: {
        id: localTurnId(),
        question: trimmed,
        user_id: useIdentityStore.getState().userId,
        status: 'running',
        events: [],
        answer: '',
        error: null,
        created_at: new Date().toISOString(),
        completed_at: null,
      },
    });

    const stream = openGenieStream(`/chat/sessions/${sessionId}/messages`, {
      method: 'POST',
      body: { question: trimmed },
    });
    streamRef.current = { sessionId, stream };
    // 只有仍是当前流时才写入：被停止的流（切换身份、离开会话）不再写进页面。
    // 判断在调用时做：状态更新函数执行时流可能已经结束。
    const update = (change: (turn: ChatTurn) => ChatTurn): void => {
      if (streamRef.current?.stream !== stream) {
        return;
      }
      setLive((previous) =>
        previous && previous.sessionId === sessionId
          ? { ...previous, turn: change(previous.turn) }
          : previous,
      );
    };

    void (async () => {
      try {
        for await (const event of stream.events) {
          if (event.event === 'done') {
            const status = (event.data as { status?: TurnStatus }).status ?? 'completed';
            update((turn) => ({ ...turn, status }));
            break;
          }
          const data = event.data as ChatEvent;
          update((turn) => ({
            ...turn,
            id: data.message_id,
            events: [...turn.events, data],
          }));
        }
      } catch (cause) {
        update((turn) => ({
          ...turn,
          status: 'failed',
          events: [
            ...turn.events,
            {
              seq: (turn.events.at(-1)?.seq ?? 0) + 1,
              message_id: turn.id,
              type: 'error',
              message: describeStreamError(cause),
            },
          ],
        }));
      } finally {
        if (streamRef.current?.stream === stream) {
          streamRef.current = null;
        }
        void queryClient.invalidateQueries({ queryKey: chatKeys.session(sessionId) });
        void queryClient.invalidateQueries({ queryKey: chatKeys.sessions });
      }
    })();
  };

  const stop = async (): Promise<void> => {
    if (!sessionId) {
      return;
    }
    let messageId = liveTurn && !liveTurn.id.startsWith('local:') ? liveTurn.id : null;
    if (!messageId) {
      // 还没收到任何事件时轮次标识未知：向服务端要正在运行的那一轮。
      const current = await api.chat.getSession(sessionId);
      messageId =
        [...current.messages].reverse().find((turn) => turn.status === 'running')?.id ?? null;
    }
    if (messageId) {
      await api.chat.stopTurn(sessionId, messageId);
    }
  };

  const turns = useMemo(() => {
    const persisted = session.data?.messages ?? [];
    if (!liveTurn) {
      return persisted;
    }
    return [...persisted.filter((turn) => turn.id !== liveTurn.id), liveTurn];
  }, [session.data, liveTurn]);

  return {
    turns,
    session,
    isRunning: liveTurn?.status === 'running',
    send,
    stop,
  };
}
