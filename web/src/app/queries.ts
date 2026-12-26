import { useQuery } from '@tanstack/react-query';
import { api } from './api';

/**
 * 查询键按资源类型分层；Genie Code 改动资源后按这里的键失效。
 * 详情类查询在第一段之后带上对象标识（例如 ['dashboards', id]），
 * 这样失效第一段就会连带失效全部详情。
 */
export const queryKeys = {
  agents: ['agents'] as const,
  tables: ['catalog', 'tables'] as const,
  queries: ['queries'] as const,
  dashboards: ['dashboards'] as const,
  agentDefinitions: ['agent-definitions'] as const,
  policy: ['policy'] as const,
  audit: ['audit'] as const,
};

export function useAgentsQuery() {
  return useQuery({
    queryKey: queryKeys.agents,
    queryFn: ({ signal }) => api.agents.listAgents({ signal }),
  });
}

export function useTablesQuery() {
  return useQuery({
    queryKey: queryKeys.tables,
    queryFn: ({ signal }) => api.catalog.listTables('', { signal }),
  });
}

export function useQueriesQuery() {
  return useQuery({
    queryKey: queryKeys.queries,
    queryFn: ({ signal }) => api.queries.listQueries({ signal }),
  });
}

export function useDashboardsQuery() {
  return useQuery({
    queryKey: queryKeys.dashboards,
    queryFn: ({ signal }) => api.dashboards.listDashboards({ signal }),
  });
}

export function useAgentDefinitionsQuery() {
  return useQuery({
    queryKey: queryKeys.agentDefinitions,
    queryFn: ({ signal }) => api.agentDefinitions.listDefinitions({ signal }),
  });
}
