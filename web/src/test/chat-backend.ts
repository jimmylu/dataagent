import { act } from '@testing-library/react';
import type {
  AgentSummary,
  ChatEntry,
  ChatEvent,
  ChatMode,
  ChatSessionSummary,
  ChatTurn,
} from '@/lib/api';
import {
  type ControlledSse,
  controlledSse,
  errorResponse,
  type FetchHandler,
  type FetchStub,
  installFetch,
  jsonResponse,
  type RecordedRequest,
  sseFrame,
} from './api-stub';
import { chatTurn, sessionDetail, sessionSummary } from './chat-fixtures';

/**
 * 内存里的问数接口：会话的增删改查、推荐问题、消息流与停止。
 * 形状按后端契约给出（`src/genie/api/routers/chat.py`、`src/genie/chat/service.py`）：
 * 列表按更新时间倒序、标题在第一轮提问时生成、模式只对 agent 会话生效、
 * 同一会话同时只允许一轮、停止正在运行的一轮返回 202。
 */

const BASE_TIME = Date.parse('2026-12-24T00:00:00.000Z');
const TITLE_LENGTH = 60;

export interface ChatBackendOptions {
  agents?: readonly AgentSummary[];
  sessions?: readonly ChatSessionSummary[];
  /** 各会话已有的轮次。 */
  turns?: Readonly<Record<string, readonly ChatTurn[]>>;
  /** `GET /chat/suggestions` 的返回；按入口与 agent 区分。 */
  suggestions?:
    | readonly string[]
    | ((entry: string | null, agentId: string | null) => readonly string[]);
  /** 故障注入：返回响应时该请求不再走正常逻辑。 */
  fault?: (request: RecordedRequest) => Response | undefined;
}

export interface ChatBackend {
  stub: FetchStub;
  /** 请求处理函数；别的桩（例如 Genie Code 的）可以把它当作兜底。 */
  handler: FetchHandler;
  /** 某个会话当前保存的轮次；测试可以直接往里 push 造历史。 */
  turnsOf: (sessionId: string) => ChatTurn[];
  session: (sessionId: string) => ChatSessionSummary | undefined;
  /** 推一个事件到最近一次打开的流上，并记入该轮的事件日志。 */
  emit: (event: string, data: object) => void;
  /** 以给定状态结束最近一次打开的流。 */
  finish: (status: 'completed' | 'stopped' | 'failed') => void;
}

export function chatBackend(options: ChatBackendOptions = {}): ChatBackend {
  const agents = [...(options.agents ?? [])];
  const sessions = new Map<string, ChatSessionSummary>();
  for (const session of options.sessions ?? []) {
    sessions.set(session.id, { ...session });
  }

  const turns = new Map<string, ChatTurn[]>();
  const turnsOf = (sessionId: string): ChatTurn[] => {
    const existing = turns.get(sessionId);
    if (existing) {
      return existing;
    }
    const list: ChatTurn[] = [];
    turns.set(sessionId, list);
    return list;
  };
  for (const [sessionId, list] of Object.entries(options.turns ?? {})) {
    turnsOf(sessionId).push(...list.map((turn) => ({ ...turn })));
  }

  let clock = 0;
  const tick = (): string => {
    clock += 1000;
    return new Date(BASE_TIME + clock).toISOString();
  };
  let created = 0;
  let live: { turn: ChatTurn; stream: ControlledSse; seq: number } | null = null;

  const summaryOf = (session: ChatSessionSummary): ChatSessionSummary => ({
    ...session,
    message_count: turnsOf(session.id).length,
  });
  const byRecency = (a: ChatSessionSummary, b: ChatSessionSummary): number =>
    b.updated_at.localeCompare(a.updated_at) || b.id.localeCompare(a.id);

  const handler: FetchHandler = (request) => {
    const { method, path } = request;
    const fault = options.fault?.(request);
    if (fault) {
      return fault;
    }

    if (path === '/api/v1/agents') {
      return jsonResponse(agents);
    }
    if (path === '/api/v1/chat/suggestions') {
      const entry = request.search.get('entry');
      const agentId = request.search.get('agent_id');
      const questions =
        typeof options.suggestions === 'function'
          ? options.suggestions(entry, agentId)
          : (options.suggestions ?? []);
      return jsonResponse({ questions });
    }
    if (path === '/api/v1/chat/sessions') {
      if (method === 'GET') {
        return jsonResponse([...sessions.values()].sort(byRecency).map(summaryOf));
      }
      if (method === 'POST') {
        const body = request.body as {
          entry: ChatEntry;
          agent_id: string | null;
          mode: ChatMode;
        };
        created += 1;
        const now = tick();
        const session = sessionSummary({
          id: `created-${created}`,
          title: '',
          entry: body.entry,
          agent_id: body.entry === 'agent' ? body.agent_id : null,
          agent_name: agents.find((agent) => agent.id === body.agent_id)?.name ?? null,
          mode: body.mode,
          created_at: now,
          updated_at: now,
        });
        sessions.set(session.id, session);
        return jsonResponse(summaryOf(session), 201);
      }
    }

    const detail = /^\/api\/v1\/chat\/sessions\/([^/]+)$/.exec(path);
    if (detail) {
      const session = sessions.get(detail[1]);
      if (!session) {
        return errorResponse(404, 'NOT_FOUND', `unknown chat session: ${detail[1]}`);
      }
      if (method === 'GET') {
        return jsonResponse(sessionDetail(summaryOf(session), turnsOf(session.id)));
      }
      if (method === 'PATCH') {
        const body = request.body as { title?: string; mode?: ChatMode };
        if (body.title !== undefined) {
          session.title = body.title;
        }
        if (body.mode !== undefined && session.entry === 'agent') {
          session.mode = body.mode;
        }
        session.updated_at = tick();
        return jsonResponse(summaryOf(session));
      }
      if (method === 'DELETE') {
        sessions.delete(session.id);
        turns.delete(session.id);
        return new Response(null, { status: 204 });
      }
    }

    const messages = /^\/api\/v1\/chat\/sessions\/([^/]+)\/messages$/.exec(path);
    if (messages && method === 'POST') {
      const session = sessions.get(messages[1]);
      if (!session) {
        return errorResponse(404, 'NOT_FOUND', `unknown chat session: ${messages[1]}`);
      }
      if (live) {
        return errorResponse(409, 'TURN_RUNNING', 'a turn is already running in this session');
      }
      const body = request.body as { question: string };
      const list = turnsOf(session.id);
      const turn = chatTurn({
        id: `m${list.length + 1}`,
        question: body.question,
        user_id: request.userId ?? 'alice',
        status: 'running',
        events: [],
        answer: '',
        completed_at: null,
      });
      list.push(turn);
      if (!session.title) {
        session.title = body.question.slice(0, TITLE_LENGTH);
      }
      session.updated_at = tick();
      const stream = controlledSse();
      live = { turn, stream, seq: 0 };
      return stream.response;
    }

    const stop = /^\/api\/v1\/chat\/sessions\/([^/]+)\/messages\/([^/]+)\/stop$/.exec(path);
    if (stop && method === 'POST') {
      const turn = turnsOf(stop[1]).find((item) => item.id === stop[2]);
      if (!turn) {
        return errorResponse(404, 'NOT_FOUND', `unknown message: ${stop[2]}`);
      }
      if (live?.turn === turn) {
        return jsonResponse({ status: 'stopping' }, 202);
      }
      return jsonResponse({ status: turn.status });
    }

    return errorResponse(404, 'NOT_FOUND', `unexpected ${method} ${path}`);
  };
  const stub = installFetch(handler);

  const emit = (event: string, data: object): void => {
    if (!live) {
      throw new Error('没有打开的消息流：先发一条消息');
    }
    const current = live;
    current.seq += 1;
    const payload = { seq: current.seq, message_id: current.turn.id, ...data };
    if (event !== 'done') {
      current.turn.events.push(payload as ChatEvent);
      if (event === 'text' && 'text' in data) {
        current.turn.answer += String((data as { text: unknown }).text);
      }
    }
    act(() => {
      current.stream.push(sseFrame(event, payload, current.seq));
    });
  };

  const finish = (status: 'completed' | 'stopped' | 'failed'): void => {
    if (!live) {
      throw new Error('没有打开的消息流：先发一条消息');
    }
    const current = live;
    live = null;
    current.turn.status = status;
    current.turn.completed_at = tick();
    // 后端的 done 事件不带 `id:` 行。
    act(() => {
      current.stream.push(
        sseFrame('done', { seq: current.seq + 1, message_id: current.turn.id, status }),
      );
      current.stream.close();
    });
  };

  return {
    stub,
    handler,
    turnsOf,
    session: (sessionId) => sessions.get(sessionId),
    emit,
    finish,
  };
}
