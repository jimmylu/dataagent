import type { ApiClient, RequestOptions } from '../client';
import type {
  CompletionTable,
  OpenedChat,
  SuggestedQuestions,
  TableDetail,
  TableSample,
  TableSummary,
} from '../types';

/** 数据目录接口（`/api/v1/catalog`）。 */

export function listTables(
  client: ApiClient,
  query = '',
  options: RequestOptions = {},
): Promise<TableSummary[]> {
  return client
    .get<{ tables: TableSummary[] }>('/catalog/tables', {
      ...options,
      query: { ...options.query, q: query || undefined },
    })
    .then((body) => body.tables);
}

/** 当前身份可访问的全部表及其列名，一次取全。 */
export function getCompletion(
  client: ApiClient,
  options: RequestOptions = {},
): Promise<CompletionTable[]> {
  return client
    .get<{ tables: CompletionTable[] }>('/catalog/completion', options)
    .then((body) => body.tables);
}

export function getTable(
  client: ApiClient,
  table: string,
  options: RequestOptions = {},
): Promise<TableDetail> {
  return client.get<TableDetail>(`/catalog/tables/${table}`, options);
}

export function sampleRows(
  client: ApiClient,
  table: string,
  limit?: number,
  options: RequestOptions = {},
): Promise<TableSample> {
  return client.get<TableSample>(`/catalog/tables/${table}/sample`, {
    ...options,
    query: { ...options.query, limit },
  });
}

/** 为一张表生成推荐问题（调用模型）。 */
export function suggestQuestions(
  client: ApiClient,
  table: string,
  options: RequestOptions = {},
): Promise<SuggestedQuestions> {
  return client.post<SuggestedQuestions>(`/catalog/tables/${table}/questions`, undefined, options);
}

export interface OpenInChatInput {
  question: string;
  agent_id?: string;
}

/** 从一张表打开一个新的问数会话，并带上要问的问题。 */
export function openInChat(
  client: ApiClient,
  table: string,
  input: OpenInChatInput,
  options: RequestOptions = {},
): Promise<OpenedChat> {
  return client.post<OpenedChat>(`/catalog/tables/${table}/ask`, input, options);
}
