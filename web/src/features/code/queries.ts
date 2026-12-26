import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { api } from '@/app/api';
import type { CodeStep, StepDecision } from '@/lib/api';
import { useInvalidateResources } from './invalidation';

export const codeKeys = {
  conversation: ['code', 'conversation'] as const,
  actions: (page: string) => ['code', 'actions', page] as const,
};

export function useConversationQuery() {
  return useQuery({
    queryKey: codeKeys.conversation,
    queryFn: ({ signal }) => api.code.getConversation({ signal }),
  });
}

/** 某个页面上登记的动作；清单打开时才拉取。 */
export function useActionsQuery(page: string, enabled: boolean) {
  return useQuery({
    queryKey: codeKeys.actions(page),
    queryFn: ({ signal }) => api.actions.listActions(page, { signal }),
    enabled: enabled && page.length > 0,
  });
}

export interface ResolveStepInput {
  turnId: string;
  stepId: string;
  decision: StepDecision;
}

/** 确认、取消或撤销一个步骤；返回的变更让对应页面的查询失效。 */
export function useResolveStep(onResolved?: (step: CodeStep) => void) {
  const queryClient = useQueryClient();
  const invalidateResources = useInvalidateResources();
  return useMutation({
    mutationFn: ({ turnId, stepId, decision }: ResolveStepInput) =>
      api.code.resolveStep(turnId, stepId, decision),
    onSuccess: ({ step, changed }) => {
      onResolved?.(step);
      void queryClient.invalidateQueries({ queryKey: codeKeys.conversation });
      invalidateResources(changed);
    },
  });
}
