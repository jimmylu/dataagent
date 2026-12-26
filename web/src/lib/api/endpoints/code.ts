import type { ApiClient, RequestOptions } from '../client';
import type { ActionDescription, CodeConversation, CodeStepResolution } from '../types';

/** 已由后端实现的 Genie Code 接口（`/api/v1/code`）与动作清单（`/api/v1/actions`）。 */

export function getConversation(
  client: ApiClient,
  options: RequestOptions = {},
): Promise<CodeConversation> {
  return client.get<CodeConversation>('/code/conversation', options);
}

/** 停止一轮：正在停止返回 202（`stopping`），否则 200 并带上该轮的当前状态。 */
export function stopTurn(
  client: ApiClient,
  turnId: string,
  options: RequestOptions = {},
): Promise<{ status: string }> {
  return client.post<{ status: string }>('/code/stop', { turn_id: turnId }, options);
}

export type StepDecision = 'confirm' | 'cancel' | 'undo';

export function resolveStep(
  client: ApiClient,
  turnId: string,
  stepId: string,
  decision: StepDecision,
  options: RequestOptions = {},
): Promise<CodeStepResolution> {
  return client.post<CodeStepResolution>(
    `/code/steps/${turnId}/${stepId}/${decision}`,
    undefined,
    options,
  );
}

/** 某个页面上登记的动作；`page` 为空时返回全部。 */
export function listActions(
  client: ApiClient,
  page?: string,
  options: RequestOptions = {},
): Promise<ActionDescription[]> {
  return client.get<ActionDescription[]>('/actions', {
    ...options,
    query: { ...options.query, page },
  });
}
