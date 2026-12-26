import { type QueryKey, useQueryClient } from '@tanstack/react-query';
import { useCallback } from 'react';
import { queryKeys } from '@/app/queries';
import type { ResourceRef } from '@/lib/api';

/**
 * 资源类型 → 会被它影响的查询键；`chat` 覆盖问数的全部查询（会话列表、详情、推荐问题）。
 * 没有登记的类型不影响任何查询：页面没有对应的查询时，失效也就无事可做。
 */
const RESOURCE_QUERY_KEYS: Record<string, readonly QueryKey[]> = {
  dashboard: [queryKeys.dashboards],
  query: [queryKeys.queries],
  history: [queryKeys.queries],
  table: [queryKeys.tables],
  agent: [queryKeys.agents, queryKeys.agentDefinitions],
  agent_draft: [queryKeys.agentDefinitions],
  evaluation: [queryKeys.agentDefinitions],
  policy: [queryKeys.policy],
  chat: [['chat']],
  audit: [queryKeys.audit],
};

export function queryKeysOf(resources: readonly ResourceRef[]): QueryKey[] {
  const keys: QueryKey[] = [];
  for (const resource of resources) {
    for (const key of RESOURCE_QUERY_KEYS[resource.type] ?? []) {
      if (!keys.some((existing) => JSON.stringify(existing) === JSON.stringify(key))) {
        keys.push(key);
      }
    }
  }
  return keys;
}

/** 资源变了：让对应的查询失效，页面自己重新拉取。 */
export function useInvalidateResources(): (resources: readonly ResourceRef[]) => void {
  const queryClient = useQueryClient();
  return useCallback(
    (resources) => {
      for (const key of queryKeysOf(resources)) {
        void queryClient.invalidateQueries({ queryKey: key });
      }
    },
    [queryClient],
  );
}
