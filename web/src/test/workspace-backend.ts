import type {
  AgentDefinition,
  AgentDefinitionSummary,
  AgentDraft,
  AuditEntry,
  AuditFilters,
  ColumnMeta,
  Dashboard,
  DashboardData,
  DashboardFilter,
  DashboardRevision,
  DashboardSummary,
  DashboardWidget,
  Evaluation,
  PolicyDocument,
  PolicyEffect,
  PolicyEnvelope,
  QueryHistoryEntry,
  QueryResult,
  SavedQuery,
  SqlDraft,
  TableDetail,
  TableSample,
  WidgetResult,
} from '@/lib/api';
import {
  errorResponse,
  type FetchHandler,
  type FetchStub,
  installFetch,
  jsonResponse,
  type RecordedRequest,
} from './api-stub';

/**
 * 内存里的工作区接口：数据目录、SQL 工作区、仪表盘、Agent 定义、治理与审计，
 * 以及问数页把结果留在仪表盘上、生成追问的动作。
 *
 * 形状按后端契约给出（`src/genie/api/routers/*.py`）：列表类接口用 `{"<资源>": [...]}`
 * 包一层，详情直接返回对象，删除返回 204，失败返回统一的错误体。
 * 它只桩网络层：页面、hooks 与状态逻辑跑的是真实代码。
 */

const BASE_TIME = Date.parse('2026-12-25T00:00:00.000Z');
const NOTICE = '演示级身份体系：策略编辑未接入真实认证，任何用户都可以编辑策略。';

export interface QueryRows {
  columns: string[];
  rows: Record<string, unknown>[];
}

/** 一条 SQL 的执行结果。 */
export type QueryRunner = (sql: string, userId: string) => QueryRows;

/** 默认的执行结果：按语句里的别名给一行数字，够页面把结果画出来。 */
export const defaultRunner: QueryRunner = (sql) => {
  const aliases = [...sql.matchAll(/\bAS\s+"?([a-z_][a-z0-9_]*)"?/gi)].map((match) => match[1]);
  const columns = aliases.length > 0 ? aliases : ['value'];
  const row: Record<string, unknown> = {};
  for (const column of columns) {
    row[column] = /count\(/i.test(sql)
      ? 52
      : /sum\(/i.test(sql)
        ? 128_430.5
        : /avg\(/i.test(sql)
          ? 2_469.8
          : 1;
  }
  return { columns, rows: [row] };
};

export interface WorkspaceData {
  tables?: readonly TableDetail[];
  queries?: readonly SavedQuery[];
  dashboards?: readonly Dashboard[];
  definitions?: readonly AgentDefinition[];
  policy?: PolicyDocument;
  audit?: readonly AuditEntry[];
  /** SQL 的执行结果；默认 `defaultRunner`。 */
  run?: QueryRunner;
  /** 某个组件取数失败时返回的错误。 */
  widgetError?: (widget: DashboardWidget) => { code: string; message: string } | undefined;
  /** 推荐问题（表推荐、问数追问）。 */
  questions?: readonly string[];
  /** `POST /chat/followups` 的追问；默认与推荐问题相同。 */
  followups?: readonly string[];
  /** 当前身份能否使用某个 agent；默认都能。 */
  accessible?: (definition: AgentDefinition) => boolean;
}

export type PartialHandler = (request: RecordedRequest) => Response | undefined;

/** 依次询问各个处理函数，第一个给出响应的生效。 */
export function firstOf(...handlers: (PartialHandler | FetchHandler)[]): FetchHandler {
  return (request) => {
    for (const handler of handlers) {
      const response = handler(request);
      if (response) {
        return response;
      }
    }
    return errorResponse(404, 'NOT_FOUND', `unexpected ${request.method} ${request.path}`);
  };
}

export function table(
  name: string,
  columns: Record<string, string>,
  comment: string | null = null,
): TableDetail {
  const [schema, tableName] = name.split('.');
  const list: ColumnMeta[] = Object.entries(columns).map(([column, type]) => ({
    name: column,
    type,
    comment: null,
  }));
  return { name, schema, table: tableName, comment, column_count: list.length, columns: list };
}

export const SAMPLE_TABLES: readonly TableDetail[] = [
  table(
    'sales.orders',
    {
      id: 'BIGINT',
      customer_id: 'BIGINT',
      product_id: 'BIGINT',
      order_date: 'DATE',
      amount: 'DECIMAL',
    },
    '订单明细',
  ),
  table(
    'sales.customers',
    { id: 'BIGINT', name: 'VARCHAR', region: 'VARCHAR', tier: 'VARCHAR', phone: 'VARCHAR' },
    '客户主数据',
  ),
  table(
    'sales.products',
    { id: 'BIGINT', name: 'VARCHAR', category: 'VARCHAR', price: 'DECIMAL' },
    '商品目录',
  ),
];

export const REGION_FILTER: DashboardFilter = {
  name: 'region',
  label: '大区',
  type: 'text',
  options: ['east', 'west', 'north', 'south'],
  default: null,
};

export const SAMPLE_DASHBOARDS: readonly Dashboard[] = [
  {
    id: 'sample-sales-overview',
    title: '销售总览',
    owner: 'system',
    filters: [REGION_FILTER],
    widgets: [
      {
        id: 'orders',
        title: '订单数',
        type: 'metric',
        sql: 'SELECT COUNT(*) AS n FROM sales.orders',
        mapping: { value: 'n' },
        layout: { x: 0, y: 0, w: 3, h: 2 },
      },
      {
        id: 'by-region',
        title: '各区客户数',
        type: 'bar',
        sql: 'SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1',
        mapping: { x: 'region', y: 'n' },
        layout: { x: 3, y: 0, w: 9, h: 4 },
      },
    ],
    created_at: '2026-12-24T00:00:00.000000Z',
    updated_at: '2026-12-24T00:00:00.000000Z',
  },
];

export const SAMPLE_QUERIES: readonly SavedQuery[] = [
  {
    id: 'q-monthly-revenue',
    name: '月度营收',
    sql: "SELECT strftime(order_date, '%Y-%m') AS month, SUM(amount) AS revenue FROM sales.orders GROUP BY 1",
    owner: 'alice',
    created_at: '2026-12-20T09:30:00.000000Z',
    updated_at: '2026-12-20T09:30:00.000000Z',
  },
];

export const SAMPLE_DEFINITIONS: readonly AgentDefinition[] = [
  {
    id: 'sales',
    name: '销售分析',
    description: '订单、客户与商品的分析',
    tables: ['sales.orders', 'sales.customers', 'sales.products'],
    knowledge_store: { synonyms: {}, joins: [], sql_expressions: {}, column_values: {} },
    instructions: '',
    example_sql: [{ question: '客户数', sql: 'SELECT COUNT(*) FROM sales.customers' }],
    trusted_assets: [],
    benchmarks: [{ question: '客户总数', expected_sql: 'SELECT COUNT(*) FROM sales.customers' }],
  },
];

export const SAMPLE_POLICY: PolicyDocument = {
  users: {
    alice: { groups: ['sales_all'] },
    bob: { groups: ['sales_east'] },
    carol: { groups: ['sales_east', 'vip'] },
    dave: { groups: ['no_access'] },
  },
  groups: {
    sales_all: { tables: ['sales.*'], row_filters: [], column_masks: [] },
    sales_east: {
      tables: ['sales.orders', 'sales.customers', 'sales.products'],
      row_filters: [{ table: 'sales.customers', sql: "region = 'east'" }],
      column_masks: [{ table: 'sales.customers', column: 'phone', sql: "'***'" }],
    },
    vip: {
      tables: ['sales.customers'],
      row_filters: [{ table: 'sales.customers', sql: "tier = 'A'" }],
      column_masks: [],
    },
    no_access: { tables: [], row_filters: [], column_masks: [] },
  },
};

export const SAMPLE_AUDIT: readonly AuditEntry[] = [
  {
    id: 'a1',
    ts: '2026-12-25T01:00:00.000000Z',
    actor: { kind: 'genie-code', user_id: 'alice' },
    action: 'dashboard.add_widget',
    resource: { type: 'dashboard', id: 'sample-sales-overview' },
    result: 'success',
    summary: '添加组件 订单数',
  },
  {
    id: 'a2',
    ts: '2026-12-25T00:30:00.000000Z',
    actor: { kind: 'user', user_id: 'bob' },
    action: 'sql.run',
    resource: null,
    result: 'failure',
    summary: '只允许只读查询',
  },
];

export interface WorkspaceBackend {
  handler: PartialHandler;
  stub: FetchStub;
  tables: TableDetail[];
  queries: SavedQuery[];
  dashboards: Dashboard[];
  definitions: AgentDefinition[];
  policy: PolicyDocument;
  audit: AuditEntry[];
  history: QueryHistoryEntry[];
  /** 草稿：SQL 工作区的一条（`sql-<用户>`）与 Agent 构建器里每个 agent 的一条；测试可以直接改。 */
  drafts: Map<string, AgentDraft | SqlDraft>;
  evaluations: Evaluation[];
}

const stamp = (offsetMs: number): string => new Date(BASE_TIME + offsetMs).toISOString();

/** 只处理工作区的接口；不是自己的路径返回 undefined，交给别的处理函数。 */
export function workspaceHandler(data: WorkspaceData = {}): WorkspaceBackend {
  const tables = (data.tables ?? SAMPLE_TABLES).map((item) => ({ ...item }));
  const queries = (data.queries ?? SAMPLE_QUERIES).map((item) => ({ ...item }));
  const dashboards = (data.dashboards ?? SAMPLE_DASHBOARDS).map((item) => ({ ...item }));
  const definitions = (data.definitions ?? SAMPLE_DEFINITIONS).map((item) => ({ ...item }));
  const policy: PolicyDocument = structuredClone(data.policy ?? SAMPLE_POLICY);
  const audit = (data.audit ?? SAMPLE_AUDIT).map((item) => ({ ...item }));
  const run = data.run ?? defaultRunner;
  const questions = data.questions ?? ['有多少订单？', '各地区客户数？', '最近下单的客户？'];
  const accessible = data.accessible ?? (() => true);
  const history: QueryHistoryEntry[] = [];
  const drafts = new Map<string, AgentDraft | SqlDraft>();
  const evaluations: Evaluation[] = [];
  // 改过、因而可以撤销的仪表盘。
  const undoable = new Set<string>();
  let clock = 0;
  let counter = 0;
  const tick = (): string => {
    clock += 1000;
    return stamp(clock);
  };
  const nextId = (prefix: string): string => {
    counter += 1;
    return `${prefix}-${counter}`;
  };
  const notFound = (what: string, id: string): Response =>
    errorResponse(404, 'NOT_FOUND', `unknown ${what}: ${id}`);
  const forbidden = (verb: string): Response =>
    errorResponse(403, 'FORBIDDEN', `只有创建者可以${verb}这个查询`);

  const summaryOf = (dashboard: Dashboard): DashboardSummary => ({
    id: dashboard.id,
    title: dashboard.title,
    owner: dashboard.owner,
    widget_count: dashboard.widgets.length,
    created_at: dashboard.created_at,
    updated_at: dashboard.updated_at,
  });

  /** 往仪表盘末尾追加一个组件；调用方负责记账（更新时间与可撤销）。 */
  const appendWidget = (dashboard: Dashboard, body: Record<string, unknown>): DashboardWidget => {
    const widget: DashboardWidget = {
      id: nextId('w'),
      title: String(body.title),
      type: body.type as DashboardWidget['type'],
      sql: String(body.sql),
      mapping: (body.mapping ?? {}) as Record<string, string>,
      layout: (body.layout as DashboardWidget['layout'] | undefined) ?? {
        x: 0,
        y: dashboard.widgets.reduce(
          (bottom, item) => Math.max(bottom, item.layout.y + item.layout.h),
          0,
        ),
        w: 6,
        h: 4,
      },
    };
    dashboard.widgets.push(widget);
    return widget;
  };
  const definitionSummary = (definition: AgentDefinition): AgentDefinitionSummary => ({
    id: definition.id,
    name: definition.name,
    description: definition.description,
    tables: definition.tables,
    accessible: accessible(definition),
    example_count: definition.example_sql.length,
    trusted_asset_count: definition.trusted_assets.length,
    benchmark_count: definition.benchmarks.length,
  });
  const envelope = (): PolicyEnvelope => ({ demo: true, notice: NOTICE, policy });
  const effectOf = (userId: string, tableName: string): PolicyEffect | undefined => {
    const user = policy.users[userId];
    if (!user) {
      return undefined;
    }
    const groups = user.groups.map((name) => policy.groups[name]).filter(Boolean);
    const allowed = groups.some((group) =>
      group.tables.some((pattern) => new RegExp(`^${pattern.replace('*', '.*')}$`).test(tableName)),
    );
    const rowFilter = groups
      .flatMap((group) => group.row_filters)
      .find((filter) => filter.table === tableName);
    const masked: Record<string, string> = {};
    for (const group of groups) {
      for (const mask of group.column_masks) {
        if (mask.table === tableName) {
          masked[mask.column] = mask.sql;
        }
      }
    }
    return {
      user_id: userId,
      groups: [...user.groups],
      table: tableName,
      allowed,
      row_filter: allowed && rowFilter ? `(${rowFilter.sql})` : null,
      masked_columns: allowed ? masked : {},
    };
  };

  const handler: PartialHandler = (request) => {
    const { method, path } = request;
    const body = (request.body ?? {}) as Record<string, unknown>;

    // --- 数据目录 ---------------------------------------------------------
    if (path === '/api/v1/catalog/tables' && method === 'GET') {
      const needle = (request.search.get('q') ?? '').trim().toLowerCase();
      const found = tables.filter(
        (item) =>
          !needle ||
          item.name.toLowerCase().includes(needle) ||
          (item.comment ?? '').toLowerCase().includes(needle) ||
          item.columns.some((column) => column.name.toLowerCase().includes(needle)),
      );
      return jsonResponse({
        tables: found.map(({ columns: _columns, ...summary }) => summary),
      });
    }
    if (path === '/api/v1/catalog/completion' && method === 'GET') {
      return jsonResponse({
        tables: tables.map((item) => ({
          name: item.name,
          schema: item.schema,
          table: item.table,
          columns: item.columns.map((column) => column.name),
        })),
      });
    }
    const tableDetail = /^\/api\/v1\/catalog\/tables\/([^/]+)$/.exec(path);
    if (tableDetail && method === 'GET') {
      return tables.some((item) => item.name === tableDetail[1])
        ? jsonResponse(tables.find((item) => item.name === tableDetail[1]))
        : notFound('table', tableDetail[1]);
    }
    const tableAction = /^\/api\/v1\/catalog\/tables\/([^/]+)\/(sample|questions|ask)$/.exec(path);
    if (tableAction) {
      const item = tables.find((entry) => entry.name === tableAction[1]);
      if (!item) {
        return notFound('table', tableAction[1]);
      }
      if (tableAction[2] === 'sample' && method === 'GET') {
        const limit = Number(request.search.get('limit') ?? 20);
        const userId = request.userId ?? 'alice';
        const result = run(`SELECT * FROM ${item.name} LIMIT ${limit}`, userId);
        const sample: TableSample = {
          table: item.name,
          limit,
          columns: result.columns,
          rows: result.rows,
          row_count: result.rows.length,
          total_rows: run(`SELECT * FROM ${item.name}`, userId).rows.length,
        };
        return jsonResponse(sample);
      }
      if (tableAction[2] === 'questions' && method === 'POST') {
        return jsonResponse({ table: item.name, questions });
      }
      if (tableAction[2] === 'ask' && method === 'POST') {
        const now = tick();
        // 不指定 agent：Genie One 会话；指定了：那个 agent 的会话，未知则 404。
        const agentId = (body.agent_id as string | undefined) ?? null;
        const agent = agentId === null ? null : definitions.find((item) => item.id === agentId);
        if (agentId !== null && !agent) {
          return errorResponse(404, 'NOT_FOUND', `unknown agent: ${agentId}`);
        }
        return jsonResponse(
          {
            session: {
              id: nextId('chat'),
              title: '',
              entry: agent ? 'agent' : 'one',
              agent_id: agent?.id ?? null,
              agent_name: agent?.name ?? null,
              mode: 'chat',
              created_at: now,
              updated_at: now,
              message_count: 0,
            },
            question: body.question,
          },
          201,
        );
      }
    }

    // --- SQL 工作区 -------------------------------------------------------
    if (path === '/api/v1/queries/execute' && method === 'POST') {
      const sql = String(body.sql ?? '');
      const userId = request.userId ?? 'alice';
      const started = clock;
      const result = run(sql, userId);
      const entry: QueryHistoryEntry = {
        id: nextId('h'),
        sql,
        user_id: userId,
        status: 'succeeded',
        row_count: result.rows.length,
        elapsed_ms: 3,
        error: null,
        executed_at: tick(),
        created_at: stamp(started),
        updated_at: stamp(started),
      };
      history.unshift(entry);
      const queryResult: QueryResult = {
        id: entry.id,
        sql,
        columns: result.columns,
        rows: result.rows,
        row_count: result.rows.length,
        truncated: false,
        elapsed_ms: entry.elapsed_ms,
        user_id: userId,
        executed_at: entry.executed_at,
      };
      return jsonResponse(queryResult);
    }
    if (path === '/api/v1/queries/generate' && method === 'POST') {
      return jsonResponse({
        sql: `SELECT COUNT(*) AS n FROM sales.orders -- ${String(body.instruction ?? '')}`,
        explanation: '按要求生成',
      });
    }
    if (path === '/api/v1/queries/history') {
      // 历史按身份隔离：列表只给当前身份自己的记录，清空也只清自己的。
      const actor = request.userId ?? 'alice';
      if (method === 'GET') {
        const limit = Number(request.search.get('limit') ?? 50);
        const own = history.filter((entry) => entry.user_id === actor);
        return jsonResponse({ entries: own.slice(0, limit) });
      }
      if (method === 'DELETE') {
        for (let index = history.length - 1; index >= 0; index -= 1) {
          if (history[index].user_id === actor) {
            history.splice(index, 1);
          }
        }
        return new Response(null, { status: 204 });
      }
    }
    if (path === '/api/v1/queries/draft') {
      const id = `sql-${request.userId ?? 'alice'}`;
      if (method === 'GET') {
        return jsonResponse({ draft: drafts.get(id) ?? null });
      }
      if (method === 'PUT') {
        const now = tick();
        const draft: SqlDraft = {
          id,
          owner: request.userId ?? 'alice',
          page: 'sql',
          sql: String(body.sql ?? ''),
          created_at: drafts.get(id)?.created_at ?? now,
          updated_at: now,
        };
        drafts.set(id, draft);
        return jsonResponse({ draft });
      }
    }
    if (path === '/api/v1/queries') {
      if (method === 'GET') {
        return jsonResponse({ queries });
      }
      if (method === 'POST') {
        if (queries.some((item) => item.name === body.name)) {
          return errorResponse(409, 'NAME_TAKEN', `名称已被占用：${String(body.name)}`);
        }
        const now = tick();
        const saved: SavedQuery = {
          id: nextId('q'),
          name: String(body.name),
          sql: String(body.sql),
          owner: request.userId ?? 'alice',
          created_at: now,
          updated_at: now,
        };
        queries.unshift(saved);
        return jsonResponse(saved, 201);
      }
    }
    // --- 把一条结果留在仪表盘上（问数页、SQL 工作区） ------------------------
    // 与后端一致：这两条路由声明在 `/queries/{query_id}` 之前，否则
    // `POST /queries/dashboards` 会被当成 id 为 dashboards 的已保存查询。
    const keptNew = /^\/api\/v1\/(?:chat|queries)\/dashboards$/.exec(path);
    if (keptNew && method === 'POST') {
      const now = tick();
      const created: Dashboard = {
        id: nextId('dash'),
        title: String(body.dashboard_title),
        owner: request.userId ?? 'alice',
        widgets: [],
        filters: [],
        created_at: now,
        updated_at: now,
      };
      dashboards.unshift(created);
      const widget = appendWidget(created, body);
      undoable.add(created.id);
      return jsonResponse({ dashboard: created, widget }, 201);
    }
    const keptWidget = /^\/api\/v1\/(?:chat|queries)\/dashboards\/([^/]+)\/widgets$/.exec(path);
    if (keptWidget && method === 'POST') {
      const dashboard = dashboards.find((item) => item.id === keptWidget[1]);
      if (!dashboard) {
        return notFound('dashboard', keptWidget[1]);
      }
      const widget = appendWidget(dashboard, body);
      dashboard.updated_at = tick();
      undoable.add(dashboard.id);
      return jsonResponse({ dashboard, widget }, 201);
    }

    const queryItem = /^\/api\/v1\/queries\/([^/]+)$/.exec(path);
    if (queryItem) {
      const saved = queries.find((item) => item.id === queryItem[1]);
      if (!saved) {
        return notFound('query', queryItem[1]);
      }
      if (method === 'GET') {
        return jsonResponse(saved);
      }
      // 已保存的查询人人可见可打开，但只有创建者能覆盖或删除。
      if (method === 'PUT') {
        if (saved.owner !== (request.userId ?? 'alice')) {
          return forbidden('修改');
        }
        if (queries.some((item) => item.name === body.name && item.id !== saved.id)) {
          return errorResponse(409, 'NAME_TAKEN', `名称已被占用：${String(body.name)}`);
        }
        saved.name = String(body.name);
        saved.sql = String(body.sql);
        saved.updated_at = tick();
        return jsonResponse(saved);
      }
      if (method === 'DELETE') {
        if (saved.owner !== (request.userId ?? 'alice')) {
          return forbidden('删除');
        }
        queries.splice(queries.indexOf(saved), 1);
        return new Response(null, { status: 204 });
      }
    }

    // --- 仪表盘 -----------------------------------------------------------
    if (path === '/api/v1/dashboards') {
      if (method === 'GET') {
        return jsonResponse({ dashboards: dashboards.map(summaryOf) });
      }
      if (method === 'POST') {
        const now = tick();
        const created: Dashboard = {
          id: nextId('dash'),
          title: String(body.title),
          owner: request.userId ?? 'alice',
          widgets: [],
          filters: [],
          created_at: now,
          updated_at: now,
        };
        dashboards.unshift(created);
        return jsonResponse(created, 201);
      }
    }
    const dashboardData = /^\/api\/v1\/dashboards\/([^/]+)\/data$/.exec(path);
    if (dashboardData && method === 'POST') {
      const dashboard = dashboards.find((item) => item.id === dashboardData[1]);
      if (!dashboard) {
        return notFound('dashboard', dashboardData[1]);
      }
      const sent = (body.filters ?? {}) as Record<string, string | number>;
      const active: Record<string, string | number> = {};
      for (const filter of dashboard.filters) {
        const value = sent[filter.name] ?? filter.default;
        if (value !== null && value !== undefined && value !== '') {
          active[filter.name] = value;
        }
      }
      const results: WidgetResult[] = dashboard.widgets.map((widget) => {
        const failure = data.widgetError?.(widget);
        if (failure) {
          return { id: widget.id, status: 'error', error: failure };
        }
        const result = run(widget.sql, request.userId ?? 'alice');
        return {
          id: widget.id,
          status: 'ok',
          columns: result.columns,
          rows: result.rows,
          row_count: result.rows.length,
          truncated: false,
          elapsed_ms: 2,
        };
      });
      const payload: DashboardData = {
        dashboard_id: dashboard.id,
        user_id: request.userId ?? 'alice',
        filters: active,
        widgets: results,
      };
      return jsonResponse(payload);
    }
    const dashboardItem = /^\/api\/v1\/dashboards\/([^/]+)$/.exec(path);
    if (dashboardItem) {
      const dashboard = dashboards.find((item) => item.id === dashboardItem[1]);
      if (!dashboard) {
        return notFound('dashboard', dashboardItem[1]);
      }
      if (method === 'GET') {
        return jsonResponse(dashboard);
      }
      if (method === 'PATCH') {
        dashboard.title = String(body.title);
        dashboard.updated_at = tick();
        undoable.add(dashboard.id);
        return jsonResponse(dashboard);
      }
      if (method === 'DELETE') {
        dashboards.splice(dashboards.indexOf(dashboard), 1);
        return new Response(null, { status: 204 });
      }
    }
    const dashboardAction =
      /^\/api\/v1\/dashboards\/([^/]+)\/(widgets|layout|filters|undo|revisions)$/.exec(path);
    if (dashboardAction) {
      const dashboard = dashboards.find((item) => item.id === dashboardAction[1]);
      if (!dashboard) {
        return notFound('dashboard', dashboardAction[1]);
      }
      const touch = (): void => {
        dashboard.updated_at = tick();
        undoable.add(dashboard.id);
      };
      if (dashboardAction[2] === 'widgets' && method === 'POST') {
        const widget = appendWidget(dashboard, body);
        touch();
        return jsonResponse({ dashboard, widget }, 201);
      }
      if (dashboardAction[2] === 'layout' && method === 'PUT') {
        const layout = body.layout as { id: string; x: number; y: number; w: number; h: number }[];
        for (const box of layout) {
          const widget = dashboard.widgets.find((item) => item.id === box.id);
          if (!widget) {
            return notFound('widget', box.id);
          }
          widget.layout = { x: box.x, y: box.y, w: box.w, h: box.h };
        }
        touch();
        return jsonResponse(dashboard);
      }
      if (dashboardAction[2] === 'filters' && method === 'PUT') {
        dashboard.filters = body.filters as DashboardFilter[];
        touch();
        return jsonResponse(dashboard);
      }
      if (dashboardAction[2] === 'undo' && method === 'POST') {
        if (!undoable.has(dashboard.id)) {
          return errorResponse(409, 'NOTHING_TO_UNDO', '没有可撤销的修订');
        }
        undoable.delete(dashboard.id);
        return jsonResponse(dashboard);
      }
      if (dashboardAction[2] === 'revisions' && method === 'GET') {
        const revisions: DashboardRevision[] = undoable.has(dashboard.id)
          ? [{ seq: 1, ts: dashboard.updated_at, actor: dashboard.owner ?? 'alice' }]
          : [];
        return jsonResponse({ revisions });
      }
    }
    const widgetItem = /^\/api\/v1\/dashboards\/([^/]+)\/widgets\/([^/]+)$/.exec(path);
    if (widgetItem) {
      const dashboard = dashboards.find((item) => item.id === widgetItem[1]);
      const widget = dashboard?.widgets.find((item) => item.id === widgetItem[2]);
      if (!dashboard || !widget) {
        return notFound('widget', widgetItem[2]);
      }
      if (method === 'PUT') {
        Object.assign(widget, body);
        dashboard.updated_at = tick();
        return jsonResponse({ dashboard, widget });
      }
      if (method === 'DELETE') {
        dashboard.widgets.splice(dashboard.widgets.indexOf(widget), 1);
        dashboard.updated_at = tick();
        return new Response(null, { status: 204 });
      }
    }

    // --- 生成追问 -----------------------------------------------------------
    if (path === '/api/v1/chat/followups' && method === 'POST') {
      if (typeof body.question !== 'string' || body.question.length === 0) {
        return errorResponse(
          422,
          'INVALID_PARAMS',
          'invalid parameters for chat.suggest_followups',
          [{ loc: ['question'], message: 'Field required', type: 'missing' }],
        );
      }
      return jsonResponse({ questions: data.followups ?? questions });
    }

    // --- Agent 定义 -------------------------------------------------------
    if (path === '/api/v1/agent-definitions') {
      if (method === 'GET') {
        return jsonResponse({ agents: definitions.map(definitionSummary) });
      }
      if (method === 'POST') {
        const definition = body as unknown as AgentDefinition;
        if (definitions.some((item) => item.id === definition.id)) {
          return errorResponse(409, 'ID_TAKEN', `标识已被占用：${definition.id}`);
        }
        definitions.push(definition);
        return jsonResponse(definition, 201);
      }
    }
    const evaluationItem =
      /^\/api\/v1\/agent-definitions\/([^/]+)\/evaluations(?:\/([^/]+))?$/.exec(path);
    if (evaluationItem) {
      const definition = definitions.find((item) => item.id === evaluationItem[1]);
      if (!definition) {
        return notFound('agent', evaluationItem[1]);
      }
      if (method === 'POST' && !evaluationItem[2]) {
        if (definition.benchmarks.length === 0) {
          return errorResponse(422, 'NO_BENCHMARKS', '该 agent 没有基准题，请先添加基准题');
        }
        const now = tick();
        const evaluation: Evaluation = {
          id: nextId('eval'),
          agent_id: definition.id,
          agent_name: definition.name,
          user_id: request.userId ?? 'alice',
          status: 'completed',
          total: definition.benchmarks.length,
          completed: definition.benchmarks.length,
          passed: definition.benchmarks.length,
          accuracy: 1,
          error: null,
          started_at: now,
          finished_at: now,
          results: definition.benchmarks.map((benchmark) => {
            const result = run(benchmark.expected_sql ?? 'SELECT 1', request.userId ?? 'alice');
            return {
              question: benchmark.question,
              passed: true,
              generated_sql: benchmark.expected_sql,
              detail: '结果一致',
              error: null,
              columns: result.columns,
              rows: result.rows.map((row) => result.columns.map((column) => row[column])),
              row_count: result.rows.length,
              expected_columns: result.columns,
              expected_rows: result.rows.map((row) => result.columns.map((column) => row[column])),
              expected_row_count: result.rows.length,
            };
          }),
        };
        evaluations.unshift(evaluation);
        return jsonResponse({ evaluation }, 202);
      }
      if (method === 'GET' && evaluationItem[2]) {
        const evaluation = evaluations.find((item) => item.id === evaluationItem[2]);
        return evaluation
          ? jsonResponse({ evaluation })
          : notFound('evaluation', evaluationItem[2]);
      }
      if (method === 'GET') {
        return jsonResponse({
          evaluations: evaluations
            .filter((item) => item.agent_id === definition.id)
            .map(({ results: _r, ...rest }) => rest),
        });
      }
    }
    const draftItem = /^\/api\/v1\/agent-definitions\/([^/]+)\/draft$/.exec(path);
    if (draftItem) {
      const id = `agent-${request.userId ?? 'alice'}-${draftItem[1]}`;
      if (method === 'GET') {
        return jsonResponse({ draft: drafts.get(id) ?? null });
      }
      if (method === 'PUT') {
        const now = tick();
        const draft: AgentDraft = {
          id,
          owner: request.userId ?? 'alice',
          agent_id: draftItem[1],
          page: 'agents',
          definition: body.definition as AgentDefinition,
          created_at: drafts.get(id)?.created_at ?? now,
          updated_at: now,
        };
        drafts.set(id, draft);
        return jsonResponse({ draft });
      }
      if (method === 'DELETE') {
        drafts.delete(id);
        return new Response(null, { status: 204 });
      }
    }
    const definitionItem = /^\/api\/v1\/agent-definitions\/([^/]+)$/.exec(path);
    if (definitionItem) {
      const definition = definitions.find((item) => item.id === definitionItem[1]);
      if (!definition) {
        return notFound('agent', definitionItem[1]);
      }
      if (method === 'GET') {
        return jsonResponse({ ...definition, accessible: accessible(definition) });
      }
      if (method === 'PUT') {
        Object.assign(definition, body);
        return jsonResponse(definition);
      }
      if (method === 'DELETE') {
        definitions.splice(definitions.indexOf(definition), 1);
        return new Response(null, { status: 204 });
      }
    }

    // --- 治理与审计 -------------------------------------------------------
    if (path === '/api/v1/policy') {
      if (method === 'GET') {
        return jsonResponse(envelope());
      }
      if (method === 'PUT') {
        const document = body.policy as PolicyDocument | undefined;
        if (!document || typeof document !== 'object') {
          return errorResponse(422, 'VALIDATION_ERROR', 'policy is invalid', [
            { loc: ['policy'], message: '策略必须是对象', type: 'value_error' },
          ]);
        }
        policy.users = document.users;
        policy.groups = document.groups;
        return jsonResponse(envelope());
      }
    }
    if (path === '/api/v1/policy/effect' && method === 'GET') {
      const userId = request.search.get('user_id') ?? '';
      const tableName = request.search.get('table') ?? '';
      const effect = effectOf(userId, tableName);
      return effect ? jsonResponse(effect) : notFound('user', userId);
    }
    if (path === '/api/v1/audit' && method === 'GET') {
      const filters: AuditFilters = {
        actor_kind: (request.search.get('actor_kind') as AuditFilters['actor_kind']) ?? undefined,
        user_id: request.search.get('user_id') ?? undefined,
        resource_type: request.search.get('resource_type') ?? undefined,
        result: (request.search.get('result') as AuditFilters['result']) ?? undefined,
        limit: request.search.has('limit') ? Number(request.search.get('limit')) : undefined,
      };
      const entries = audit
        .filter((entry) => !filters.actor_kind || entry.actor.kind === filters.actor_kind)
        .filter((entry) => !filters.user_id || entry.actor.user_id === filters.user_id)
        .filter((entry) => !filters.resource_type || entry.resource?.type === filters.resource_type)
        .filter((entry) => !filters.result || entry.result === filters.result)
        .slice(0, filters.limit ?? 100);
      return jsonResponse({ entries });
    }

    return undefined;
  };

  return {
    handler,
    // 单独使用时，没处理的路径回 404；作为兜底时由 firstOf 接力。
    stub: installFetch(firstOf(handler)),
    tables,
    queries,
    dashboards,
    definitions,
    policy,
    audit,
    history,
    drafts,
    evaluations,
  };
}
