import { QueryClientProvider } from '@tanstack/react-query';
import { act, renderHook } from '@testing-library/react';
import { createElement, type ReactNode } from 'react';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type { DashboardData } from '@/lib/api';
import { createTestQueryClient } from '@/test/utils';
import { dashboardKeys, useRetryWidget } from '../queries';
import { dashboardsBackend } from './backend';
import { overview, overviewRunner } from './fixtures';

let queryClient: ReturnType<typeof createTestQueryClient>;

function Wrapper({ children }: { children: ReactNode }) {
  return createElement(QueryClientProvider, { client: queryClient }, children);
}

function gate(): { wait: () => Promise<void>; release: () => void } {
  let release!: () => void;
  const opened = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { wait: () => opened, release };
}

describe('仪表盘：组件级重试', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('切换身份时在途的重试结果不会写进新身份的数据里', async () => {
    const hold = gate();
    dashboardsBackend({
      dashboards: [overview()],
      run: overviewRunner,
      waitForWidgetData: () => hold.wait(),
    });
    queryClient = createTestQueryClient();
    // 切换身份后缓存里是 bob 的取数结果：这一项仍然失败。
    const forBob: DashboardData = {
      dashboard_id: 'overview',
      user_id: 'bob',
      filters: {},
      widgets: [
        {
          id: 'w-bar',
          status: 'error',
          error: { code: 'FORBIDDEN', message: '无权访问表 sales.customers' },
        },
      ],
    };
    queryClient.setQueryData(dashboardKeys.data('overview', {}), forBob);
    const { result } = renderHook(() => useRetryWidget(), { wrapper: Wrapper });

    let pending!: Promise<unknown>;
    act(() => {
      pending = result.current.mutateAsync({
        dashboardId: 'overview',
        widgetId: 'w-bar',
        filters: {},
        userId: 'alice',
      });
    });
    // alice 的重试还在途中时切到 bob；之后才放行。
    act(() => {
      useIdentityStore.setState({ userId: 'bob' });
    });
    hold.release();
    await act(async () => {
      await pending;
    });

    expect(queryClient.getQueryData(dashboardKeys.data('overview', {}))).toEqual(forBob);
  });
});
