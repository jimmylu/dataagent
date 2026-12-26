import { vi } from 'vitest';

/**
 * 单测用的 fetch / SSE 桩。桩只替换网络层：请求的路径、方法、请求体与身份照实记录，
 * 响应的数据形状按后端契约给出，被测逻辑（解析、渲染、状态）不被打桩。
 */

export interface RecordedRequest {
  method: string;
  url: string;
  path: string;
  search: URLSearchParams;
  body: unknown;
  userId: string | null;
  /** 请求是否要求在页面离开后继续发出（`keepalive`）。 */
  keepalive: boolean;
  /** 桩处理器返回的响应状态码；处理器抛错时为空。 */
  responseStatus?: number;
}

export type FetchHandler = (request: RecordedRequest) => Response | Promise<Response>;

export function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

/** 后端统一错误体。 */
export function errorResponse(
  status: number,
  code: string,
  message: string,
  details: unknown = null,
): Response {
  return jsonResponse({ error: { code, message, details } }, status);
}

/** 一个 SSE 事件块；后端给带序号的事件同时写 `id:` 行。 */
export function sseFrame(event: string, data: unknown, id?: number): string {
  const head = id === undefined ? '' : `id: ${id}\n`;
  return `${head}event: ${event}\ndata: ${JSON.stringify(data)}\n\n`;
}

export function sseResponse(chunks: readonly string[]): Response {
  const stream = new ReadableStream<Uint8Array>({
    start(controller) {
      for (const chunk of chunks) {
        controller.enqueue(new TextEncoder().encode(chunk));
      }
      controller.close();
    },
  });
  return new Response(stream, { status: 200, headers: { 'content-type': 'text/event-stream' } });
}

export interface ControlledSse {
  response: Response;
  /** 推一段数据；连接已关闭时静默忽略。 */
  push: (chunk: string) => void;
  close: () => void;
}

/** 可手动推进的 SSE 响应，用来断言生成过程中的增量显示与停止。 */
export function controlledSse(): ControlledSse {
  let controller: ReadableStreamDefaultController<Uint8Array> | undefined;
  let closed = false;
  const stream = new ReadableStream<Uint8Array>({
    start(streamController) {
      controller = streamController;
    },
  });
  return {
    response: new Response(stream, {
      status: 200,
      headers: { 'content-type': 'text/event-stream' },
    }),
    push: (chunk) => {
      if (!closed) {
        controller?.enqueue(new TextEncoder().encode(chunk));
      }
    },
    close: () => {
      if (!closed) {
        closed = true;
        controller?.close();
      }
    },
  };
}

export interface FetchStub {
  requests: RecordedRequest[];
  /** 满足条件的请求（按出现顺序）。 */
  find: (predicate: (request: RecordedRequest) => boolean) => RecordedRequest | undefined;
  count: (predicate: (request: RecordedRequest) => boolean) => number;
}

/** 安装全局 fetch 桩；未命中的请求返回 404，便于发现写错的路径。 */
export function installFetch(handler: FetchHandler): FetchStub {
  const requests: RecordedRequest[] = [];
  const fetchImpl = vi.fn<typeof fetch>(async (input, init) => {
    const url = typeof input === 'string' ? input : input.toString();
    const [path, search = ''] = url.split('?');
    const raw = init?.body;
    const request: RecordedRequest = {
      method: init?.method ?? 'GET',
      url,
      path,
      search: new URLSearchParams(search),
      body: typeof raw === 'string' && raw.length > 0 ? JSON.parse(raw) : undefined,
      userId: new Headers(init?.headers).get('X-User-Id'),
      keepalive: init?.keepalive === true,
    };
    requests.push(request);
    const response = await handler(request);
    request.responseStatus = response.status;
    return response;
  });
  vi.stubGlobal('fetch', fetchImpl);
  return {
    requests,
    find: (predicate) => requests.find(predicate),
    count: (predicate) => requests.filter(predicate).length,
  };
}
