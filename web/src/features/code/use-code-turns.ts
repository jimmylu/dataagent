import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { api } from '@/app/api';
import { openGenieStream } from '@/app/sse';
import { useIdentityStore } from '@/app/state/identity';
import type { CodeEvent, CodePageContext, CodeStep, CodeTurn, TurnStatus } from '@/lib/api';
import { describeStreamError, type SseStream } from '@/lib/sse';
import { useInvalidateResources } from './invalidation';
import { codeKeys, useConversationQuery } from './queries';
import { emitCodeStep } from './step-results';

function localTurnId(): string {
  const random = globalThis.crypto?.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;
  return `local:${random}`;
}

function upsertStep(steps: readonly CodeStep[], step: CodeStep): CodeStep[] {
  const index = steps.findIndex((item) => item.id === step.id);
  if (index === -1) {
    return [...steps, step];
  }
  return steps.map((item, position) => (position === index ? step : item));
}

export interface CodeTurns {
  /** 已持久化的轮次，加上正在进行的那一轮。 */
  turns: CodeTurn[];
  /** 对话查询（加载、错误、重试）。 */
  conversation: ReturnType<typeof useConversationQuery>;
  isRunning: boolean;
  send: (text: string, context: CodePageContext) => void;
  stop: () => Promise<void>;
  /** 步骤被确认、取消或撤销后，把新状态落到正在进行的那一轮上。 */
  applyStep: (turnId: string, step: CodeStep) => void;
}

/**
 * Genie Code 的对话：服务端保存的历史 + 本地正在进行的一轮。
 * 文本与步骤按到达顺序追加到本地轮次；收到 done 后让对话重新拉取，
 * 服务端的副本到达后本地轮次再退场。资源变更事件让对应页面的查询失效。
 */
export function useCodeTurns(): CodeTurns {
  const queryClient = useQueryClient();
  const conversation = useConversationQuery();
  const invalidateResources = useInvalidateResources();
  const [live, setLive] = useState<CodeTurn | null>(null);
  const streamRef = useRef<SseStream | null>(null);

  // 面板关闭时中止仍在进行的流（服务端把连接断开当作停止请求）。
  useEffect(
    () => () => {
      streamRef.current?.cancel();
      streamRef.current = null;
    },
    [],
  );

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

  // 服务端已保存这一轮后，本地轮次退场。
  useEffect(() => {
    if (!live || live.status === 'running' || !conversation.data) {
      return;
    }
    if (conversation.data.messages.some((turn) => turn.id === live.id)) {
      setLive(null);
    }
  }, [live, conversation.data]);

  const send = (text: string, context: CodePageContext): void => {
    const trimmed = text.trim();
    if (!trimmed || streamRef.current) {
      return;
    }

    setLive({
      id: localTurnId(),
      text: trimmed,
      page: context.page,
      context,
      user_id: useIdentityStore.getState().userId,
      status: 'running',
      events: [],
      steps: [],
      error: null,
      created_at: new Date().toISOString(),
      completed_at: null,
    });

    const stream = openGenieStream('/code/messages', {
      method: 'POST',
      body: { text: trimmed, context },
    });
    streamRef.current = stream;
    // 只有仍是当前流时才写入：被停止的流（切换身份、收起面板）不再写进页面。
    // 判断在调用时做：状态更新函数执行时流可能已经结束。
    const update = (change: (turn: CodeTurn) => CodeTurn): void => {
      if (streamRef.current !== stream) {
        return;
      }
      setLive((previous) => (previous ? change(previous) : previous));
    };

    void (async () => {
      try {
        for await (const event of stream.events) {
          if (event.event === 'done') {
            const status = (event.data as { status?: TurnStatus }).status ?? 'completed';
            update((turn) => ({ ...turn, status }));
            break;
          }
          const data = event.data as CodeEvent;
          if (data.type === 'state_changed') {
            invalidateResources(data.resources);
          }
          if (data.type === 'step') {
            emitCodeStep(data.step);
          }
          update((turn) => ({
            ...turn,
            id: data.message_id,
            events: [...turn.events, data],
            steps: data.type === 'step' ? upsertStep(turn.steps, data.step) : turn.steps,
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
        if (streamRef.current === stream) {
          streamRef.current = null;
        }
        void queryClient.invalidateQueries({ queryKey: codeKeys.conversation });
      }
    })();
  };

  const stop = async (): Promise<void> => {
    let turnId = live && !live.id.startsWith('local:') ? live.id : null;
    if (!turnId) {
      // 还没收到任何事件时轮次标识未知：向服务端要正在运行的那一轮。
      const current = await api.code.getConversation();
      turnId =
        [...current.messages].reverse().find((turn) => turn.status === 'running')?.id ?? null;
    }
    if (turnId) {
      await api.code.stopTurn(turnId);
    }
  };

  const applyStep = (turnId: string, step: CodeStep): void => {
    setLive((previous) =>
      previous && previous.id === turnId
        ? { ...previous, steps: upsertStep(previous.steps, step) }
        : previous,
    );
  };

  const turns = useMemo(() => {
    const persisted = conversation.data?.messages ?? [];
    if (!live) {
      return persisted;
    }
    return [...persisted.filter((turn) => turn.id !== live.id), live];
  }, [conversation.data, live]);

  return {
    turns,
    conversation,
    isRunning: live?.status === 'running',
    send,
    stop,
    applyStep,
  };
}
