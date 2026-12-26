import { ApiError } from '../api/errors';
import type {
  ChatAgentEvent,
  ChatDelegationFailedEvent,
  ChatErrorEvent,
  ChatSqlCallEvent,
  ChatSqlResultEvent,
  ChatTextEvent,
  CodeStep,
  ResourceRef,
} from '../api/types';

/**
 * 类型化 SSE 客户端：原生 fetch + ReadableStream。
 *
 * - 按事件名解析 JSON；事件带序号（data.seq 优先，其次 id: 行）。
 * - 心跳：注释行（`: ...`）与 `event: heartbeat` 只算心跳，不产生事件；
 *   超过 heartbeatTimeoutMs 没有收到任何数据就判定连接断开。
 * - 断开：网络失败、流中途出错抛 `disconnected`；流在没有 done 事件时结束抛 `incomplete`。
 *   断线不自动续写，由调用方提示重试。
 * - 取消：`cancel()` 或调用方的 AbortSignal 中止后，迭代正常结束，不抛错。
 */

export const SSE_EVENT_NAMES = [
  // 问数（/chat/sessions/{id}/messages）
  'text',
  'agent',
  'delegation_failed',
  'sql_call',
  'sql_result',
  // Genie Code（/code/messages）
  'step',
  'state_changed',
  // 两条流共有
  'error',
  'done',
] as const;

export type SseEventName = (typeof SSE_EVENT_NAMES)[number];

/**
 * 事件负载按后端契约给出。问数与 Genie Code 的 `text`、`error`、`done`
 * 字段相同（都带 `seq` 与 `message_id`），问数的其余事件见 ChatEvent。
 */
export interface SseEventPayloads {
  text: Pick<ChatTextEvent, 'text' | 'seq' | 'message_id'>;
  agent: Omit<ChatAgentEvent, 'type'>;
  delegation_failed: Omit<ChatDelegationFailedEvent, 'type'>;
  sql_call: Omit<ChatSqlCallEvent, 'type'>;
  sql_result: Omit<ChatSqlResultEvent, 'type'>;
  step: { seq: number; message_id: string; step: CodeStep };
  state_changed: { seq: number; message_id: string; resources: ResourceRef[] };
  error: Pick<ChatErrorEvent, 'message' | 'seq' | 'message_id'>;
  done: { seq?: number; message_id?: string; status?: string };
}

export interface SseEvent<T = unknown> {
  event: string;
  data: T;
  /** 事件序号；服务端没给时为 null。 */
  seq: number | null;
}

export function isSseEvent<K extends SseEventName>(
  event: SseEvent,
  name: K,
): event is SseEvent<SseEventPayloads[K]> & { event: K } {
  return event.event === name;
}

export type SseErrorCode =
  'disconnected' | 'heartbeat_timeout' | 'incomplete' | 'invalid_json' | 'no_body';

export class SseError extends Error {
  readonly code: SseErrorCode;

  constructor(code: SseErrorCode, message: string, options?: { cause?: unknown }) {
    super(message, options);
    this.name = 'SseError';
    this.code = code;
  }
}

export interface SeqGap {
  expected: number;
  received: number;
}

export interface SseStreamOptions {
  method?: 'GET' | 'POST';
  /** JSON 序列化后的请求体。 */
  body?: unknown;
  headers?: HeadersInit;
  /** 调用方的取消信号；中止后迭代正常结束。 */
  signal?: AbortSignal;
  fetchImpl?: typeof fetch;
  /** 提供时写入 X-User-Id。 */
  getUserId?: () => string;
  /** 多久没有收到任何数据就判定连接断开，默认 30 秒。 */
  heartbeatTimeoutMs?: number;
  /** 流结束前是否必须收到 done 事件，默认 true。 */
  expectDone?: boolean;
  onOpen?: (response: Response) => void;
  onHeartbeat?: () => void;
  onSeqGap?: (gap: SeqGap) => void;
}

export interface SseStream {
  events: AsyncGenerator<SseEvent, void, undefined>;
  /** 中止请求并让迭代正常结束。 */
  cancel: () => void;
  /** 已收到的最后一个事件序号。 */
  readonly lastSeq: number | null;
}

export const DEFAULT_HEARTBEAT_TIMEOUT_MS = 30_000;

const DONE_EVENT = 'done';
const HEARTBEAT_EVENT = 'heartbeat';

interface ParsedBlock {
  event: string;
  data: string | null;
  id: string | null;
  heartbeat: boolean;
}

/** 解析一个事件块；只有注释行的块算心跳。 */
function parseBlock(block: string): ParsedBlock {
  let event: string | null = null;
  let id: string | null = null;
  const data: string[] = [];
  let heartbeat = true;

  for (const line of block.split('\n')) {
    if (line === '') {
      continue;
    }
    if (line.startsWith(':')) {
      continue;
    }
    heartbeat = false;
    const colon = line.indexOf(':');
    const field = colon === -1 ? line : line.slice(0, colon);
    let value = colon === -1 ? '' : line.slice(colon + 1);
    if (value.startsWith(' ')) {
      value = value.slice(1);
    }
    if (field === 'event') {
      event = value;
    } else if (field === 'data') {
      data.push(value);
    } else if (field === 'id') {
      id = value;
    }
  }

  return {
    event: event ?? 'message',
    data: data.length > 0 ? data.join('\n') : null,
    id,
    heartbeat,
  };
}

function toSeq(value: unknown): number | null {
  if (typeof value === 'number' && Number.isFinite(value)) {
    return value;
  }
  if (typeof value === 'string' && /^\d+$/.test(value)) {
    return Number(value);
  }
  return null;
}

export function openSseStream(url: string, options: SseStreamOptions = {}): SseStream {
  const controller = new AbortController();
  const heartbeatTimeoutMs = options.heartbeatTimeoutMs ?? DEFAULT_HEARTBEAT_TIMEOUT_MS;
  const expectDone = options.expectDone ?? true;
  const doFetch: typeof fetch =
    options.fetchImpl ?? ((input, init) => globalThis.fetch(input, init));

  let cancelled = false;
  let lastSeq: number | null = null;
  let settleOnCancel: (() => void) | undefined;
  // 取消时让挂起的读取立即结束，不依赖底层流是否响应 abort。
  const cancelledRead = new Promise<{ done: true; value: undefined }>((resolve) => {
    settleOnCancel = () => resolve({ done: true, value: undefined });
  });

  const cancel = (): void => {
    if (cancelled) {
      return;
    }
    cancelled = true;
    settleOnCancel?.();
    controller.abort();
  };

  if (options.signal) {
    if (options.signal.aborted) {
      cancelled = true;
    } else {
      options.signal.addEventListener('abort', cancel, { once: true });
    }
  }

  async function* events(): AsyncGenerator<SseEvent, void, undefined> {
    if (cancelled) {
      return;
    }

    const headers = new Headers({ Accept: 'text/event-stream' });
    if (options.getUserId) {
      headers.set('X-User-Id', options.getUserId());
    }
    if (options.body !== undefined) {
      headers.set('Content-Type', 'application/json');
    }
    for (const [key, value] of new Headers(options.headers)) {
      headers.set(key, value);
    }

    let response: Response;
    try {
      response = await doFetch(url, {
        method: options.method ?? 'GET',
        headers,
        body: options.body === undefined ? undefined : JSON.stringify(options.body),
        signal: controller.signal,
      });
    } catch (cause) {
      if (cancelled) {
        return;
      }
      throw new SseError('disconnected', '连接失败', { cause });
    }

    if (!response.ok) {
      throw await ApiError.fromResponse(response);
    }
    if (!response.body) {
      throw new SseError('no_body', '响应没有可读的事件流');
    }
    options.onOpen?.(response);

    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = '';
    let sawDone = false;
    let timedOut = false;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const clearWatchdog = (): void => {
      if (timer !== undefined) {
        clearTimeout(timer);
        timer = undefined;
      }
    };
    const nextTimeout = (): Promise<never> => {
      const timeout = new Promise<never>((_resolve, reject) => {
        timer = setTimeout(() => {
          timedOut = true;
          reject(
            new SseError('heartbeat_timeout', `超过 ${heartbeatTimeoutMs}ms 没有收到事件或心跳`),
          );
        }, heartbeatTimeoutMs);
      });
      // 读取先完成时这个 promise 会被丢弃，吞掉它的拒绝以免出现未处理拒绝。
      void timeout.catch(() => {});
      return timeout;
    };
    const readChunk = (): Promise<ReadableStreamReadResult<Uint8Array>> => {
      const read = reader.read();
      // 超时或取消后这次读取会被中止；race 已经结束，没人接它的拒绝。
      void read.catch(() => {});
      return Promise.race([read, nextTimeout(), cancelledRead]).finally(clearWatchdog);
    };

    const handleBlock = (block: string): SseEvent | null => {
      const parsed = parseBlock(block);
      if (parsed.heartbeat || parsed.event === HEARTBEAT_EVENT) {
        options.onHeartbeat?.();
        return null;
      }

      let data: unknown = null;
      if (parsed.data !== null && parsed.data !== '') {
        try {
          data = JSON.parse(parsed.data);
        } catch (cause) {
          throw new SseError('invalid_json', `事件 ${parsed.event} 的 data 不是合法 JSON`, {
            cause,
          });
        }
      }

      const seq =
        data && typeof data === 'object' && 'seq' in data
          ? toSeq((data as { seq: unknown }).seq)
          : toSeq(parsed.id);
      if (seq !== null) {
        if (lastSeq !== null && seq !== lastSeq + 1) {
          options.onSeqGap?.({ expected: lastSeq + 1, received: seq });
        }
        lastSeq = seq;
      }

      return { event: parsed.event, data, seq };
    };

    try {
      while (!sawDone) {
        const { done, value } = await readChunk();
        if (done) {
          break;
        }
        buffer += decoder.decode(value, { stream: true }).replaceAll('\r\n', '\n');

        let separator = buffer.indexOf('\n\n');
        while (separator !== -1) {
          const block = buffer.slice(0, separator);
          buffer = buffer.slice(separator + 2);
          const event = handleBlock(block);
          if (event) {
            yield event;
            if (event.event === DONE_EVENT) {
              sawDone = true;
              break;
            }
          }
          separator = buffer.indexOf('\n\n');
        }
      }

      if (!sawDone && !cancelled && expectDone) {
        throw new SseError('incomplete', '连接在完成事件之前断开');
      }
    } catch (cause) {
      if (timedOut) {
        controller.abort();
        throw new SseError('heartbeat_timeout', `超过 ${heartbeatTimeoutMs}ms 没有收到事件或心跳`);
      }
      if (cancelled) {
        return;
      }
      if (cause instanceof SseError) {
        controller.abort();
        throw cause;
      }
      controller.abort();
      throw new SseError('disconnected', '连接中断', { cause });
    } finally {
      clearWatchdog();
      // 正常结束或出错后释放连接。
      void reader.cancel().catch(() => {});
    }
  }

  return {
    events: events(),
    cancel,
    get lastSeq() {
      return lastSeq;
    },
  };
}
