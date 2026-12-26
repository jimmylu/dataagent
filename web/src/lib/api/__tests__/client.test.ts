import { describe, expect, it, vi } from 'vitest';
import { createApiClient } from '../client';
import { ApiError, isIdentityError } from '../errors';

function jsonResponse(body: unknown, init: ResponseInit = {}): Response {
  return new Response(JSON.stringify(body), {
    status: 200,
    headers: { 'content-type': 'application/json' },
    ...init,
  });
}

function createClient(fetchImpl: typeof fetch, getUserId: () => string = () => 'alice') {
  return createApiClient({ baseUrl: '/api/v1', getUserId, fetchImpl });
}

describe('API 客户端：身份请求头', () => {
  it('每个请求都带 X-User-Id 与 Accept', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () => jsonResponse([]));
    const client = createClient(fetchImpl, () => 'bob');

    await client.get('/agents');

    const [url, init] = fetchImpl.mock.calls[0];
    expect(url).toBe('/api/v1/agents');
    expect(init?.method).toBe('GET');
    const headers = new Headers(init?.headers);
    expect(headers.get('X-User-Id')).toBe('bob');
    expect(headers.get('Accept')).toBe('application/json');
    expect(init?.body).toBeUndefined();
  });

  it('每次请求都读取当前身份，切换后立即生效', async () => {
    let userId = 'alice';
    const fetchImpl = vi.fn<typeof fetch>(async () => jsonResponse([]));
    const client = createClient(fetchImpl, () => userId);

    await client.get('/agents');
    userId = 'carol';
    await client.get('/agents');

    expect(new Headers(fetchImpl.mock.calls[0][1]?.headers).get('X-User-Id')).toBe('alice');
    expect(new Headers(fetchImpl.mock.calls[1][1]?.headers).get('X-User-Id')).toBe('carol');
  });

  it('调用方显式给出的请求头可以覆盖默认值', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () => jsonResponse([]));
    const client = createClient(fetchImpl);

    await client.get('/agents', { headers: { Accept: 'text/plain' } });

    expect(new Headers(fetchImpl.mock.calls[0][1]?.headers).get('Accept')).toBe('text/plain');
  });
});

describe('API 客户端：请求构造', () => {
  it('POST 序列化 JSON 体并带 Content-Type', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () => jsonResponse({ ok: true }));
    const client = createClient(fetchImpl);

    await client.post('/one/ask', { question: '上个月销售额' });

    const [url, init] = fetchImpl.mock.calls[0];
    expect(url).toBe('/api/v1/one/ask');
    expect(init?.method).toBe('POST');
    expect(init?.body).toBe(JSON.stringify({ question: '上个月销售额' }));
    expect(new Headers(init?.headers).get('Content-Type')).toBe('application/json');
  });

  it('查询参数拼接到地址上，undefined 的参数被忽略', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () => jsonResponse([]));
    const client = createClient(fetchImpl);

    await client.get('/audit', { query: { actor: 'alice', limit: 50, cursor: undefined } });

    expect(fetchImpl.mock.calls[0][0]).toBe('/api/v1/audit?actor=alice&limit=50');
  });

  it('把取消信号透传给 fetch', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () => jsonResponse([]));
    const client = createClient(fetchImpl);
    const controller = new AbortController();

    await client.get('/agents', { signal: controller.signal });

    expect(fetchImpl.mock.calls[0][1]?.signal).toBe(controller.signal);
  });
});

describe('API 客户端：响应解析', () => {
  it('解析 JSON 响应', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () =>
      jsonResponse([{ id: 'sales', name: '销售', description: '销售数据' }]),
    );
    const client = createClient(fetchImpl);

    await expect(client.get('/agents')).resolves.toEqual([
      { id: 'sales', name: '销售', description: '销售数据' },
    ]);
  });

  it('204 与空响应体返回 undefined', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () => new Response(null, { status: 204 }));
    const client = createClient(fetchImpl);

    await expect(client.delete('/chat/sessions/1')).resolves.toBeUndefined();
  });
});

describe('API 客户端：错误体解析', () => {
  it('统一错误体解析为 ApiError，保留 code、message 与 details', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () =>
      jsonResponse(
        {
          error: { code: 'FORBIDDEN', message: '无权访问该表', details: { table: 'sales.orders' } },
        },
        { status: 403 },
      ),
    );
    const client = createClient(fetchImpl);

    const error = await client.get('/catalog/tables').catch((cause: unknown) => cause);

    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({
      status: 403,
      code: 'FORBIDDEN',
      message: '无权访问该表',
      details: { table: 'sales.orders' },
    });
  });

  it('错误体不是统一形状时回退为 HTTP_<status>', async () => {
    const fetchImpl = vi.fn<typeof fetch>(
      async () => new Response('boom', { status: 500, statusText: 'Internal Server Error' }),
    );
    const client = createClient(fetchImpl);

    const error = await client.get('/agents').catch((cause: unknown) => cause);

    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 500, code: 'HTTP_500' });
    expect((error as ApiError).message).toContain('500');
  });

  it('401 标记为身份无效', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () =>
      jsonResponse({ error: { code: 'UNKNOWN_USER', message: 'unknown user' } }, { status: 401 }),
    );
    const client = createClient(fetchImpl);

    const error = await client.get('/agents').catch((cause: unknown) => cause);

    expect(isIdentityError(error)).toBe(true);
    expect(isIdentityError(new ApiError(403, 'FORBIDDEN', 'no access'))).toBe(false);
    expect(isIdentityError(new TypeError('network'))).toBe(false);
  });

  it('网络失败原样抛出，不包装成 ApiError', async () => {
    const failure = new TypeError('Failed to fetch');
    const fetchImpl = vi.fn<typeof fetch>(async () => {
      throw failure;
    });
    const client = createClient(fetchImpl);

    await expect(client.get('/agents')).rejects.toBe(failure);
  });
});
