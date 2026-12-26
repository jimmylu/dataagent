import type { ApiClient, RequestOptions } from './client';
import * as agentDefinitions from './endpoints/agent-definitions';
import * as agents from './endpoints/agents';
import * as audit from './endpoints/audit';
import * as catalog from './endpoints/catalog';
import * as chatEndpoints from './endpoints/chat';
import * as codeEndpoints from './endpoints/code';
import * as dashboards from './endpoints/dashboards';
import * as policy from './endpoints/policy';
import * as queries from './endpoints/queries';
import type {
  ActionDescription,
  AgentDefinition,
  AgentDefinitionDetail,
  AgentDefinitionSummary,
  AgentDraft,
  AgentSummary,
  AuditEntry,
  AuditFilters,
  ChatEntry,
  ChatSessionDetail,
  ChatSessionSummary,
  CodeConversation,
  CodeStepResolution,
  CompletionTable,
  Dashboard,
  DashboardData,
  DashboardFilter,
  DashboardRevision,
  DashboardSummary,
  Evaluation,
  EvaluationSummary,
  GeneratedSql,
  OpenedChat,
  PolicyDocument,
  PolicyEffect,
  PolicyEnvelope,
  QueryHistoryEntry,
  QueryResult,
  SavedQuery,
  SqlDraft,
  SuggestedQuestions,
  TableDetail,
  TableSample,
  TableSummary,
  WidgetResult,
} from './types';

export type { ApiClient, RequestOptions } from './client';
export { createApiClient, DEFAULT_API_BASE_URL } from './client';
export type { OpenInChatInput } from './endpoints/catalog';
export type {
  CreateSessionInput,
  FollowupsInput,
  KeptResult,
  ResultWidgetInput,
  UpdateSessionInput,
} from './endpoints/chat';
export type { StepDecision } from './endpoints/code';
export type { FilterValues, LayoutItem, SavedWidget, WidgetPatch } from './endpoints/dashboards';
export type { GenerateInput, SaveQueryInput } from './endpoints/queries';
export { ApiError, isApiError, isIdentityError } from './errors';
export type * from './types';

export interface Api {
  /** `GET /api/v1/agents`：问数页可选的 agent。 */
  agents: {
    listAgents(options?: RequestOptions): Promise<AgentSummary[]>;
  };
  /** `/api/v1/chat`（会话、推荐问题、停止）。消息流走 SSE 客户端。 */
  chat: {
    listSessions(options?: RequestOptions): Promise<ChatSessionSummary[]>;
    createSession(
      input: chatEndpoints.CreateSessionInput,
      options?: RequestOptions,
    ): Promise<ChatSessionSummary>;
    getSession(sessionId: string, options?: RequestOptions): Promise<ChatSessionDetail>;
    updateSession(
      sessionId: string,
      input: chatEndpoints.UpdateSessionInput,
      options?: RequestOptions,
    ): Promise<ChatSessionSummary>;
    deleteSession(sessionId: string, options?: RequestOptions): Promise<void>;
    listSuggestions(
      entry: ChatEntry,
      agentId: string | null,
      options?: RequestOptions,
    ): Promise<string[]>;
    stopTurn(
      sessionId: string,
      messageId: string,
      options?: RequestOptions,
    ): Promise<{ status: string }>;
    addResultToDashboard(
      dashboardId: string,
      input: chatEndpoints.ResultWidgetInput,
      options?: RequestOptions,
    ): Promise<chatEndpoints.KeptResult>;
    createDashboardFromResult(
      dashboardTitle: string,
      input: chatEndpoints.ResultWidgetInput,
      options?: RequestOptions,
    ): Promise<chatEndpoints.KeptResult>;
    suggestFollowups(
      input: chatEndpoints.FollowupsInput,
      options?: RequestOptions,
    ): Promise<string[]>;
  };
  /** `/api/v1/code`（对话、停止、步骤的确认 / 取消 / 撤销）。消息流走 SSE 客户端。 */
  code: {
    getConversation(options?: RequestOptions): Promise<CodeConversation>;
    stopTurn(turnId: string, options?: RequestOptions): Promise<{ status: string }>;
    resolveStep(
      turnId: string,
      stepId: string,
      decision: codeEndpoints.StepDecision,
      options?: RequestOptions,
    ): Promise<CodeStepResolution>;
  };
  /** `GET /api/v1/actions?page=`。 */
  actions: {
    listActions(page?: string, options?: RequestOptions): Promise<ActionDescription[]>;
  };
  /** `/api/v1/catalog`。 */
  catalog: {
    listTables(query?: string, options?: RequestOptions): Promise<TableSummary[]>;
    getCompletion(options?: RequestOptions): Promise<CompletionTable[]>;
    getTable(table: string, options?: RequestOptions): Promise<TableDetail>;
    sampleRows(table: string, limit?: number, options?: RequestOptions): Promise<TableSample>;
    suggestQuestions(table: string, options?: RequestOptions): Promise<SuggestedQuestions>;
    openInChat(
      table: string,
      input: catalog.OpenInChatInput,
      options?: RequestOptions,
    ): Promise<OpenedChat>;
  };
  /** `/api/v1/queries`。 */
  queries: {
    execute(sql: string, options?: RequestOptions): Promise<QueryResult>;
    generate(input: queries.GenerateInput, options?: RequestOptions): Promise<GeneratedSql>;
    listHistory(limit?: number, options?: RequestOptions): Promise<QueryHistoryEntry[]>;
    clearHistory(options?: RequestOptions): Promise<void>;
    getDraft(options?: RequestOptions): Promise<SqlDraft | null>;
    putDraft(sql: string, options?: RequestOptions): Promise<SqlDraft>;
    listQueries(options?: RequestOptions): Promise<SavedQuery[]>;
    createQuery(input: queries.SaveQueryInput, options?: RequestOptions): Promise<SavedQuery>;
    getQuery(queryId: string, options?: RequestOptions): Promise<SavedQuery>;
    updateQuery(
      queryId: string,
      input: queries.SaveQueryInput,
      options?: RequestOptions,
    ): Promise<SavedQuery>;
    deleteQuery(queryId: string, options?: RequestOptions): Promise<void>;
    addResultToDashboard(
      dashboardId: string,
      input: chatEndpoints.ResultWidgetInput,
      options?: RequestOptions,
    ): Promise<chatEndpoints.KeptResult>;
    createDashboardFromResult(
      dashboardTitle: string,
      input: chatEndpoints.ResultWidgetInput,
      options?: RequestOptions,
    ): Promise<chatEndpoints.KeptResult>;
  };
  /** `/api/v1/dashboards`。 */
  dashboards: {
    listDashboards(options?: RequestOptions): Promise<DashboardSummary[]>;
    createDashboard(title: string, options?: RequestOptions): Promise<Dashboard>;
    getDashboard(dashboardId: string, options?: RequestOptions): Promise<Dashboard>;
    renameDashboard(
      dashboardId: string,
      title: string,
      options?: RequestOptions,
    ): Promise<Dashboard>;
    deleteDashboard(dashboardId: string, options?: RequestOptions): Promise<void>;
    addWidget(
      dashboardId: string,
      input: dashboards.WidgetInput,
      options?: RequestOptions,
    ): Promise<dashboards.SavedWidget>;
    updateWidget(
      dashboardId: string,
      widgetId: string,
      patch: dashboards.WidgetPatch,
      options?: RequestOptions,
    ): Promise<dashboards.SavedWidget>;
    removeWidget(dashboardId: string, widgetId: string, options?: RequestOptions): Promise<void>;
    setLayout(
      dashboardId: string,
      layout: dashboards.LayoutItem[],
      options?: RequestOptions,
    ): Promise<Dashboard>;
    setFilters(
      dashboardId: string,
      filters: DashboardFilter[],
      options?: RequestOptions,
    ): Promise<Dashboard>;
    undo(dashboardId: string, options?: RequestOptions): Promise<Dashboard>;
    listRevisions(dashboardId: string, options?: RequestOptions): Promise<DashboardRevision[]>;
    fetchData(
      dashboardId: string,
      filters?: dashboards.FilterValues,
      options?: RequestOptions,
    ): Promise<DashboardData>;
    fetchWidgetData(
      dashboardId: string,
      widgetId: string,
      filters?: dashboards.FilterValues,
      options?: RequestOptions,
    ): Promise<WidgetResult>;
  };
  /** `/api/v1/agent-definitions`。 */
  agentDefinitions: {
    listDefinitions(options?: RequestOptions): Promise<AgentDefinitionSummary[]>;
    createDefinition(
      definition: AgentDefinition,
      options?: RequestOptions,
    ): Promise<AgentDefinition>;
    getDefinition(agentId: string, options?: RequestOptions): Promise<AgentDefinitionDetail>;
    updateDefinition(
      agentId: string,
      definition: AgentDefinition,
      options?: RequestOptions,
    ): Promise<AgentDefinition>;
    deleteDefinition(agentId: string, options?: RequestOptions): Promise<void>;
    getDraft(agentId: string, options?: RequestOptions): Promise<AgentDraft | null>;
    putDraft(
      agentId: string,
      definition: AgentDefinition,
      options?: RequestOptions,
    ): Promise<AgentDraft>;
    deleteDraft(agentId: string, options?: RequestOptions): Promise<void>;
    startEvaluation(agentId: string, options?: RequestOptions): Promise<EvaluationSummary>;
    listEvaluations(agentId: string, options?: RequestOptions): Promise<EvaluationSummary[]>;
    getEvaluation(
      agentId: string,
      evaluationId: string,
      options?: RequestOptions,
    ): Promise<Evaluation>;
  };
  /** `/api/v1/policy`。 */
  policy: {
    get(options?: RequestOptions): Promise<PolicyEnvelope>;
    save(policy: PolicyDocument, options?: RequestOptions): Promise<PolicyEnvelope>;
    effect(userId: string, table: string, options?: RequestOptions): Promise<PolicyEffect>;
  };
  /** `/api/v1/audit`。 */
  audit: {
    listEntries(filters?: AuditFilters, options?: RequestOptions): Promise<AuditEntry[]>;
  };
}

export function createApi(client: ApiClient): Api {
  return {
    agents: {
      listAgents: (options) => agents.listAgents(client, options),
    },
    chat: {
      listSessions: (options) => chatEndpoints.listSessions(client, options),
      createSession: (input, options) => chatEndpoints.createSession(client, input, options),
      getSession: (sessionId, options) => chatEndpoints.getSession(client, sessionId, options),
      updateSession: (sessionId, input, options) =>
        chatEndpoints.updateSession(client, sessionId, input, options),
      deleteSession: (sessionId, options) =>
        chatEndpoints.deleteSession(client, sessionId, options),
      listSuggestions: (entry, agentId, options) =>
        chatEndpoints.listSuggestions(client, entry, agentId, options),
      stopTurn: (sessionId, messageId, options) =>
        chatEndpoints.stopTurn(client, sessionId, messageId, options),
      addResultToDashboard: (dashboardId, input, options) =>
        chatEndpoints.addResultToDashboard(client, dashboardId, input, options),
      createDashboardFromResult: (dashboardTitle, input, options) =>
        chatEndpoints.createDashboardFromResult(client, dashboardTitle, input, options),
      suggestFollowups: (input, options) => chatEndpoints.suggestFollowups(client, input, options),
    },
    code: {
      getConversation: (options) => codeEndpoints.getConversation(client, options),
      stopTurn: (turnId, options) => codeEndpoints.stopTurn(client, turnId, options),
      resolveStep: (turnId, stepId, decision, options) =>
        codeEndpoints.resolveStep(client, turnId, stepId, decision, options),
    },
    actions: {
      listActions: (page, options) => codeEndpoints.listActions(client, page, options),
    },
    catalog: {
      listTables: (query, options) => catalog.listTables(client, query, options),
      getCompletion: (options) => catalog.getCompletion(client, options),
      getTable: (table, options) => catalog.getTable(client, table, options),
      sampleRows: (table, limit, options) => catalog.sampleRows(client, table, limit, options),
      suggestQuestions: (table, options) => catalog.suggestQuestions(client, table, options),
      openInChat: (table, input, options) => catalog.openInChat(client, table, input, options),
    },
    queries: {
      execute: (sql, options) => queries.execute(client, sql, options),
      generate: (input, options) => queries.generate(client, input, options),
      listHistory: (limit, options) => queries.listHistory(client, limit, options),
      clearHistory: (options) => queries.clearHistory(client, options),
      getDraft: (options) => queries.getDraft(client, options),
      putDraft: (sql, options) => queries.putDraft(client, sql, options),
      listQueries: (options) => queries.listQueries(client, options),
      createQuery: (input, options) => queries.createQuery(client, input, options),
      getQuery: (queryId, options) => queries.getQuery(client, queryId, options),
      updateQuery: (queryId, input, options) =>
        queries.updateQuery(client, queryId, input, options),
      deleteQuery: (queryId, options) => queries.deleteQuery(client, queryId, options),
      addResultToDashboard: (dashboardId, input, options) =>
        queries.addResultToDashboard(client, dashboardId, input, options),
      createDashboardFromResult: (dashboardTitle, input, options) =>
        queries.createDashboardFromResult(client, dashboardTitle, input, options),
    },
    dashboards: {
      listDashboards: (options) => dashboards.listDashboards(client, options),
      createDashboard: (title, options) => dashboards.createDashboard(client, title, options),
      getDashboard: (dashboardId, options) => dashboards.getDashboard(client, dashboardId, options),
      renameDashboard: (dashboardId, title, options) =>
        dashboards.renameDashboard(client, dashboardId, title, options),
      deleteDashboard: (dashboardId, options) =>
        dashboards.deleteDashboard(client, dashboardId, options),
      addWidget: (dashboardId, input, options) =>
        dashboards.addWidget(client, dashboardId, input, options),
      updateWidget: (dashboardId, widgetId, patch, options) =>
        dashboards.updateWidget(client, dashboardId, widgetId, patch, options),
      removeWidget: (dashboardId, widgetId, options) =>
        dashboards.removeWidget(client, dashboardId, widgetId, options),
      setLayout: (dashboardId, layout, options) =>
        dashboards.setLayout(client, dashboardId, layout, options),
      setFilters: (dashboardId, filters, options) =>
        dashboards.setFilters(client, dashboardId, filters, options),
      undo: (dashboardId, options) => dashboards.undo(client, dashboardId, options),
      listRevisions: (dashboardId, options) =>
        dashboards.listRevisions(client, dashboardId, options),
      fetchData: (dashboardId, filters, options) =>
        dashboards.fetchData(client, dashboardId, filters, options),
      fetchWidgetData: (dashboardId, widgetId, filters, options) =>
        dashboards.fetchWidgetData(client, dashboardId, widgetId, filters, options),
    },
    agentDefinitions: {
      listDefinitions: (options) => agentDefinitions.listDefinitions(client, options),
      createDefinition: (definition, options) =>
        agentDefinitions.createDefinition(client, definition, options),
      getDefinition: (agentId, options) => agentDefinitions.getDefinition(client, agentId, options),
      updateDefinition: (agentId, definition, options) =>
        agentDefinitions.updateDefinition(client, agentId, definition, options),
      deleteDefinition: (agentId, options) =>
        agentDefinitions.deleteDefinition(client, agentId, options),
      getDraft: (agentId, options) => agentDefinitions.getDraft(client, agentId, options),
      putDraft: (agentId, definition, options) =>
        agentDefinitions.putDraft(client, agentId, definition, options),
      deleteDraft: (agentId, options) => agentDefinitions.deleteDraft(client, agentId, options),
      startEvaluation: (agentId, options) =>
        agentDefinitions.startEvaluation(client, agentId, options),
      listEvaluations: (agentId, options) =>
        agentDefinitions.listEvaluations(client, agentId, options),
      getEvaluation: (agentId, evaluationId, options) =>
        agentDefinitions.getEvaluation(client, agentId, evaluationId, options),
    },
    policy: {
      get: (options) => policy.get(client, options),
      save: (document, options) => policy.save(client, document, options),
      effect: (userId, table, options) => policy.effect(client, userId, table, options),
    },
    audit: {
      listEntries: (filters, options) => audit.listEntries(client, filters, options),
    },
  };
}
