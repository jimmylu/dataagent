import { act } from '@testing-library/react';
import type { ActionDescription, CodeEvent, CodePageContext, CodeStep, CodeTurn } from '@/lib/api';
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
import { codeTurn } from './chat-fixtures';

/**
 * 内存里的 Genie Code 接口：对话、消息流、停止、步骤的确认 / 取消 / 撤销与动作清单。
 * 形状按后端契约给出（`src/genie/api/routers/code.py`、`src/genie/code/service.py`）：
 * 每个用户一份对话、同一时间只允许一轮、停止正在运行的一轮返回 202、
 * 步骤的确认 / 取消 / 撤销只改对话文档里的步骤（不改事件日志）、动作清单按页面给出。
 */

const BASE_TIME = Date.parse('2026-12-24T00:00:00.000Z');

export interface CodeBackendOptions {
  /** 各页面的动作清单；`common` 是通用只读动作。 */
  actions?: Readonly<Record<string, readonly ActionDescription[]>>;
  turns?: readonly CodeTurn[];
  /** 其余请求（例如问数页的会话）交给它；没给时返回 404。 */
  fallback?: FetchHandler;
  /** 故障注入：返回响应时该请求不再走正常逻辑。 */
  fault?: (request: RecordedRequest) => Response | undefined;
}

export interface CodeBackend {
  stub: FetchStub;
  /** 对话里保存的轮次；测试可以直接往里 push 造历史。 */
  turns: CodeTurn[];
  /** 推一个事件到最近一次打开的流上，并记入该轮的事件日志与步骤。 */
  emit: (event: 'text' | 'step' | 'state_changed' | 'error', data: object) => void;
  /** 以给定状态结束最近一次打开的流。 */
  finish: (status: 'completed' | 'stopped' | 'failed') => void;
}

export function codeBackend(options: CodeBackendOptions = {}): CodeBackend {
  const turns: CodeTurn[] = (options.turns ?? []).map((turn) => ({ ...turn }));
  let clock = 0;
  const tick = (): string => {
    clock += 1000;
    return new Date(BASE_TIME + clock).toISOString();
  };
  let live: { turn: CodeTurn; stream: ControlledSse; seq: number } | null = null;

  const conversation = (): unknown => ({
    id: 'conv-1',
    owner: 'alice',
    created_at: new Date(BASE_TIME).toISOString(),
    updated_at: tick(),
    messages: turns,
  });

  const stub = installFetch((request) => {
    const { method, path } = request;
    const fault = options.fault?.(request);
    if (fault) {
      return fault;
    }

    if (path === '/api/v1/actions' && method === 'GET') {
      const page = request.search.get('page');
      const all = Object.values(options.actions ?? {}).flat();
      return jsonResponse(page === null ? all : (options.actions?.[page] ?? []));
    }

    if (path === '/api/v1/code/conversation' && method === 'GET') {
      return jsonResponse(conversation());
    }

    if (path === '/api/v1/code/messages' && method === 'POST') {
      if (live) {
        return errorResponse(409, 'TURN_RUNNING', 'a Genie Code turn is already running');
      }
      const body = request.body as { text: string; context: CodePageContext };
      const turn = codeTurn({
        id: `t${turns.length + 1}`,
        text: body.text,
        page: body.context.page,
        context: body.context,
        user_id: request.userId ?? 'alice',
        status: 'running',
        events: [],
        steps: [],
        completed_at: null,
      });
      turns.push(turn);
      const stream = controlledSse();
      live = { turn, stream, seq: 0 };
      return stream.response;
    }

    if (path === '/api/v1/code/stop' && method === 'POST') {
      const body = request.body as { turn_id: string };
      const turn = turns.find((item) => item.id === body.turn_id);
      if (!turn) {
        return errorResponse(404, 'NOT_FOUND', `unknown turn: ${body.turn_id}`);
      }
      if (live?.turn === turn) {
        return jsonResponse({ status: 'stopping' }, 202);
      }
      return jsonResponse({ status: turn.status });
    }

    const resolved = /^\/api\/v1\/code\/steps\/([^/]+)\/([^/]+)\/(confirm|cancel|undo)$/.exec(path);
    if (resolved && method === 'POST') {
      const turn = turns.find((item) => item.id === resolved[1]);
      const step = turn?.steps.find((item) => item.id === resolved[2]);
      if (!turn || !step) {
        return errorResponse(404, 'NOT_FOUND', `unknown step: ${resolved[2]}`);
      }
      const decision = resolved[3];
      if (decision === 'confirm') {
        if (step.status !== 'pending_confirmation') {
          return errorResponse(409, 'NOT_PENDING', 'this step is not waiting for confirmation');
        }
        step.status = 'done';
        step.summary = step.summary || `已执行 ${step.action}`;
      } else if (decision === 'cancel') {
        if (step.status !== 'pending_confirmation') {
          return errorResponse(409, 'NOT_PENDING', 'this step is not waiting for confirmation');
        }
        step.status = 'cancelled';
      } else {
        if (step.status !== 'done' || step.changes.length === 0) {
          return errorResponse(409, 'NOT_UNDOABLE', '该步骤没有可撤销的版本');
        }
        step.status = 'undone';
      }
      step.undoable = step.status === 'done' && step.changes.length > 0;
      return jsonResponse({
        step,
        changed: decision === 'cancel' ? [] : step.affected,
      });
    }

    return options.fallback
      ? options.fallback(request)
      : errorResponse(404, 'NOT_FOUND', `unexpected ${method} ${path}`);
  });

  const emit = (event: 'text' | 'step' | 'state_changed' | 'error', data: object): void => {
    if (!live) {
      throw new Error('没有打开的消息流：先发一条消息');
    }
    const current = live;
    current.seq += 1;
    const payload = { seq: current.seq, message_id: current.turn.id, ...data };
    current.turn.events.push(payload as CodeEvent);
    if (event === 'step' && 'step' in data) {
      const step = (data as { step: CodeStep }).step;
      const index = current.turn.steps.findIndex((item) => item.id === step.id);
      if (index === -1) {
        current.turn.steps.push(step);
      } else {
        current.turn.steps[index] = step;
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
    act(() => {
      current.stream.push(
        sseFrame('done', { seq: current.seq + 1, message_id: current.turn.id, status }),
      );
      current.stream.close();
    });
  };

  return { stub, turns, emit, finish };
}
