import type { QueryHistoryEntry, SavedQuery } from '@/lib/api';
import {
  errorResponse,
  type FetchHandler,
  type FetchStub,
  installFetch,
  type RecordedRequest,
} from '@/test/api-stub';
import {
  type QueryRunner,
  table,
  type WorkspaceBackend,
  workspaceHandler,
} from '@/test/workspace-backend';

/**
 * SQL 工作区用例的网络桩：在共享的工作区桩外面补上执行查询需要的行为——
 * 按语句拦截执行（拒绝、无权、数据库报错、截断、挂起），并像后端那样把失败的尝试也记进历史。
 * 只替换网络层；页面、hooks 与状态逻辑跑的是真实代码。
 */

export const SQL_TABLES = [
  table(
    'sales.orders',
    { id: 'BIGINT', customer_id: 'BIGINT', amount: 'DECIMAL', order_date: 'DATE' },
    '订单明细',
  ),
  table('sales.customers', { id: 'BIGINT', name: 'VARCHAR', phone: 'VARCHAR' }, '客户主数据'),
];

export const SAVED_QUERIES: readonly SavedQuery[] = [
  {
    id: 'q-monthly-revenue',
    name: '月度营收',
    sql: "SELECT strftime(order_date, '%Y-%m') AS month, SUM(amount) AS revenue FROM sales.orders GROUP BY 1",
    owner: 'alice',
    created_at: '2026-12-20T09:30:00.000000Z',
    updated_at: '2026-12-20T09:30:00.000000Z',
  },
  {
    id: 'q-east-customers',
    name: '华东客户',
    sql: 'SELECT id, name FROM sales.customers',
    owner: 'bob',
    created_at: '2026-12-21T09:30:00.000000Z',
    updated_at: '2026-12-21T09:30:00.000000Z',
  },
];

/** alice 看到两个大区，bob 只看到 east。 */
export const sqlRunner: QueryRunner = (_sql, userId) => ({
  columns: ['region', 'orders'],
  rows:
    userId === 'bob'
      ? [{ region: 'east', orders: 3 }]
      : [
          { region: 'east', orders: 52 },
          { region: 'west', orders: 31 },
        ],
});

export interface SqlBackendOptions {
  /**
   * 拦截一次执行：给出响应时该请求不再走正常逻辑；返回 undefined（或等待后返回 undefined）走正常逻辑。
   */
  execute?: (
    sql: string,
    request: RecordedRequest,
  ) => Response | Promise<Response | undefined> | undefined;
  /** 故障注入：返回响应时该请求不再走正常逻辑。 */
  fault?: (request: RecordedRequest) => Response | undefined;
}

export interface SqlTestBackend {
  stub: FetchStub;
  /** 请求处理函数；别的桩（例如 Genie Code 的）可以把它当作兜底。 */
  handler: FetchHandler;
  workspace: WorkspaceBackend;
}

/** 后端把被拒绝与失败的尝试也记进历史；这里照同样的形状补上。 */
async function recordExecution(
  history: QueryHistoryEntry[],
  sql: string,
  userId: string,
  response: Response,
): Promise<void> {
  const body = (await response.clone().json()) as {
    id?: string;
    row_count?: number;
    elapsed_ms?: number;
    executed_at?: string;
    error?: { code?: string; message?: string };
  };
  const now = new Date().toISOString();
  const entry: QueryHistoryEntry = response.ok
    ? {
        id: body.id ?? `h-${history.length + 1}`,
        sql,
        user_id: userId,
        status: 'succeeded',
        row_count: body.row_count ?? 0,
        elapsed_ms: body.elapsed_ms ?? 0,
        error: null,
        executed_at: body.executed_at ?? now,
        created_at: now,
        updated_at: now,
      }
    : {
        id: `h-${history.length + 1}`,
        sql,
        user_id: userId,
        status: body.error?.code === 'QUERY_REJECTED' ? 'rejected' : 'failed',
        row_count: 0,
        elapsed_ms: 1,
        error: body.error?.message ?? 'error',
        executed_at: now,
        created_at: now,
        updated_at: now,
      };
  history.unshift(entry);
}

export function sqlBackend(options: SqlBackendOptions = {}): SqlTestBackend {
  const workspace = workspaceHandler({
    tables: SQL_TABLES,
    queries: SAVED_QUERIES,
    run: sqlRunner,
  });

  const handler: FetchHandler = async (request) => {
    const injected = options.fault?.(request);
    if (injected) {
      return injected;
    }
    if (request.path === '/api/v1/queries/execute' && request.method === 'POST') {
      const sql = String((request.body as { sql?: unknown } | undefined)?.sql ?? '');
      const custom = await options.execute?.(sql, request);
      if (custom) {
        await recordExecution(workspace.history, sql, request.userId ?? 'alice', custom);
        return custom;
      }
    }
    const response = await workspace.handler(request);
    return (
      response ?? errorResponse(404, 'NOT_FOUND', `unexpected ${request.method} ${request.path}`)
    );
  };

  return { stub: installFetch(handler), handler, workspace };
}
