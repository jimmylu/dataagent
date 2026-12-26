import type {
  Dashboard,
  DashboardData,
  DashboardFilter,
  DashboardWidget,
  FieldError,
  FilterType,
  LayoutItem,
  WidgetResult,
  WidgetType,
} from '@/lib/api';
import {
  errorResponse,
  type FetchStub,
  installFetch,
  jsonResponse,
  type RecordedRequest,
} from '@/test/api-stub';
import {
  defaultRunner,
  type QueryRunner,
  type WorkspaceBackend,
  type WorkspaceData,
  workspaceHandler,
} from '@/test/workspace-backend';

/**
 * 仪表盘页用的工作区接口：在共享桩（`@/test/workspace-backend`）之上补上后端真正会做的校验。
 *
 * 共享桩只保证形状，这里按 `src/genie/actions/dashboards.py`、`src/genie/dashboards/model.py`
 * 与 `service.py` 补三件事：保存组件时的查询与参数校验（422 的字段级错误）、布局越界、
 * 筛选定义校验，以及取数时“请求里显式给 null 就是清除、不回退默认值”的语义。
 * 桩仍然只替换网络层，页面与 hooks 跑的是真实代码。
 */

export const WIDGET_TYPES: readonly WidgetType[] = [
  'table',
  'bar',
  'line',
  'area',
  'pie',
  'metric',
];

const REQUIRED_MAPPING: Record<WidgetType, readonly string[]> = {
  table: [],
  bar: ['x', 'y'],
  line: ['x', 'y'],
  area: ['x', 'y'],
  pie: ['category', 'value'],
  metric: ['value'],
};

const FILTER_TYPES: readonly FilterType[] = ['text', 'number', 'date'];
const FILTER_NAME = /^[a-z][a-z0-9_]{0,63}$/;
const GRID_COLUMNS = 12;

export interface DashboardsBackendOptions extends WorkspaceData {
  /** 取数请求的延迟（毫秒），用来观察组件级加载态。 */
  dataDelayMs?: number;
  /** 取数请求返回前等待这个 Promise：进行中状态想观察多久就观察多久，不依赖时钟。 */
  waitForData?: () => Promise<void>;
  /** 组件级取数（重试）请求返回前等待这个 Promise。 */
  waitForWidgetData?: () => Promise<void>;
  /** 故障注入：返回响应时该请求不再走正常逻辑。 */
  fault?: (request: RecordedRequest) => Response | undefined;
}

export interface DashboardsBackend extends Omit<WorkspaceBackend, 'handler' | 'stub'> {
  /** 仪表盘页该用的处理函数：比共享桩多了校验，取数可能延迟返回。 */
  handler: (request: RecordedRequest) => Response | Promise<Response> | undefined;
  stub: FetchStub;
  /** 发到取数接口的请求，按顺序。 */
  dataRequests: RecordedRequest[];
  /** 发到组件级取数接口（重试）的请求，按顺序。 */
  widgetDataRequests: RecordedRequest[];
}

function valueFits(kind: FilterType, value: unknown): boolean {
  if (kind === 'text') {
    return typeof value === 'string';
  }
  if (kind === 'number') {
    return typeof value === 'number' && Number.isFinite(value);
  }
  return typeof value === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(value);
}

/** 组件查询在保存时就要过 guard：只读、单条、表存在、筛选参数已定义。 */
function checkQuery(sql: string, filters: readonly DashboardFilter[], tables: readonly string[]) {
  const trimmed = sql.trim();
  const write = /^(delete|update|insert|drop|create|alter|truncate)\b/i.exec(trimmed);
  if (write) {
    const verb = write[0].toLowerCase();
    const statement = verb.charAt(0).toUpperCase() + verb.slice(1);
    return errorResponse(422, 'INVALID_QUERY', `only SELECT queries are allowed, got ${statement}`);
  }
  if (/;\s*\S/.test(trimmed)) {
    return errorResponse(422, 'INVALID_QUERY', 'only a single statement is allowed');
  }
  for (const match of trimmed.matchAll(/\b(?:from|join)\s+([a-z_][a-z0-9_.]*)/gi)) {
    if (!tables.includes(match[1])) {
      return errorResponse(422, 'UNKNOWN_TABLE', `表不存在：${match[1]}`);
    }
  }
  const unknown = [...trimmed.matchAll(/\$([a-z][a-z0-9_]*)/g)]
    .map((match) => match[1])
    .filter((name) => !filters.some((filter) => filter.name === name));
  if (unknown.length > 0) {
    return errorResponse(
      422,
      'UNKNOWN_FILTER',
      `组件查询引用了未定义的筛选参数：${unknown.map((name) => `$${name}`).join(', ')}`,
    );
  }
  return undefined;
}

function checkWidget(
  body: Record<string, unknown>,
  dashboard: { filters: DashboardFilter[] },
  tables: readonly string[],
) {
  const details: FieldError[] = [];
  if (typeof body.title !== 'string' || body.title.trim() === '') {
    details.push({
      loc: ['title'],
      message: 'String should have at least 1 character',
      type: 'string_too_short',
    });
  }
  if (typeof body.sql !== 'string' || body.sql.trim() === '') {
    details.push({
      loc: ['sql'],
      message: 'String should have at least 1 character',
      type: 'string_too_short',
    });
  }
  if (!WIDGET_TYPES.includes(body.type as WidgetType)) {
    details.push({
      loc: ['type'],
      message: "Input should be 'table', 'bar', 'line', 'area', 'pie' or 'metric'",
      type: 'literal_error',
    });
  }
  if (details.length > 0) {
    return errorResponse(
      422,
      'INVALID_PARAMS',
      'invalid parameters for dashboard.add_widget',
      details,
    );
  }

  const type = body.type as WidgetType;
  const queryProblem = checkQuery(body.sql as string, dashboard.filters, tables);
  if (queryProblem) {
    return queryProblem;
  }
  const mapping = (body.mapping ?? {}) as Record<string, string>;
  const missing = REQUIRED_MAPPING[type].filter((field) => !mapping[field]);
  if (missing.length > 0) {
    return errorResponse(
      422,
      'INVALID_MAPPING',
      `${type} 组件缺少字段映射：${missing.join(', ')}`,
      { missing },
    );
  }
  return undefined;
}

function checkLayout(items: readonly LayoutItem[]) {
  for (const item of items) {
    const { x, y, w, h } = item;
    const integral = [x, y, w, h].every((value) => Number.isInteger(value));
    if (!integral || x < 0 || y < 0 || w < 1 || h < 1 || x + w > GRID_COLUMNS) {
      return errorResponse(
        422,
        'INVALID_LAYOUT',
        `布局超出 ${GRID_COLUMNS} 列网格：x=${x}, y=${y}, w=${w}, h=${h}`,
      );
    }
  }
  return undefined;
}

function checkFilters(filters: readonly DashboardFilter[]) {
  if (filters.length > 20) {
    return errorResponse(422, 'INVALID_FILTER', '筛选最多 20 个');
  }
  const seen = new Set<string>();
  for (const filter of filters) {
    const { name, label, type, options } = filter;
    if (typeof name !== 'string' || !FILTER_NAME.test(name)) {
      return errorResponse(
        422,
        'INVALID_FILTER',
        `筛选参数名不合法：${JSON.stringify(name)}（小写字母开头，可含数字和下划线）`,
      );
    }
    if (seen.has(name)) {
      return errorResponse(422, 'INVALID_FILTER', `筛选参数重复：${name}`);
    }
    seen.add(name);
    if (typeof label !== 'string' || label.trim() === '') {
      return errorResponse(422, 'INVALID_FILTER', `筛选 ${name} 缺少名称`);
    }
    if (!FILTER_TYPES.includes(type)) {
      return errorResponse(
        422,
        'INVALID_FILTER',
        `筛选 ${name} 的类型未知：${JSON.stringify(type)}`,
      );
    }
    if (
      options !== null &&
      options !== undefined &&
      (!Array.isArray(options) || !options.every((option) => typeof option === 'string' && option))
    ) {
      return errorResponse(422, 'INVALID_FILTER', `筛选 ${name} 的选项必须是非空字符串的列表`);
    }
    if (
      filter.default !== null &&
      filter.default !== undefined &&
      !valueFits(type, filter.default)
    ) {
      return errorResponse(422, 'INVALID_FILTER', `筛选 ${name} 的默认值与类型 ${type} 不符`);
    }
  }
  return undefined;
}

export function dashboardsBackend(options: DashboardsBackendOptions = {}): DashboardsBackend {
  const workspace = workspaceHandler(options);
  const tables = workspace.tables.map((item) => item.name);
  const run: QueryRunner = options.run ?? defaultRunner;
  const dataRequests: RecordedRequest[] = [];
  const widgetDataRequests: RecordedRequest[] = [];

  const activeFilters = (
    dashboard: Dashboard,
    request: RecordedRequest,
  ): Record<string, string | number> | Response => {
    const sent = ((request.body as { filters?: Record<string, unknown> } | undefined)?.filters ??
      {}) as Record<string, unknown>;
    // 与后端 resolve() 一致：请求里显式给的 null 就是清除，不再回退到默认值。
    const active: Record<string, string | number> = {};
    for (const filter of dashboard.filters) {
      const value = filter.name in sent ? sent[filter.name] : filter.default;
      if (value === null || value === undefined || value === '') {
        continue;
      }
      if (!valueFits(filter.type, value)) {
        return errorResponse(
          422,
          'VALIDATION_ERROR',
          `筛选 ${filter.name} 的值与类型 ${filter.type} 不符：${JSON.stringify(value)}`,
        );
      }
      active[filter.name] = value as string | number;
    }
    return active;
  };

  const widgetResult = (widget: DashboardWidget, request: RecordedRequest): WidgetResult => {
    const failure = options.widgetError?.(widget);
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
  };

  const dataResponse = (request: RecordedRequest, dashboardId: string): Response => {
    const dashboard = workspace.dashboards.find((item) => item.id === dashboardId);
    if (!dashboard) {
      return errorResponse(404, 'NOT_FOUND', `unknown dashboard: ${dashboardId}`);
    }
    const active = activeFilters(dashboard, request);
    if (active instanceof Response) {
      return active;
    }
    const payload: DashboardData = {
      dashboard_id: dashboard.id,
      user_id: request.userId ?? 'alice',
      filters: active,
      widgets: dashboard.widgets.map((widget) => widgetResult(widget, request)),
    };
    return jsonResponse(payload);
  };

  // 组件级取数（重试）：只跑这一个组件的查询，带上已应用的筛选。
  const widgetDataResponse = (
    request: RecordedRequest,
    dashboardId: string,
    widgetId: string,
  ): Response => {
    const dashboard = workspace.dashboards.find((item) => item.id === dashboardId);
    if (!dashboard) {
      return errorResponse(404, 'NOT_FOUND', `unknown dashboard: ${dashboardId}`);
    }
    const widget = dashboard.widgets.find((item) => item.id === widgetId);
    if (!widget) {
      return errorResponse(404, 'NOT_FOUND', `unknown widget: ${widgetId}`);
    }
    const active = activeFilters(dashboard, request);
    if (active instanceof Response) {
      return active;
    }
    return jsonResponse(widgetResult(widget, request));
  };

  const handler: DashboardsBackend['handler'] = (request) => {
    const { method, path } = request;
    const body = (request.body ?? {}) as Record<string, unknown>;

    const fault = options.fault?.(request);
    if (fault) {
      return fault;
    }

    const data = /^\/api\/v1\/dashboards\/([^/]+)\/data$/.exec(path);
    if (data && method === 'POST') {
      dataRequests.push(request);
      const response = dataResponse(request, data[1]);
      if (options.waitForData) {
        return options.waitForData().then(() => response);
      }
      const delay = options.dataDelayMs ?? 0;
      return delay > 0
        ? new Promise<Response>((resolve) => {
            setTimeout(() => resolve(response), delay);
          })
        : response;
    }

    const one = /^\/api\/v1\/dashboards\/([^/]+)\/widgets\/([^/]+)\/data$/.exec(path);
    if (one && method === 'POST') {
      widgetDataRequests.push(request);
      const response = widgetDataResponse(request, one[1], one[2]);
      return options.waitForWidgetData
        ? options.waitForWidgetData().then(() => response)
        : response;
    }

    const widgetSave = /^\/api\/v1\/dashboards\/([^/]+)\/widgets(?:\/([^/]+))?$/.exec(path);
    if (widgetSave && (method === 'POST' || method === 'PUT')) {
      const dashboard = workspace.dashboards.find((item) => item.id === widgetSave[1]);
      if (dashboard) {
        const problem = checkWidget(body, dashboard, tables);
        if (problem) {
          return problem;
        }
      }
    }

    if (/^\/api\/v1\/dashboards\/[^/]+\/layout$/.test(path) && method === 'PUT') {
      const problem = checkLayout((body.layout ?? []) as LayoutItem[]);
      if (problem) {
        return problem;
      }
    }

    if (/^\/api\/v1\/dashboards\/[^/]+\/filters$/.test(path) && method === 'PUT') {
      const problem = checkFilters((body.filters ?? []) as DashboardFilter[]);
      if (problem) {
        return problem;
      }
    }

    return workspace.handler(request);
  };

  const stub = installFetch((request) => {
    const response = handler(request);
    return (
      response ?? errorResponse(404, 'NOT_FOUND', `unexpected ${request.method} ${request.path}`)
    );
  });

  return { ...workspace, handler, stub, dataRequests, widgetDataRequests };
}
