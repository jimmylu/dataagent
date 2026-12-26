import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { api } from '@/app/api';
import { queryKeys } from '@/app/queries';
import type { AuditFilters, PolicyDocument } from '@/lib/api';

/**
 * 治理页的查询。键沿用 `src/app/queries.ts` 的约定：第一段是资源类型，
 * 这样 Genie Code 改动 `policy` / `audit` 之后按第一段失效，页面自己重新拉取。
 */

export const policyEffectKey = (userId: string, table: string) =>
  ['policy', 'effect', userId, table] as const;

export function usePolicyQuery() {
  return useQuery({
    queryKey: queryKeys.policy,
    queryFn: ({ signal }) => api.policy.get({ signal }),
  });
}

/** 一个用户在一张表上实际生效的权限；两者都选好之后才请求。 */
export function usePolicyEffectQuery(userId: string | null, table: string | null) {
  const enabled = userId !== null && userId !== '' && table !== null && table !== '';
  return useQuery({
    queryKey: policyEffectKey(userId ?? '', table ?? ''),
    queryFn: ({ signal }) => api.policy.effect(userId as string, table as string, { signal }),
    enabled,
  });
}

export function useAuditQuery(filters: AuditFilters) {
  return useQuery({
    queryKey: [...queryKeys.audit, filters],
    queryFn: ({ signal }) => api.audit.listEntries(filters, { signal }),
  });
}

/** 整份保存策略；校验不通过时后端返回 422 与字段级错误，策略不变。 */
export function useSavePolicy() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (policy: PolicyDocument) => api.policy.save(policy),
    onSuccess: (envelope) => {
      queryClient.setQueryData(queryKeys.policy, envelope);
    },
    // 保存无论成败都会记一条审计；策略变了，预览也要跟着重算。
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.policy });
      void queryClient.invalidateQueries({ queryKey: queryKeys.audit });
    },
  });
}
