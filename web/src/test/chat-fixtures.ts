import type {
  ChatEvent,
  ChatSessionDetail,
  ChatSessionSummary,
  ChatTurn,
  CodeStep,
  CodeTurn,
} from '@/lib/api';

/** 按后端契约构造的测试数据；字段名与 `src/genie/chat/service.py`、`code/agent.py` 一致。 */

export function sessionSummary(
  overrides: Partial<ChatSessionSummary> & Pick<ChatSessionSummary, 'id'>,
): ChatSessionSummary {
  return {
    title: '',
    entry: 'agent',
    agent_id: 'sales',
    agent_name: '销售分析',
    mode: 'chat',
    created_at: '2026-12-20T09:00:00.000000Z',
    updated_at: '2026-12-20T09:00:00.000000Z',
    message_count: 0,
    ...overrides,
  };
}

export function chatTurn(overrides: Partial<ChatTurn> & Pick<ChatTurn, 'id'>): ChatTurn {
  return {
    question: '各地区客户数',
    user_id: 'alice',
    status: 'completed',
    events: [],
    answer: '',
    error: null,
    created_at: '2026-12-20T09:00:00.000000Z',
    completed_at: '2026-12-20T09:00:01.000000Z',
    ...overrides,
  };
}

export function sessionDetail(
  summary: ChatSessionSummary,
  messages: ChatTurn[],
): ChatSessionDetail {
  return { ...summary, owner: 'alice', messages };
}

/** 事件带上序号与轮次标识，与后端 `StreamedTurn.record` 写出的形状一致。 */
type ChatEventBody = ChatEvent extends infer E
  ? E extends ChatEvent
    ? Omit<E, 'seq' | 'message_id'>
    : never
  : never;

export function chatEvent(messageId: string, seq: number, event: ChatEventBody): ChatEvent {
  return { seq, message_id: messageId, ...event } as ChatEvent;
}

export function sqlResultEvent(
  messageId: string,
  seq: number,
  overrides: Partial<Extract<ChatEvent, { type: 'sql_result' }>> = {},
): Extract<ChatEvent, { type: 'sql_result' }> {
  return {
    seq,
    message_id: messageId,
    type: 'sql_result',
    sql: 'SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1',
    columns: ['region', 'n'],
    rows: [
      { region: 'east', n: 52 },
      { region: 'west', n: 31 },
    ],
    row_count: 2,
    truncated: false,
    error: null,
    ...overrides,
  };
}

export function codeStep(overrides: Partial<CodeStep> & Pick<CodeStep, 'id'>): CodeStep {
  return {
    action: 'dashboard.rename',
    page: 'dashboards',
    params: { title: '新名字' },
    destructive: false,
    status: 'running',
    summary: '',
    error: null,
    affected: [],
    changes: [],
    undoable: false,
    result: null,
    ...overrides,
  };
}

export function codeTurn(overrides: Partial<CodeTurn> & Pick<CodeTurn, 'id'>): CodeTurn {
  return {
    text: '帮我改名',
    page: 'dashboards',
    context: { page: 'dashboards' },
    user_id: 'alice',
    status: 'completed',
    events: [],
    steps: [],
    error: null,
    created_at: '2026-12-20T09:00:00.000000Z',
    completed_at: '2026-12-20T09:00:01.000000Z',
    ...overrides,
  };
}
