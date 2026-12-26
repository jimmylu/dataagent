import type { ApiClient, RequestOptions } from '../client';
import type { GeneratedSql, QueryHistoryEntry, QueryResult, SavedQuery, SqlDraft } from '../types';
import type { KeptResult, ResultWidgetInput } from './chat';

/** SQL 工作区接口（`/api/v1/queries`）。 */

export function execute(
  client: ApiClient,
  sql: string,
  options: RequestOptions = {},
): Promise<QueryResult> {
  return client.post<QueryResult>('/queries/execute', { sql }, options);
}

export interface GenerateInput {
  instruction: string;
  /** 编辑器里现有的 SQL，生成时作为参考。 */
  sql?: string;
}

export function generate(
  client: ApiClient,
  input: GenerateInput,
  options: RequestOptions = {},
): Promise<GeneratedSql> {
  return client.post<GeneratedSql>('/queries/generate', input, options);
}

export function listHistory(
  client: ApiClient,
  limit?: number,
  options: RequestOptions = {},
): Promise<QueryHistoryEntry[]> {
  return client
    .get<{ entries: QueryHistoryEntry[] }>('/queries/history', {
      ...options,
      query: { ...options.query, limit },
    })
    .then((body) => body.entries);
}

export function clearHistory(client: ApiClient, options: RequestOptions = {}): Promise<void> {
  return client.delete<void>('/queries/history', options);
}

export function getDraft(
  client: ApiClient,
  options: RequestOptions = {},
): Promise<SqlDraft | null> {
  return client
    .get<{ draft: SqlDraft | null }>('/queries/draft', options)
    .then((body) => body.draft);
}

export function putDraft(
  client: ApiClient,
  sql: string,
  options: RequestOptions = {},
): Promise<SqlDraft> {
  return client
    .put<{ draft: SqlDraft }>('/queries/draft', { sql }, options)
    .then((body) => body.draft);
}

export function listQueries(
  client: ApiClient,
  options: RequestOptions = {},
): Promise<SavedQuery[]> {
  return client.get<{ queries: SavedQuery[] }>('/queries', options).then((body) => body.queries);
}

export interface SaveQueryInput {
  name: string;
  sql: string;
}

export function createQuery(
  client: ApiClient,
  input: SaveQueryInput,
  options: RequestOptions = {},
): Promise<SavedQuery> {
  return client.post<SavedQuery>('/queries', input, options);
}

export function getQuery(
  client: ApiClient,
  queryId: string,
  options: RequestOptions = {},
): Promise<SavedQuery> {
  return client.get<SavedQuery>(`/queries/${queryId}`, options);
}

export function updateQuery(
  client: ApiClient,
  queryId: string,
  input: SaveQueryInput,
  options: RequestOptions = {},
): Promise<SavedQuery> {
  return client.put<SavedQuery>(`/queries/${queryId}`, input, options);
}

export function deleteQuery(
  client: ApiClient,
  queryId: string,
  options: RequestOptions = {},
): Promise<void> {
  return client.delete<void>(`/queries/${queryId}`, options);
}

/* ---------- SQL 工作区动作：人与 Genie Code 走同一批后端动作 ---------- */

/** 把一条查询结果加入已有仪表盘（`sql.add_to_dashboard`）。 */
export function addResultToDashboard(
  client: ApiClient,
  dashboardId: string,
  input: ResultWidgetInput,
  options: RequestOptions = {},
): Promise<KeptResult> {
  return client.post<KeptResult>(`/queries/dashboards/${dashboardId}/widgets`, input, options);
}

/** 新建仪表盘并把一条查询结果作为它的第一个组件（`sql.create_dashboard`）。 */
export function createDashboardFromResult(
  client: ApiClient,
  dashboardTitle: string,
  input: ResultWidgetInput,
  options: RequestOptions = {},
): Promise<KeptResult> {
  return client.post<KeptResult>(
    '/queries/dashboards',
    { dashboard_title: dashboardTitle, ...input },
    options,
  );
}
