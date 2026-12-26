import type {
  AgentDefinition,
  AgentSummary,
  ChatSessionSummary,
  OpenedChat,
  TableDetail,
  TableSummary,
} from '@/lib/api';
import {
  errorResponse,
  type FetchHandler,
  type FetchStub,
  installFetch,
  jsonResponse,
  type RecordedRequest,
} from '@/test/api-stub';
import {
  type QueryRunner,
  SAMPLE_DEFINITIONS,
  type WorkspaceBackend,
  workspaceHandler,
} from '@/test/workspace-backend';

/**
 * 目录用例的网络桩：在共享的工作区桩外面补上目录页需要的行为——
 * 按身份过滤表、无权表返回 403、样例按身份做行过滤与列掩码、记住「去问数」新建的会话。
 * 只替换网络层；页面、hooks 与状态逻辑跑的是真实代码。
 */

const DEFAULT_AGENTS: readonly AgentSummary[] = [
  { id: 'sales', name: '销售分析', description: '订单与客户' },
];

/** 「去问数」按 agent 列表建会话；定义里其余字段沿用示例 agent。 */
function definitionOf(agent: AgentSummary): AgentDefinition {
  return {
    ...SAMPLE_DEFINITIONS[0],
    id: agent.id,
    name: agent.name,
    description: agent.description,
  };
}

function detail(
  name: string,
  comment: string,
  columns: readonly (readonly [string, string, string | null])[],
): TableDetail {
  const [schema, table] = name.split('.');
  return {
    name,
    schema,
    table,
    comment,
    column_count: columns.length,
    columns: columns.map(([column, type, columnComment]) => ({
      name: column,
      type,
      comment: columnComment,
    })),
  };
}

export const CATALOG_TABLES: readonly TableDetail[] = [
  detail('sales.orders', '订单明细', [
    ['id', 'BIGINT', '订单号'],
    ['customer_id', 'BIGINT', '下单客户'],
    ['amount', 'DECIMAL', '金额'],
    ['order_date', 'DATE', null],
  ]),
  detail('sales.customers', '客户主数据', [
    ['id', 'BIGINT', '客户号'],
    ['name', 'VARCHAR', '客户名称'],
    ['phone', 'VARCHAR', '联系电话'],
  ]),
  detail('ops.events', '系统事件', [
    ['id', 'BIGINT', null],
    ['kind', 'VARCHAR', null],
  ]),
];

const SAMPLE_ROWS: Record<string, readonly Record<string, unknown>[]> = {
  'sales.orders': [
    { id: 1, customer_id: 7, amount: 128.5, order_date: '2026-12-01' },
    { id: 2, customer_id: 8, amount: 64, order_date: '2026-12-02' },
  ],
  'sales.customers': [
    { id: 7, name: '华东客户', phone: '13800000000' },
    { id: 8, name: '华南客户', phone: '13900000000' },
  ],
  'ops.events': [{ id: 1, kind: 'login' }],
};

/** 样例行经 guard 读取：bob 只看到华东客户，联系电话脱敏。 */
export const sampleRunner: QueryRunner = (sql, userId) => {
  const name = /FROM\s+([\w.]+)/i.exec(sql)?.[1] ?? '';
  const all = SAMPLE_ROWS[name] ?? [];
  const rows =
    userId === 'bob' && name === 'sales.customers'
      ? all.slice(0, 1).map((row) => ({ ...row, phone: '***' }))
      : [...all];
  return { columns: Object.keys(all[0] ?? {}), rows };
};

function mentions(table: TableDetail, needle: string): boolean {
  return (
    table.name.toLowerCase().includes(needle) ||
    (table.comment ?? '').toLowerCase().includes(needle) ||
    table.columns.some(
      (column) =>
        column.name.toLowerCase().includes(needle) ||
        (column.comment ?? '').toLowerCase().includes(needle),
    )
  );
}

export interface CatalogBackendOptions {
  /** `GET /api/v1/agents` 的返回；默认一个可访问的 agent。 */
  agents?: readonly AgentSummary[];
  /** 当前身份能否读取一张表；默认都能。 */
  readable?: (userId: string, table: string) => boolean;
  /** 故障注入：返回响应时该请求不再走正常逻辑。 */
  fault?: (request: RecordedRequest) => Response | undefined;
}

export interface CatalogTestBackend {
  stub: FetchStub;
  /** 请求处理函数；别的桩（例如 Genie Code 的）可以把它当作兜底。 */
  handler: FetchHandler;
  workspace: WorkspaceBackend;
  /** 「去问数」新建的会话。 */
  sessions: Map<string, ChatSessionSummary>;
}

export function catalogBackend(options: CatalogBackendOptions = {}): CatalogTestBackend {
  const workspace = workspaceHandler({
    tables: CATALOG_TABLES,
    queries: [],
    run: sampleRunner,
    definitions: (options.agents ?? DEFAULT_AGENTS).map(definitionOf),
  });
  const readable = options.readable ?? (() => true);
  const sessions = new Map<string, ChatSessionSummary>();

  const own = (request: RecordedRequest): Response | undefined => {
    const { method, path } = request;
    const userId = request.userId ?? 'alice';
    if (path === '/api/v1/agents') {
      return jsonResponse(options.agents ?? DEFAULT_AGENTS);
    }
    if (path === '/api/v1/catalog/tables' && method === 'GET') {
      const needle = (request.search.get('q') ?? '').trim().toLowerCase();
      const tables: TableSummary[] = workspace.tables
        .filter((table) => readable(userId, table.name))
        .filter((table) => !needle || mentions(table, needle))
        .map(({ columns: _columns, ...summary }) => summary);
      return jsonResponse({ tables });
    }
    const item = /^\/api\/v1\/catalog\/tables\/([^/]+)(?:\/(?:sample|questions|ask))?$/.exec(path);
    if (item && !readable(userId, item[1])) {
      return errorResponse(403, 'FORBIDDEN', `no access to table ${item[1]}`);
    }
    if (path === '/api/v1/chat/sessions' && method === 'GET') {
      return jsonResponse([...sessions.values()]);
    }
    const session = /^\/api\/v1\/chat\/sessions\/([^/]+)$/.exec(path);
    if (session && method === 'GET') {
      const found = sessions.get(session[1]);
      return found
        ? jsonResponse({ ...found, owner: userId, messages: [] })
        : errorResponse(404, 'NOT_FOUND', `unknown chat session: ${session[1]}`);
    }
    return undefined;
  };

  const handler: FetchHandler = async (request) => {
    const injected = options.fault?.(request);
    if (injected) {
      return injected;
    }
    const handled = own(request);
    if (handled) {
      return handled;
    }
    const response = await workspace.handler(request);
    if (!response) {
      return errorResponse(404, 'NOT_FOUND', `unexpected ${request.method} ${request.path}`);
    }
    if (request.path.endsWith('/ask') && response.ok) {
      const body = (await response.clone().json()) as OpenedChat;
      sessions.set(body.session.id, body.session);
    }
    return response;
  };

  return { stub: installFetch(handler), handler, workspace, sessions };
}
