import { describe, expect, it, vi } from 'vitest';
import { ApiError } from '@/lib/api';
import { openSseStream, SseError, type SseEvent } from '../client';

const encoder = new TextEncoder();

interface ControlledStream {
  response: Response;
  push: (text: string) => void;
  close: () => void;
  fail: (error: unknown) => void;
}

/** 可手动推进的 SSE 响应流；signal 中止时让挂起的读取以 AbortError 失败。 */
function controlledResponse(signal?: AbortSignal | null): ControlledStream {
  let controller: ReadableStreamDefaultController<Uint8Array> | undefined;
  const stream = new ReadableStream<Uint8Array>({
    start(streamController) {
      controller = streamController;
      signal?.addEventListener('abort', () => {
        try {
          controller?.error(new DOMException('Aborted', 'AbortError'));
        } catch {
          // 流已结束
        }
      });
    },
  });
  return {
    response: new Response(stream, {
      status: 200,
      headers: { 'content-type': 'text/event-stream' },
    }),
    push: (text) => controller?.enqueue(encoder.encode(text)),
    close: () => controller?.close(),
    fail: (error) => controller?.error(error),
  };
}

function staticResponse(chunks: string[]): Response {
  const stream = new ReadableStream<Uint8Array>({
    start(controller) {
      for (const chunk of chunks) {
        controller.enqueue(encoder.encode(chunk));
      }
      controller.close();
    },
  });
  return new Response(stream, { status: 200, headers: { 'content-type': 'text/event-stream' } });
}

async function collect(stream: ReturnType<typeof openSseStream>): Promise<SseEvent[]> {
  const events: SseEvent[] = [];
  for await (const event of stream.events) {
    events.push(event);
  }
  return events;
}

function open(chunks: string[], options: Parameters<typeof openSseStream>[1] = {}) {
  return openSseStream('/api/v1/chat', {
    fetchImpl: async () => staticResponse(chunks),
    ...options,
  });
}

describe('SSE 客户端：事件解析', () => {
  it('按事件名解析 JSON，事件带序号', async () => {
    const events = await collect(
      open([
        'event: text\ndata: {"text":"你好","seq":1}\n\n',
        'event: step\ndata: {"name":"run_sql","status":"started","seq":2}\n\n',
        'event: state_changed\ndata: {"resourceType":"dashboard","resourceId":"d1","seq":3}\n\n',
        'event: done\ndata: {"seq":4}\n\n',
      ]),
    );

    expect(events).toEqual([
      { event: 'text', data: { text: '你好', seq: 1 }, seq: 1 },
      { event: 'step', data: { name: 'run_sql', status: 'started', seq: 2 }, seq: 2 },
      {
        event: 'state_changed',
        data: { resourceType: 'dashboard', resourceId: 'd1', seq: 3 },
        seq: 3,
      },
      { event: 'done', data: { seq: 4 }, seq: 4 },
    ]);
  });

  it('事件被拆在多个分片里也能解析', async () => {
    const events = await collect(
      open([
        'event: te',
        'xt\ndata: {"text":"你',
        '好","seq":1}\n\nevent: do',
        'ne\ndata: {"seq":2}\n\n',
      ]),
    );

    expect(events.map((event) => event.event)).toEqual(['text', 'done']);
    expect(events[0].data).toEqual({ text: '你好', seq: 1 });
  });

  it('多行 data 以换行拼接后解析', async () => {
    const events = await collect(
      open([
        'event: text\ndata: {\ndata:   "text": "hi",\ndata:   "seq": 1\ndata: }\n\n',
        'event: done\ndata: {}\n\n',
      ]),
    );

    expect(events[0].data).toEqual({ text: 'hi', seq: 1 });
  });

  it('没有 event 字段时按 message 处理，data 为空时不解析 JSON', async () => {
    const events = await collect(open(['data: {"seq":1}\n\n', 'event: done\n\n']));

    expect(events[0]).toEqual({ event: 'message', data: { seq: 1 }, seq: 1 });
    expect(events[1]).toEqual({ event: 'done', data: null, seq: null });
  });

  it('CRLF 换行也能解析', async () => {
    const events = await collect(
      open([
        'event: text\r\ndata: {"text":"x","seq":1}\r\n\r\n',
        'event: done\r\ndata: {}\r\n\r\n',
      ]),
    );

    expect(events.map((event) => event.event)).toEqual(['text', 'done']);
  });

  it('data 里的 JSON 非法时抛出协议错误', async () => {
    const stream = open(['event: text\ndata: not-json\n\n']);

    await expect(collect(stream)).rejects.toMatchObject({
      name: 'SseError',
      code: 'invalid_json',
    });
  });

  it('done 之后的数据不再产生事件', async () => {
    const events = await collect(
      open(['event: done\ndata: {"seq":1}\n\n', 'event: text\ndata: {"text":"迟到","seq":2}\n\n']),
    );

    expect(events).toHaveLength(1);
    expect(events[0].event).toBe('done');
  });
});

describe('SSE 客户端：事件序号', () => {
  it('data.seq 优先；没有时取 id 行', async () => {
    const events = await collect(
      open([
        'id: 7\nevent: text\ndata: {"text":"a","seq":8}\n\n',
        'id: 9\nevent: text\ndata: {"text":"b"}\n\n',
        'event: done\ndata: {}\n\n',
      ]),
    );

    expect(events.map((event) => event.seq)).toEqual([8, 9, null]);
  });

  it('记录最后一个序号', async () => {
    const stream = open(['event: text\ndata: {"seq":1}\n\n', 'event: done\ndata: {"seq":2}\n\n']);

    await collect(stream);

    expect(stream.lastSeq).toBe(2);
  });

  it('序号跳号时回调，不跳号不回调', async () => {
    const onSeqGap = vi.fn();
    await collect(
      open(
        [
          'event: text\ndata: {"seq":5}\n\n',
          'event: text\ndata: {"seq":6}\n\n',
          'event: text\ndata: {"seq":9}\n\n',
          'event: done\ndata: {"seq":10}\n\n',
        ],
        { onSeqGap },
      ),
    );

    expect(onSeqGap).toHaveBeenCalledTimes(1);
    expect(onSeqGap).toHaveBeenCalledWith({ expected: 7, received: 9 });
  });
});

describe('SSE 客户端：心跳', () => {
  it('注释行与 heartbeat 事件只算心跳，不产生事件', async () => {
    const onHeartbeat = vi.fn();
    const events = await collect(
      open(
        [
          ': heartbeat\n\n',
          'event: heartbeat\ndata: {}\n\n',
          'event: text\ndata: {"text":"a","seq":1}\n\n',
          'event: done\ndata: {"seq":2}\n\n',
        ],
        { onHeartbeat },
      ),
    );

    expect(events.map((event) => event.event)).toEqual(['text', 'done']);
    expect(onHeartbeat).toHaveBeenCalledTimes(2);
  });

  it('超过心跳间隔没有任何数据就判定连接断开', async () => {
    vi.useFakeTimers();
    try {
      const controlled = controlledResponse();
      const stream = openSseStream('/api/v1/chat', {
        fetchImpl: async () => controlled.response,
        heartbeatTimeoutMs: 1000,
      });
      const consumed = collect(stream);
      // 先挂上断言，避免在定时器推进期间出现未处理的拒绝。
      const assertion = expect(consumed).rejects.toMatchObject({
        name: 'SseError',
        code: 'heartbeat_timeout',
      });

      await vi.advanceTimersByTimeAsync(1500);

      await assertion;
    } finally {
      vi.useRealTimers();
    }
  });

  it('收到数据会重置心跳计时', async () => {
    vi.useFakeTimers();
    try {
      const controlled = controlledResponse();
      const stream = openSseStream('/api/v1/chat', {
        fetchImpl: async () => controlled.response,
        heartbeatTimeoutMs: 1000,
      });
      const consumed = collect(stream);

      await vi.advanceTimersByTimeAsync(600);
      controlled.push('event: text\ndata: {"text":"a","seq":1}\n\n');
      await vi.advanceTimersByTimeAsync(0);
      await vi.advanceTimersByTimeAsync(600);
      controlled.push(': heartbeat\n\n');
      await vi.advanceTimersByTimeAsync(0);
      await vi.advanceTimersByTimeAsync(600);
      controlled.push('event: done\ndata: {"seq":2}\n\n');

      await expect(consumed).resolves.toHaveLength(2);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('SSE 客户端：断开与取消', () => {
  it('连接失败抛出断开错误', async () => {
    const stream = openSseStream('/api/v1/chat', {
      fetchImpl: async () => {
        throw new TypeError('Failed to fetch');
      },
    });

    await expect(collect(stream)).rejects.toMatchObject({
      name: 'SseError',
      code: 'disconnected',
    });
  });

  it('流中途出错抛出断开错误', async () => {
    const controlled = controlledResponse();
    const fetchImpl = vi.fn<typeof fetch>(async () => controlled.response);
    const stream = openSseStream('/api/v1/chat', { fetchImpl });
    const consumed = collect(stream);

    // 等请求发出、读取开始之后再让流失败。
    await vi.waitFor(() => expect(fetchImpl).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 0));
    controlled.fail(new TypeError('network lost'));

    await expect(consumed).rejects.toMatchObject({
      name: 'SseError',
      code: 'disconnected',
    });
  });

  it('流结束但没有 done 事件时抛出不完整错误', async () => {
    await expect(collect(open(['event: text\ndata: {"seq":1}\n\n']))).rejects.toMatchObject({
      name: 'SseError',
      code: 'incomplete',
    });
  });

  it('expectDone 为 false 时流结束即正常结束', async () => {
    const events = await collect(open(['event: text\ndata: {"seq":1}\n\n'], { expectDone: false }));

    expect(events).toHaveLength(1);
  });

  it('cancel() 中止请求，迭代正常结束且不再产生事件', async () => {
    const controlled = controlledResponse();
    const fetchImpl = vi.fn<typeof fetch>(async () => controlled.response);
    const stream = openSseStream('/api/v1/chat', { fetchImpl });
    const events: SseEvent[] = [];
    const consuming = (async () => {
      for await (const event of stream.events) {
        events.push(event);
        if (events.length === 1) {
          stream.cancel();
        }
      }
    })();

    await vi.waitFor(() => expect(fetchImpl).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 0));
    controlled.push('event: text\ndata: {"text":"a","seq":1}\n\n');

    // 取消后迭代正常结束，不抛错。
    await expect(consuming).resolves.toBeUndefined();
    expect(events).toHaveLength(1);
    const signal = fetchImpl.mock.calls[0][1]?.signal;
    expect(signal?.aborted).toBe(true);
  });

  it('调用方的 signal 中止同样让迭代正常结束', async () => {
    const controller = new AbortController();
    const controlled = controlledResponse(controller.signal);
    const fetchImpl = vi.fn<typeof fetch>(async () => controlled.response);
    const stream = openSseStream('/api/v1/chat', {
      fetchImpl,
      signal: controller.signal,
    });
    const events: SseEvent[] = [];
    const consuming = (async () => {
      for await (const event of stream.events) {
        events.push(event);
        controller.abort();
      }
    })();

    await vi.waitFor(() => expect(fetchImpl).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 0));
    controlled.push('event: text\ndata: {"text":"a","seq":1}\n\n');

    await expect(consuming).resolves.toBeUndefined();
    expect(events).toHaveLength(1);
  });

  it('开始之前就取消则不发请求', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () => staticResponse([]));
    const stream = openSseStream('/api/v1/chat', { fetchImpl });
    stream.cancel();

    await expect(collect(stream)).resolves.toEqual([]);
    expect(fetchImpl).not.toHaveBeenCalled();
  });

  it('非 2xx 响应按统一错误体抛出 ApiError', async () => {
    const stream = openSseStream('/api/v1/chat', {
      fetchImpl: async () =>
        new Response(JSON.stringify({ error: { code: 'FORBIDDEN', message: 'no access' } }), {
          status: 403,
          headers: { 'content-type': 'application/json' },
        }),
    });

    const error = await collect(stream).catch((cause: unknown) => cause);

    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 403, code: 'FORBIDDEN', message: 'no access' });
  });
});

describe('SSE 客户端：请求', () => {
  it('带身份头、JSON 体与 SSE 的 Accept', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () =>
      staticResponse(['event: done\ndata: {}\n\n']),
    );
    const stream = openSseStream('/api/v1/agents/sales/agent-mode', {
      method: 'POST',
      body: { question: '上个月销售额' },
      getUserId: () => 'bob',
      fetchImpl,
    });

    await collect(stream);

    const [url, init] = fetchImpl.mock.calls[0];
    expect(url).toBe('/api/v1/agents/sales/agent-mode');
    expect(init?.method).toBe('POST');
    expect(init?.body).toBe(JSON.stringify({ question: '上个月销售额' }));
    const headers = new Headers(init?.headers);
    expect(headers.get('X-User-Id')).toBe('bob');
    expect(headers.get('Accept')).toBe('text/event-stream');
    expect(headers.get('Content-Type')).toBe('application/json');
  });

  it('SseError 是 Error 的子类，带 code 与原因', () => {
    const cause = new TypeError('boom');
    const error = new SseError('disconnected', '连接中断', { cause });

    expect(error).toBeInstanceOf(Error);
    expect(error.message).toBe('连接中断');
    expect(error.cause).toBe(cause);
  });
});
