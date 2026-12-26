import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { api } from '@/app/api';
import { queryKeys } from '@/app/queries';
import type { GenerateInput, SaveQueryInput } from '@/lib/api';

/**
 * SQL 工作区的查询键都挂在 ['queries'] 之下：Genie Code 改动查询资源后按这个前缀失效，
 * 已保存的查询、历史与草稿一起重新拉取。
 */
export const sqlKeys = {
  history: ['queries', 'history'] as const,
  draft: ['queries', 'draft'] as const,
};

export function useHistoryQuery() {
  return useQuery({
    queryKey: sqlKeys.history,
    queryFn: ({ signal }) => api.queries.listHistory(undefined, { signal }),
  });
}

export function useDraftQuery() {
  return useQuery({
    queryKey: sqlKeys.draft,
    queryFn: ({ signal }) => api.queries.getDraft({ signal }),
  });
}

/** 执行查询；成功、被拒绝与失败都会留下历史，所以每次尝试结束后都刷新历史。 */
export function useExecuteQuery() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (sql: string) => api.queries.execute(sql),
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: sqlKeys.history });
    },
  });
}

export function useGenerateSql() {
  return useMutation({
    mutationFn: (input: GenerateInput) => api.queries.generate(input),
  });
}

export function useClearHistory() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => api.queries.clearHistory(),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: sqlKeys.history });
    },
  });
}

export function useCreateQuery() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: SaveQueryInput) => api.queries.createQuery(input),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.queries });
    },
  });
}

export interface UpdateQueryInput extends SaveQueryInput {
  id: string;
}

export function useUpdateQuery() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, ...input }: UpdateQueryInput) => api.queries.updateQuery(id, input),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.queries });
    },
  });
}

export function useDeleteQuery() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api.queries.deleteQuery(id),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.queries });
    },
  });
}
