import { useQuery } from '@tanstack/react-query';
import { api } from '@/app/api';
import { queryKeys } from '@/app/queries';

/**
 * Agent 构建器的查询键。第一段沿用 `app/queries` 的约定，
 * Genie Code 改动 `agent` / `agent_draft` / `evaluation` 后按它失效，页面随之重取。
 */
export const agentKeys = {
  all: queryKeys.agentDefinitions,
  definition: (agentId: string) => [...queryKeys.agentDefinitions, agentId] as const,
  draft: (agentId: string) => [...queryKeys.agentDefinitions, agentId, 'draft'] as const,
  evaluations: (agentId: string) =>
    [...queryKeys.agentDefinitions, agentId, 'evaluations'] as const,
  evaluation: (agentId: string, evaluationId: string) =>
    [...queryKeys.agentDefinitions, agentId, 'evaluations', evaluationId] as const,
};

/** 评测进行中时，详情与历史都按这个间隔重取。 */
export const EVALUATION_POLL_INTERVAL_MS = 1000;

export function useDefinitionQuery(agentId: string, enabled: boolean) {
  return useQuery({
    queryKey: agentKeys.definition(agentId),
    queryFn: ({ signal }) => api.agentDefinitions.getDefinition(agentId, { signal }),
    enabled: enabled && agentId.length > 0,
  });
}

/** 正在编辑的草稿；没有草稿时为 null。 */
export function useDraftQuery(agentId: string, enabled: boolean) {
  return useQuery({
    queryKey: agentKeys.draft(agentId),
    queryFn: ({ signal }) => api.agentDefinitions.getDraft(agentId, { signal }),
    enabled: enabled && agentId.length > 0,
  });
}

export function useEvaluationsQuery(agentId: string, enabled: boolean) {
  return useQuery({
    queryKey: agentKeys.evaluations(agentId),
    queryFn: ({ signal }) => api.agentDefinitions.listEvaluations(agentId, { signal }),
    enabled: enabled && agentId.length > 0,
    refetchInterval: (query) =>
      query.state.data?.some((evaluation) => evaluation.status === 'running')
        ? EVALUATION_POLL_INTERVAL_MS
        : false,
  });
}

export function useEvaluationQuery(agentId: string, evaluationId: string | null) {
  return useQuery({
    queryKey: agentKeys.evaluation(agentId, evaluationId ?? ''),
    queryFn: ({ signal }) =>
      api.agentDefinitions.getEvaluation(agentId, evaluationId as string, { signal }),
    enabled: evaluationId !== null && agentId.length > 0,
    refetchInterval: (query) =>
      query.state.data?.status === 'running' ? EVALUATION_POLL_INTERVAL_MS : false,
  });
}
