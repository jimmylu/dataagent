import type { ApiClient, RequestOptions } from '../client';
import type {
  AgentDefinition,
  AgentDefinitionDetail,
  AgentDefinitionSummary,
  AgentDraft,
  Evaluation,
  EvaluationSummary,
} from '../types';

/** Agent 定义、草稿与评测接口（`/api/v1/agent-definitions`）。 */

export function listDefinitions(
  client: ApiClient,
  options: RequestOptions = {},
): Promise<AgentDefinitionSummary[]> {
  return client
    .get<{ agents: AgentDefinitionSummary[] }>('/agent-definitions', options)
    .then((body) => body.agents);
}

export function createDefinition(
  client: ApiClient,
  definition: AgentDefinition,
  options: RequestOptions = {},
): Promise<AgentDefinition> {
  return client.post<AgentDefinition>('/agent-definitions', definition, options);
}

export function getDefinition(
  client: ApiClient,
  agentId: string,
  options: RequestOptions = {},
): Promise<AgentDefinitionDetail> {
  return client.get<AgentDefinitionDetail>(`/agent-definitions/${agentId}`, options);
}

export function updateDefinition(
  client: ApiClient,
  agentId: string,
  definition: AgentDefinition,
  options: RequestOptions = {},
): Promise<AgentDefinition> {
  return client.put<AgentDefinition>(`/agent-definitions/${agentId}`, definition, options);
}

export function deleteDefinition(
  client: ApiClient,
  agentId: string,
  options: RequestOptions = {},
): Promise<void> {
  return client.delete<void>(`/agent-definitions/${agentId}`, options);
}

/** 正在编辑的草稿；没有草稿时为 null。草稿可以是不完整的定义。 */
export function getDraft(
  client: ApiClient,
  agentId: string,
  options: RequestOptions = {},
): Promise<AgentDraft | null> {
  return client
    .get<{ draft: AgentDraft | null }>(`/agent-definitions/${agentId}/draft`, options)
    .then((body) => body.draft);
}

export function putDraft(
  client: ApiClient,
  agentId: string,
  definition: AgentDefinition,
  options: RequestOptions = {},
): Promise<AgentDraft> {
  return client
    .put<{ draft: AgentDraft }>(`/agent-definitions/${agentId}/draft`, { definition }, options)
    .then((body) => body.draft);
}

export function deleteDraft(
  client: ApiClient,
  agentId: string,
  options: RequestOptions = {},
): Promise<void> {
  return client.delete<void>(`/agent-definitions/${agentId}/draft`, options);
}

export function startEvaluation(
  client: ApiClient,
  agentId: string,
  options: RequestOptions = {},
): Promise<EvaluationSummary> {
  return client
    .post<{ evaluation: EvaluationSummary }>(
      `/agent-definitions/${agentId}/evaluations`,
      undefined,
      options,
    )
    .then((body) => body.evaluation);
}

export function listEvaluations(
  client: ApiClient,
  agentId: string,
  options: RequestOptions = {},
): Promise<EvaluationSummary[]> {
  return client
    .get<{ evaluations: EvaluationSummary[] }>(`/agent-definitions/${agentId}/evaluations`, options)
    .then((body) => body.evaluations);
}

export function getEvaluation(
  client: ApiClient,
  agentId: string,
  evaluationId: string,
  options: RequestOptions = {},
): Promise<Evaluation> {
  return client
    .get<{ evaluation: Evaluation }>(
      `/agent-definitions/${agentId}/evaluations/${evaluationId}`,
      options,
    )
    .then((body) => body.evaluation);
}
