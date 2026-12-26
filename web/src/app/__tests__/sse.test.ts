import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { openGenieStream } from '../sse';

function doneResponse(): Response {
  const stream = new ReadableStream<Uint8Array>({
    start(controller) {
      controller.enqueue(new TextEncoder().encode('event: done\ndata: {}\n\n'));
      controller.close();
    },
  });
  return new Response(stream, { status: 200, headers: { 'content-type': 'text/event-stream' } });
}

describe('openGenieStream', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('拼上 API 基路径并带上当前身份', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () => doneResponse());
    const stream = openGenieStream('/agents/sales/agent-mode', {
      method: 'POST',
      body: { question: '上个月销售额' },
      fetchImpl,
    });

    for await (const _event of stream.events) {
      // 读完
    }

    const [url, init] = fetchImpl.mock.calls[0];
    expect(url).toBe('/api/v1/agents/sales/agent-mode');
    expect(new Headers(init?.headers).get('X-User-Id')).toBe('alice');
  });

  it('每次打开流都读取当前身份', async () => {
    const fetchImpl = vi.fn<typeof fetch>(async () => doneResponse());
    useIdentityStore.setState({ userId: 'dave' });

    const stream = openGenieStream('/chat/sessions/1/messages', { fetchImpl });
    for await (const _event of stream.events) {
      // 读完
    }

    expect(new Headers(fetchImpl.mock.calls[0][1]?.headers).get('X-User-Id')).toBe('dave');
  });
});
