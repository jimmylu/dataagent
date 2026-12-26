import type { ApiClient, RequestOptions } from '../client';
import type { PolicyDocument, PolicyEffect, PolicyEnvelope } from '../types';

/** 治理页的策略接口（`/api/v1/policy`）。演示级：任何用户都可以编辑策略。 */

export function get(client: ApiClient, options: RequestOptions = {}): Promise<PolicyEnvelope> {
  return client.get<PolicyEnvelope>('/policy', options);
}

/** 整份保存；校验不通过时返回 422 与字段级错误，策略不变。 */
export function save(
  client: ApiClient,
  policy: PolicyDocument,
  options: RequestOptions = {},
): Promise<PolicyEnvelope> {
  return client.put<PolicyEnvelope>('/policy', { policy }, options);
}

/** 一个用户在某张表上实际生效的权限。 */
export function effect(
  client: ApiClient,
  userId: string,
  table: string,
  options: RequestOptions = {},
): Promise<PolicyEffect> {
  return client.get<PolicyEffect>('/policy/effect', {
    ...options,
    query: { ...options.query, user_id: userId, table },
  });
}
