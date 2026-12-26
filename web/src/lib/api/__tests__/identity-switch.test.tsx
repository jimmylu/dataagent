import { createMemoryHistory } from '@tanstack/react-router';
import { act, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { AppProviders } from '@/app/providers';
import { queryKeys, useAgentsQuery } from '@/app/queries';
import { createAppRouter } from '@/app/router';
import { openGenieStream } from '@/app/sse';
import { useIdentityStore } from '@/app/state/identity';
import type { AgentSummary } from '@/lib/api/types';
import { controlledSse, sseFrame } from '@/test/api-stub';
import { createTestQueryClient } from '@/test/utils';

const AGENTS: Record<string, AgentSummary[]> = {
  alice: [{ id: 'sales-all', name: '销售总览', description: 'alice 可见' }],
  bob: [{ id: 'sales-east', name: '华东销售', description: 'bob 可见' }],
};

/** 记录每次渲染显示的内容，用来断言切换身份后不再出现旧身份的数据。 */
const renderLog: string[] = [];

function Probe() {
  const { data, isPending } = useAgentsQuery();
  const text = isPending ? 'loading' : (data ?? []).map((agent) => agent.id).join(',');
  renderLog.push(text);
  return <div data-testid="probe">{text}</div>;
}

function renderProbe() {
  const queryClient = createTestQueryClient();
  const router = createAppRouter(createMemoryHistory({ initialEntries: ['/chat'] }));
  render(
    <AppProviders queryClient={queryClient} router={router}>
      <Probe />
    </AppProviders>,
  );
  return { queryClient };
}

function fetchMock(): typeof fetch {
  return vi.fn<typeof fetch>(async (_input, init) => {
    const userId = new Headers(init?.headers).get('X-User-Id') ?? '';
    return new Response(JSON.stringify(AGENTS[userId] ?? []), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    });
  });
}

describe('切换身份', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
    renderLog.length = 0;
    vi.stubGlobal('fetch', fetchMock());
  });

  it('首次打开未选择身份时以 alice 运行', async () => {
    renderProbe();

    expect(useIdentityStore.getState().userId).toBe('alice');
    await waitFor(() => expect(screen.getByTestId('probe')).toHaveTextContent('sales-all'));
    expect(new Headers(vi.mocked(fetch).mock.calls[0][1]?.headers).get('X-User-Id')).toBe('alice');
  });

  it('切换后按新身份重新拉取，不残留上一身份的数据', async () => {
    const { queryClient } = renderProbe();
    await waitFor(() => expect(screen.getByTestId('probe')).toHaveTextContent('sales-all'));
    const mark = renderLog.length;
    const callsBefore = vi.mocked(fetch).mock.calls.length;

    act(() => {
      useIdentityStore.getState().setUserId('bob');
    });

    // 缓存立即清空；此后界面的任何一次渲染都不再显示上一身份的数据。
    expect(queryClient.getQueryData(queryKeys.agents)).toBeUndefined();
    await waitFor(() => expect(screen.getByTestId('probe')).toHaveTextContent('sales-east'));
    expect(renderLog.slice(mark)).not.toContain('sales-all');

    // 切换之后发出的请求全部带新身份。
    const identitiesAfter = vi
      .mocked(fetch)
      .mock.calls.slice(callsBefore)
      .map(([, init]) => new Headers(init?.headers).get('X-User-Id'));
    expect(identitiesAfter.length).toBeGreaterThan(0);
    expect(new Set(identitiesAfter)).toEqual(new Set(['bob']));
  });

  it('上一身份的请求晚到也不会写回缓存', async () => {
    let releaseAlice: (() => void) | undefined;
    const gate = new Promise<void>((resolve) => {
      releaseAlice = resolve;
    });
    vi.stubGlobal(
      'fetch',
      vi.fn<typeof fetch>(async (_input, init) => {
        const userId = new Headers(init?.headers).get('X-User-Id') ?? '';
        if (userId === 'alice') {
          await gate;
        }
        return new Response(JSON.stringify(AGENTS[userId] ?? []), {
          status: 200,
          headers: { 'content-type': 'application/json' },
        });
      }),
    );

    renderProbe();
    await waitFor(() => expect(vi.mocked(fetch).mock.calls.length).toBeGreaterThan(0));

    act(() => {
      useIdentityStore.getState().setUserId('bob');
    });
    await waitFor(() => expect(screen.getByTestId('probe')).toHaveTextContent('sales-east'));

    await act(async () => {
      releaseAlice?.();
      await gate;
    });

    await waitFor(() => expect(screen.getByTestId('probe')).toHaveTextContent('sales-east'));
    expect(screen.getByTestId('probe')).not.toHaveTextContent('sales-all');
  });

  it('切换身份：进行中的流被中止，不再产出后续事件', async () => {
    const sse = controlledSse();
    vi.stubGlobal(
      'fetch',
      vi.fn<typeof fetch>(async () => sse.response),
    );
    const received: string[] = [];
    const stream = openGenieStream('/chat/sessions/s1/messages', {
      method: 'POST',
      body: { question: '按地区统计客户数' },
    });
    const reading = (async () => {
      for await (const event of stream.events) {
        received.push(event.event);
      }
    })();

    sse.push(sseFrame('text', { seq: 1, message_id: 'm1', text: '第一段' }));
    await waitFor(() => expect(received).toEqual(['text']));

    act(() => {
      useIdentityStore.getState().setUserId('bob');
    });
    sse.push(sseFrame('text', { seq: 2, message_id: 'm1', text: '第二段' }));
    sse.push(sseFrame('done', { seq: 3, message_id: 'm1', status: 'completed' }));
    sse.close();

    await reading;
    expect(received).toEqual(['text']);
  });

  it('不在缓存里的查询也会被清掉', async () => {
    const { queryClient } = renderProbe();
    await waitFor(() => expect(screen.getByTestId('probe')).toHaveTextContent('sales-all'));
    queryClient.setQueryData(['unrelated'], { secret: 'alice-only' });

    act(() => {
      useIdentityStore.getState().setUserId('bob');
    });

    expect(queryClient.getQueryData(['unrelated'])).toBeUndefined();
  });
});
