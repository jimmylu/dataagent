import type { ApiClient, RequestOptions } from '../client';
import type { AuditEntry, AuditFilters } from '../types';

/** 审计日志接口（`/api/v1/audit`）：最新的在前，筛选条件取交集。 */

export function listEntries(
  client: ApiClient,
  filters: AuditFilters = {},
  options: RequestOptions = {},
): Promise<AuditEntry[]> {
  return client
    .get<{ entries: AuditEntry[] }>('/audit', {
      ...options,
      query: { ...options.query, ...filters },
    })
    .then((body) => body.entries);
}
