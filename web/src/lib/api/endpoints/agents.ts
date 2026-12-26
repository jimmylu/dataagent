import type { ApiClient, RequestOptions } from '../client';
import type { AgentSummary } from '../types';

/** 已由后端实现的接口。 */
export function listAgents(
  client: ApiClient,
  options: RequestOptions = {},
): Promise<AgentSummary[]> {
  return client.get<AgentSummary[]>('/agents', options);
}
