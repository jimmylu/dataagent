import { QueryClient } from '@tanstack/react-query';
import { ApiError } from '@/lib/api';

export function createAppQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 30_000,
        refetchOnWindowFocus: false,
        // 4xx 是确定性的失败（身份无效、无权、参数错误），重试没有意义。
        retry: (failureCount, error) => !(error instanceof ApiError) && failureCount < 1,
      },
    },
  });
}
