/** 平台资源的形状。前端按这些形状渲染；mock 数据层与真实接口都遵守它们。 */

export interface AgentSummary {
  id: string;
  name: string;
  description: string;
}

/* ---------- 数据目录 ---------- */

export interface TableSummary {
  /** 模式.表，例如 sales.orders。 */
  name: string;
  schema: string;
  table: string;
  comment: string | null;
  column_count: number;
}

/** 补全候选里的一张表：当前身份可访问，带全部列名。 */
export interface CompletionTable {
  /** 模式.表，例如 sales.orders。 */
  name: string;
  schema: string;
  table: string;
  columns: string[];
}

export interface ColumnMeta {
  name: string;
  type: string;
  comment: string | null;
}

export interface TableDetail extends TableSummary {
  columns: ColumnMeta[];
}

export interface TableSample {
  table: string;
  limit: number;
  columns: string[];
  rows: Record<string, unknown>[];
  row_count: number;
  /** 当前身份看到的表的行数（行过滤生效）。 */
  total_rows: number;
}

export interface SuggestedQuestions {
  table: string;
  questions: string[];
}

export interface OpenedChat {
  session: ChatSessionSummary;
  question: string;
}

/* ---------- SQL 工作区 ---------- */

export interface SavedQuery {
  id: string;
  name: string;
  sql: string;
  owner: string;
  created_at: string;
  updated_at: string;
}

export interface QueryResult {
  /** 本次执行在历史里的标识。 */
  id: string;
  /** 实际执行的 SQL：经过权限改写（行过滤、列掩码）之后的语句。 */
  sql: string;
  columns: string[];
  rows: Record<string, unknown>[];
  row_count: number;
  truncated: boolean;
  elapsed_ms: number;
  user_id: string;
  executed_at: string;
}

export type QueryRunStatus = 'succeeded' | 'rejected' | 'failed';

export interface QueryHistoryEntry {
  id: string;
  sql: string;
  user_id: string;
  status: QueryRunStatus;
  row_count: number;
  elapsed_ms: number;
  error: string | null;
  executed_at: string;
  created_at: string;
  updated_at: string;
}

export interface SqlDraft {
  id: string;
  owner: string;
  page: 'sql';
  sql: string;
  created_at: string;
  updated_at: string;
}

export interface GeneratedSql {
  sql: string;
  explanation: string;
}

/* ---------- 仪表盘 ---------- */

export interface DashboardSummary {
  id: string;
  title: string;
  owner: string | null;
  widget_count: number;
  created_at: string;
  updated_at: string;
}

export type WidgetType = 'table' | 'bar' | 'line' | 'area' | 'pie' | 'metric';

export interface WidgetLayout {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface DashboardWidget {
  id: string;
  title: string;
  type: WidgetType;
  sql: string;
  /** 图表用哪些列：table 不需要；bar/line/area 用 x、y；pie 用 category、value；metric 用 value。 */
  mapping: Record<string, string>;
  layout: WidgetLayout;
}

export type FilterType = 'text' | 'number' | 'date';

export interface DashboardFilter {
  /** 组件 SQL 里用 $参数名 引用。 */
  name: string;
  label: string;
  type: FilterType;
  options: string[] | null;
  default: string | number | null;
}

export interface Dashboard {
  id: string;
  title: string;
  owner: string | null;
  widgets: DashboardWidget[];
  filters: DashboardFilter[];
  created_at: string;
  updated_at: string;
}

export interface WidgetInput {
  title: string;
  type: WidgetType;
  sql: string;
  mapping: Record<string, string>;
  layout?: WidgetLayout;
}

export interface WidgetData {
  id: string;
  status: 'ok';
  columns: string[];
  rows: Record<string, unknown>[];
  row_count: number;
  truncated: boolean;
  elapsed_ms: number;
}

export interface WidgetFailure {
  id: string;
  status: 'error';
  error: { code: string; message: string };
}

/** 一个组件的数据；失败只影响它自己。 */
export type WidgetResult = WidgetData | WidgetFailure;

export interface DashboardData {
  dashboard_id: string;
  user_id: string;
  /** 实际生效的筛选值。 */
  filters: Record<string, string | number>;
  widgets: WidgetResult[];
}

export interface DashboardRevision {
  seq: number;
  ts: string;
  actor: string;
}

/* ---------- Agent 定义 ---------- */

export interface AgentDefinitionSummary {
  id: string;
  name: string;
  description: string;
  tables: string[];
  /** 当前身份能否使用这个 agent（它的表里至少有一张可读）。 */
  accessible: boolean;
  example_count: number;
  trusted_asset_count: number;
  benchmark_count: number;
}

export interface Join {
  left: string;
  right: string;
}

export interface KnowledgeStore {
  synonyms: Record<string, string>;
  joins: Join[];
  sql_expressions: Record<string, string>;
  column_values: Record<string, string[]>;
}

export interface ExampleSql {
  question: string;
  sql: string;
}

export interface TrustedAssetParam {
  name: string;
  type: string;
  required: boolean;
}

export interface TrustedAsset {
  name: string;
  description: string;
  parameters: TrustedAssetParam[];
  sql: string;
}

export interface Benchmark {
  question: string;
  expected_sql: string | null;
}

export interface AgentDefinition {
  id: string;
  name: string;
  description: string;
  tables: string[];
  knowledge_store: KnowledgeStore;
  instructions: string;
  example_sql: ExampleSql[];
  trusted_assets: TrustedAsset[];
  benchmarks: Benchmark[];
}

export interface AgentDefinitionDetail extends AgentDefinition {
  accessible: boolean;
}

export interface AgentDraft {
  id: string;
  owner: string;
  agent_id: string;
  page: string;
  definition: AgentDefinition;
  created_at: string;
  updated_at: string;
}

/** 后端校验失败时给出的字段级错误。 */
export interface FieldError {
  loc: (string | number)[];
  message: string;
  type: string;
}

export type EvaluationStatus = 'running' | 'completed' | 'failed';

export interface EvaluationSummary {
  id: string;
  agent_id: string;
  agent_name: string;
  user_id: string;
  status: EvaluationStatus;
  total: number;
  completed: number;
  passed: number;
  accuracy: number;
  error: string | null;
  as_of?: string | null;
  started_at: string;
  finished_at: string | null;
}

export interface BenchmarkResult {
  question: string;
  passed: boolean;
  generated_sql: string | null;
  detail: string;
  error: string | null;
  columns: string[];
  rows: unknown[][];
  row_count: number;
  expected_columns: string[];
  expected_rows: unknown[][];
  expected_row_count: number;
}

export interface Evaluation extends EvaluationSummary {
  results: BenchmarkResult[];
}

/* ---------- 治理 ---------- */

export interface PolicyUser {
  groups: string[];
}

export interface RowFilter {
  table: string;
  sql: string;
}

export interface ColumnMask {
  table: string;
  column: string;
  sql: string;
}

export interface PolicyGroup {
  tables: string[];
  row_filters: RowFilter[];
  column_masks: ColumnMask[];
}

export interface PolicyDocument {
  users: Record<string, PolicyUser>;
  groups: Record<string, PolicyGroup>;
}

export interface PolicyEnvelope {
  /** 演示级策略：未接入真实认证。 */
  demo: boolean;
  notice: string;
  policy: PolicyDocument;
}

export interface PolicyEffect {
  user_id: string;
  groups: string[];
  table: string;
  allowed: boolean;
  row_filter: string | null;
  masked_columns: Record<string, string>;
}

/* ---------- 审计 ---------- */

export type ActorKind = 'user' | 'genie-code';
export type AuditResult = 'success' | 'failure';

export interface AuditEntry {
  id: string;
  ts: string;
  actor: { kind: ActorKind; user_id: string };
  action: string;
  resource: ResourceRef | null;
  result: AuditResult;
  summary: string;
}

export interface AuditFilters {
  actor_kind?: ActorKind;
  user_id?: string;
  resource_type?: string;
  result?: AuditResult;
  limit?: number;
}

/* ---------- 问数（对话流 API，真实接口） ---------- */

export type ChatEntry = 'one' | 'agent';
export type ChatMode = 'chat' | 'agent';
export type TurnStatus = 'running' | 'completed' | 'failed' | 'stopped';

export interface ChatSessionSummary {
  id: string;
  title: string;
  entry: ChatEntry;
  agent_id: string | null;
  agent_name: string | null;
  mode: ChatMode;
  created_at: string;
  updated_at: string;
  message_count: number;
}

/** 每个流事件都带序号与所属轮次标识；`type` 与 SSE 的事件名一致。 */
interface ChatEventBase {
  seq: number;
  message_id: string;
}

export type ChatTextEvent = ChatEventBase & { type: 'text'; text: string };
export type ChatAgentEvent = ChatEventBase & { type: 'agent'; agent_id: string; name: string };
export type ChatDelegationFailedEvent = ChatEventBase & {
  type: 'delegation_failed';
  agent_id: string;
};
export type ChatSqlCallEvent = ChatEventBase & {
  type: 'sql_call';
  tool: string;
  sql: string;
  asset: string;
  params: Record<string, unknown>;
};
export type ChatSqlResultEvent = ChatEventBase & {
  type: 'sql_result';
  sql: string;
  columns: string[];
  rows: Record<string, unknown>[];
  row_count: number;
  truncated: boolean;
  error: string | null;
};
export type ChatErrorEvent = ChatEventBase & { type: 'error'; message: string };

export type ChatEvent =
  | ChatTextEvent
  | ChatAgentEvent
  | ChatDelegationFailedEvent
  | ChatSqlCallEvent
  | ChatSqlResultEvent
  | ChatErrorEvent;

/** 一轮问答：问题、所用身份、状态、事件日志、最终回答与错误。 */
export interface ChatTurn {
  id: string;
  question: string;
  user_id: string;
  status: TurnStatus;
  events: ChatEvent[];
  answer: string;
  error: string | null;
  created_at: string;
  completed_at: string | null;
}

export interface ChatSessionDetail extends ChatSessionSummary {
  owner: string;
  messages: ChatTurn[];
}

/* ---------- Genie Code（真实接口） ---------- */

export interface ResourceRef {
  type: string;
  id: string | null;
}

export type CodePage = 'chat' | 'sql' | 'dashboards' | 'catalog' | 'agents' | 'governance';

export interface CodePageContext {
  page: CodePage;
  title?: string;
  selection?: { type: string; id: string };
  summary?: Record<string, unknown>;
}

export type CodeStepStatus =
  'running' | 'done' | 'failed' | 'pending_confirmation' | 'cancelled' | 'undone';

export interface CodeStepChange {
  kind: string;
  id: string;
  tag: string;
}

/** Genie Code 调用的一次动作。 */
export interface CodeStep {
  id: string;
  action: string;
  page: string;
  params: Record<string, unknown>;
  destructive: boolean;
  status: CodeStepStatus;
  summary: string;
  error: string | null;
  affected: ResourceRef[];
  changes: CodeStepChange[];
  undoable: boolean;
  /** 动作返回的数据，页面据此更新自己的内容；结果过大时为空。 */
  result: Record<string, unknown> | null;
}

export type CodeEvent =
  | { seq: number; message_id: string; type: 'text'; text: string }
  | { seq: number; message_id: string; type: 'step'; step: CodeStep }
  | { seq: number; message_id: string; type: 'state_changed'; resources: ResourceRef[] }
  | { seq: number; message_id: string; type: 'error'; message: string };

export interface CodeTurn {
  id: string;
  text: string;
  page: CodePage;
  context: CodePageContext;
  user_id: string;
  status: TurnStatus;
  events: CodeEvent[];
  steps: CodeStep[];
  error: string | null;
  created_at: string;
  completed_at: string | null;
}

/** 每个用户一份 Genie Code 对话。 */
export interface CodeConversation {
  id: string;
  owner: string;
  created_at: string;
  updated_at: string;
  messages: CodeTurn[];
}

export interface CodeStepResolution {
  step: CodeStep;
  changed: ResourceRef[];
}

/* ---------- 动作清单（真实接口） ---------- */

export interface ActionDescription {
  name: string;
  page: string;
  description: string;
  params_schema: Record<string, unknown>;
  destructive: boolean;
  mutates: boolean;
}
