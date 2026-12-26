import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { api } from '@/app/api';
import type { ChatEntry, ChatMode } from '@/lib/api';

/** 问数的查询键；Genie Code 改动资源后也按这里的键失效。 */
export const chatKeys = {
  sessions: ['chat', 'sessions'] as const,
  session: (sessionId: string) => ['chat', 'session', sessionId] as const,
  suggestions: (entry: ChatEntry, agentId: string | null) =>
    ['chat', 'suggestions', entry, agentId] as const,
};

export function useSessionsQuery() {
  return useQuery({
    queryKey: chatKeys.sessions,
    queryFn: ({ signal }) => api.chat.listSessions({ signal }),
  });
}

export function useSessionQuery(sessionId: string | null) {
  return useQuery({
    queryKey: chatKeys.session(sessionId ?? ''),
    queryFn: ({ signal }) => api.chat.getSession(sessionId as string, { signal }),
    enabled: sessionId !== null,
  });
}

/** 推荐问题来自入口的基准题与示例问题；只在需要时拉取。 */
export function useSuggestionsQuery(entry: ChatEntry, agentId: string | null, enabled: boolean) {
  return useQuery({
    queryKey: chatKeys.suggestions(entry, agentId),
    queryFn: ({ signal }) => api.chat.listSuggestions(entry, agentId, { signal }),
    enabled,
  });
}

export interface CreateSessionInput {
  entry: ChatEntry;
  agent_id: string | null;
  mode: ChatMode;
}

export function useCreateSession() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateSessionInput) => api.chat.createSession(input),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: chatKeys.sessions });
    },
  });
}

export interface UpdateSessionInput {
  sessionId: string;
  title?: string;
  mode?: ChatMode;
}

export function useUpdateSession() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ sessionId, ...input }: UpdateSessionInput) =>
      api.chat.updateSession(sessionId, input),
    onSuccess: (updated) => {
      void queryClient.invalidateQueries({ queryKey: chatKeys.sessions });
      void queryClient.invalidateQueries({ queryKey: chatKeys.session(updated.id) });
    },
  });
}

export function useDeleteSession() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (sessionId: string) => api.chat.deleteSession(sessionId),
    onSuccess: (_result, sessionId) => {
      queryClient.removeQueries({ queryKey: chatKeys.session(sessionId) });
      void queryClient.invalidateQueries({ queryKey: chatKeys.sessions });
    },
  });
}
