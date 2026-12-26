import type { ApiClient, RequestOptions } from '../client';
import type {
  ChatEntry,
  ChatMode,
  ChatSessionDetail,
  ChatSessionSummary,
  Dashboard,
  DashboardWidget,
  WidgetInput,
} from '../types';

/** 已由后端实现的问数接口（`/api/v1/chat`）。 */

export interface CreateSessionInput {
  entry: ChatEntry;
  agent_id?: string | null;
  mode?: ChatMode;
}

export interface UpdateSessionInput {
  title?: string;
  mode?: ChatMode;
}

export function listSessions(
  client: ApiClient,
  options: RequestOptions = {},
): Promise<ChatSessionSummary[]> {
  return client.get<ChatSessionSummary[]>('/chat/sessions', options);
}

export function createSession(
  client: ApiClient,
  input: CreateSessionInput,
  options: RequestOptions = {},
): Promise<ChatSessionSummary> {
  return client.post<ChatSessionSummary>('/chat/sessions', input, options);
}

export function getSession(
  client: ApiClient,
  sessionId: string,
  options: RequestOptions = {},
): Promise<ChatSessionDetail> {
  return client.get<ChatSessionDetail>(`/chat/sessions/${sessionId}`, options);
}

export function updateSession(
  client: ApiClient,
  sessionId: string,
  input: UpdateSessionInput,
  options: RequestOptions = {},
): Promise<ChatSessionSummary> {
  return client.patch<ChatSessionSummary>(`/chat/sessions/${sessionId}`, input, options);
}

export function deleteSession(
  client: ApiClient,
  sessionId: string,
  options: RequestOptions = {},
): Promise<void> {
  return client.delete<void>(`/chat/sessions/${sessionId}`, options);
}

export function listSuggestions(
  client: ApiClient,
  entry: ChatEntry,
  agentId: string | null,
  options: RequestOptions = {},
): Promise<string[]> {
  return client
    .get<{ questions: string[] }>('/chat/suggestions', {
      ...options,
      query: { ...options.query, entry, agent_id: agentId ?? undefined },
    })
    .then((body) => body.questions);
}

/** 停止一轮：正在停止返回 202（`stopping`），否则 200 并带上该轮的当前状态。 */
export function stopTurn(
  client: ApiClient,
  sessionId: string,
  messageId: string,
  options: RequestOptions = {},
): Promise<{ status: string }> {
  return client.post<{ status: string }>(
    `/chat/sessions/${sessionId}/messages/${messageId}/stop`,
    undefined,
    options,
  );
}

/* ---------- 问数页动作：人与 Genie Code 走同一批后端动作 ---------- */

/** 一条问数结果作为仪表盘组件：标题、类型、只读 SQL 与字段映射。 */
export type ResultWidgetInput = Omit<WidgetInput, 'layout'>;

/** 动作返回的仪表盘与其中的组件。 */
export interface KeptResult {
  dashboard: Dashboard;
  widget: DashboardWidget;
}

export interface FollowupsInput {
  question: string;
  sql?: string | null;
  answer?: string | null;
}

/** 把一条结果加入已有仪表盘（`chat.add_to_dashboard`）。 */
export function addResultToDashboard(
  client: ApiClient,
  dashboardId: string,
  input: ResultWidgetInput,
  options: RequestOptions = {},
): Promise<KeptResult> {
  return client.post<KeptResult>(`/chat/dashboards/${dashboardId}/widgets`, input, options);
}

/** 新建仪表盘并把一条结果作为它的第一个组件（`chat.create_dashboard`）。 */
export function createDashboardFromResult(
  client: ApiClient,
  dashboardTitle: string,
  input: ResultWidgetInput,
  options: RequestOptions = {},
): Promise<KeptResult> {
  return client.post<KeptResult>(
    '/chat/dashboards',
    { dashboard_title: dashboardTitle, ...input },
    options,
  );
}

/** 根据刚才的问题、SQL 与回答生成追问（`chat.suggest_followups`）。 */
export function suggestFollowups(
  client: ApiClient,
  input: FollowupsInput,
  options: RequestOptions = {},
): Promise<string[]> {
  return client
    .post<{ questions: string[] }>('/chat/followups', input, options)
    .then((body) => body.questions);
}
