import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { api } from '@/app/api';
import { useTablesQuery } from '@/app/queries';

/**
 * 目录的查询键都挂在 ['catalog', 'tables'] 之下：Genie Code 改动表资源后按这个前缀失效，
 * 列表、详情与样例一起重新拉取。
 */
export const catalogKeys = {
  search: (term: string) => ['catalog', 'tables', 'search', term] as const,
  detail: (name: string) => ['catalog', 'tables', 'detail', name] as const,
  completion: () => ['catalog', 'tables', 'completion'] as const,
  sample: (name: string) => ['catalog', 'tables', 'sample', name] as const,
};

/**
 * 表列表：有检索词时按词向后端检索（表名、列名、注释），没有时用全量列表，
 * 全量列表与命令面板共用同一份缓存。检索期间保留上一份结果，列表不闪。
 */
export function useTableSearchQuery(term: string) {
  const all = useTablesQuery();
  const needle = term.trim();
  const search = useQuery({
    queryKey: catalogKeys.search(needle),
    queryFn: ({ signal }) => api.catalog.listTables(needle, { signal }),
    enabled: needle.length > 0,
    placeholderData: keepPreviousData,
  });
  return needle.length > 0 ? search : all;
}

/** 补全候选：当前身份可访问的全部表及其列名，一次取全。 */
export function useCompletionQuery() {
  return useQuery({
    queryKey: catalogKeys.completion(),
    queryFn: ({ signal }) => api.catalog.getCompletion({ signal }),
  });
}

export function useTableDetailQuery(name: string) {
  return useQuery({
    queryKey: catalogKeys.detail(name),
    queryFn: ({ signal }) => api.catalog.getTable(name, { signal }),
  });
}

/** 样例行经 guard 读取；不传上限，用后端的默认值。 */
export function useTableSampleQuery(name: string) {
  return useQuery({
    queryKey: catalogKeys.sample(name),
    queryFn: ({ signal }) => api.catalog.sampleRows(name, undefined, { signal }),
  });
}

/** 生成推荐问题（调用模型）；不改动任何资源。 */
export function useSuggestQuestions() {
  return useMutation({
    mutationFn: (table: string) => api.catalog.suggestQuestions(table),
  });
}

export interface OpenInChatInput {
  table: string;
  question: string;
  /** 交给哪个 agent 回答；不指定（null）时由 Genie One 路由。 */
  agentId?: string | null;
}

/** 从一张表打开一个新的问数会话；问数页的会话列表据此重新拉取。 */
export function useOpenInChat() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ table, question, agentId }: OpenInChatInput) =>
      api.catalog.openInChat(table, { question, agent_id: agentId ?? undefined }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['chat'] });
    },
  });
}
