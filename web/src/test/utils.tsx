import { QueryClient } from '@tanstack/react-query';
import { createMemoryHistory } from '@tanstack/react-router';
import { type RenderResult, render } from '@testing-library/react';
import { AppProviders } from '@/app/providers';
import { type AppRouter, createAppRouter } from '@/app/router';

export function createTestQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: { retry: false, gcTime: 0, staleTime: 0 },
      mutations: { retry: false },
    },
  });
}

export interface RenderAppOptions {
  initialEntries?: string[];
  queryClient?: QueryClient;
}

export interface RenderAppResult extends RenderResult {
  router: AppRouter;
  queryClient: QueryClient;
}

/** 用内存历史渲染整个应用壳（路由 + 查询 + 身份）。 */
export function renderApp({
  initialEntries = ['/'],
  queryClient = createTestQueryClient(),
}: RenderAppOptions = {}): RenderAppResult {
  const router = createAppRouter(createMemoryHistory({ initialEntries }));
  const result = render(<AppProviders queryClient={queryClient} router={router} />);
  return { ...result, router, queryClient };
}
