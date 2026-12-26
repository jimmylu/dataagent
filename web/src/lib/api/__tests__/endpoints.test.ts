import { describe, expect, it } from 'vitest';
import { errorResponse, installFetch, jsonResponse } from '@/test/api-stub';
import { createApi, createApiClient, type DashboardFilter } from '..';
import { ApiError } from '../errors';

function apiFor(userId = 'alice') {
  return createApi(createApiClient({ baseUrl: '/api/v1', getUserId: () => userId }));
}

const noContent = (): Response => new Response(null, { status: 204 });

const SESSION = {
  id: 's1',
  title: '',
  entry: 'agent',
  agent_id: 'sales',
  agent_name: '销售分析',
  mode: 'chat',
  created_at: '2026-12-25T00:00:00.000000Z',
  updated_at: '2026-12-25T00:00:00.000000Z',
  message_count: 0,
};

describe('数据目录接口', () => {
  it('列出当前身份可读的表，搜索词作为查询参数', async () => {
    const table = {
      name: 'sales.orders',
      schema: 'sales',
      table: 'orders',
      comment: null,
      column_count: 9,
    };
    const stub = installFetch(() => jsonResponse({ tables: [table] }));

    expect(await apiFor('bob').catalog.listTables('order')).toEqual([table]);
    expect(stub.requests[0]).toMatchObject({
      method: 'GET',
      path: '/api/v1/catalog/tables',
      userId: 'bob',
    });
    expect(stub.requests[0].search.get('q')).toBe('order');
  });

  it('表详情与样例行', async () => {
    const detail = {
      name: 'sales.orders',
      schema: 'sales',
      table: 'orders',
      comment: null,
      column_count: 1,
      columns: [{ name: 'id', type: 'BIGINT', comment: null }],
    };
    const sample = {
      table: 'sales.orders',
      limit: 5,
      columns: ['id'],
      rows: [{ id: 1 }],
      row_count: 1,
    };
    const stub = installFetch((request) =>
      request.path.endsWith('/sample') ? jsonResponse(sample) : jsonResponse(detail),
    );
    const api = apiFor();

    expect(await api.catalog.getTable('sales.orders')).toEqual(detail);
    expect(await api.catalog.sampleRows('sales.orders', 5)).toEqual(sample);
    expect(stub.requests[1].path).toBe('/api/v1/catalog/tables/sales.orders/sample');
    expect(stub.requests[1].search.get('limit')).toBe('5');
  });

  it('推荐问题与打开问数', async () => {
    const stub = installFetch((request) =>
      request.path.endsWith('/questions')
        ? jsonResponse({ table: 'sales.orders', questions: ['有多少订单？'] })
        : jsonResponse({ session: SESSION, question: '有多少订单？' }, 201),
    );
    const api = apiFor();

    expect(await api.catalog.suggestQuestions('sales.orders')).toEqual({
      table: 'sales.orders',
      questions: ['有多少订单？'],
    });
    expect(
      await api.catalog.openInChat('sales.orders', { question: '有多少订单？', agent_id: 'sales' }),
    ).toEqual({ session: SESSION, question: '有多少订单？' });
    expect(stub.requests[0]).toMatchObject({
      method: 'POST',
      path: '/api/v1/catalog/tables/sales.orders/questions',
    });
    expect(stub.requests[1]).toMatchObject({
      method: 'POST',
      path: '/api/v1/catalog/tables/sales.orders/ask',
      body: { question: '有多少订单？', agent_id: 'sales' },
    });
  });
});

describe('SQL 工作区接口', () => {
  const query = {
    id: 'q1',
    name: '订单数',
    sql: 'SELECT COUNT(*) FROM sales.orders',
    owner: 'alice',
    created_at: '2026-12-25T00:00:00.000000Z',
    updated_at: '2026-12-25T00:00:00.000000Z',
  };

  it('运行与生成', async () => {
    const result = {
      id: 'h1',
      sql: 'SELECT 1',
      columns: ['n'],
      rows: [{ n: 1 }],
      row_count: 1,
      truncated: false,
      elapsed_ms: 3,
      user_id: 'alice',
      executed_at: '2026-12-25T00:00:00.000000Z',
    };
    const stub = installFetch((request) =>
      request.path.endsWith('/generate')
        ? jsonResponse({ sql: 'SELECT 1', explanation: '常量' })
        : jsonResponse(result),
    );
    const api = apiFor();

    expect(await api.queries.execute('SELECT 1')).toEqual(result);
    expect(await api.queries.generate({ instruction: '给一个常量', sql: 'SELECT 2' })).toEqual({
      sql: 'SELECT 1',
      explanation: '常量',
    });
    expect(stub.requests[0]).toMatchObject({
      method: 'POST',
      path: '/api/v1/queries/execute',
      body: { sql: 'SELECT 1' },
    });
    expect(stub.requests[1]).toMatchObject({
      method: 'POST',
      path: '/api/v1/queries/generate',
      body: { instruction: '给一个常量', sql: 'SELECT 2' },
    });
  });

  it('执行历史与草稿', async () => {
    const entry = {
      id: 'h1',
      sql: 'SELECT 1',
      user_id: 'alice',
      status: 'succeeded',
      row_count: 1,
      elapsed_ms: 3,
      error: null,
      executed_at: '2026-12-25T00:00:00.000000Z',
      created_at: '2026-12-25T00:00:00.000000Z',
      updated_at: '2026-12-25T00:00:00.000000Z',
    };
    const draft = {
      id: 'sql-alice',
      owner: 'alice',
      page: 'sql',
      sql: 'SELECT 1',
      created_at: '2026-12-25T00:00:00.000000Z',
      updated_at: '2026-12-25T00:00:00.000000Z',
    };
    const stub = installFetch((request) => {
      if (request.path.endsWith('/history')) {
        return request.method === 'DELETE' ? noContent() : jsonResponse({ entries: [entry] });
      }
      if (request.method === 'PUT') {
        return jsonResponse({ draft });
      }
      return jsonResponse({ draft: request.url.includes('nobody') ? null : draft });
    });
    const api = apiFor();

    expect(await api.queries.listHistory(10)).toEqual([entry]);
    expect(stub.requests[0].search.get('limit')).toBe('10');
    await api.queries.clearHistory();
    expect(stub.requests[1]).toMatchObject({ method: 'DELETE', path: '/api/v1/queries/history' });
    expect(await api.queries.getDraft()).toEqual(draft);
    expect(await api.queries.putDraft('SELECT 1')).toEqual(draft);
    expect(stub.requests[3]).toMatchObject({
      method: 'PUT',
      path: '/api/v1/queries/draft',
      body: { sql: 'SELECT 1' },
    });
  });

  it('没有草稿时返回 null', async () => {
    installFetch(() => jsonResponse({ draft: null }));
    expect(await apiFor().queries.getDraft()).toBeNull();
  });

  it('保存的查询：列表、创建、覆盖与删除', async () => {
    const stub = installFetch((request) => {
      if (request.path === '/api/v1/queries' && request.method === 'GET') {
        return jsonResponse({ queries: [query] });
      }
      if (request.method === 'DELETE') {
        return noContent();
      }
      return jsonResponse(query, request.method === 'POST' ? 201 : 200);
    });
    const api = apiFor();

    expect(await api.queries.listQueries()).toEqual([query]);
    expect(await api.queries.createQuery({ name: '订单数', sql: query.sql })).toEqual(query);
    expect(await api.queries.getQuery('q1')).toEqual(query);
    expect(await api.queries.updateQuery('q1', { name: '订单数', sql: query.sql })).toEqual(query);
    await api.queries.deleteQuery('q1');

    expect(stub.requests.map((request) => `${request.method} ${request.path}`)).toEqual([
      'GET /api/v1/queries',
      'POST /api/v1/queries',
      'GET /api/v1/queries/q1',
      'PUT /api/v1/queries/q1',
      'DELETE /api/v1/queries/q1',
    ]);
    expect(stub.requests[1].body).toEqual({ name: '订单数', sql: query.sql });
  });

  it('后端的拒绝带着错误码与字段级详情', async () => {
    installFetch(() =>
      errorResponse(422, 'QUERY_REJECTED', '只允许只读查询', [
        { loc: ['sql'], message: '不是查询', type: 'value_error' },
      ]),
    );
    const error = await apiFor()
      .queries.execute('DROP TABLE sales.orders')
      .catch((cause: unknown) => cause);

    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 422, code: 'QUERY_REJECTED', message: '只允许只读查询' });
  });
});

describe('仪表盘接口', () => {
  const dashboard = {
    id: 'd1',
    title: '销售总览',
    owner: 'alice',
    widgets: [],
    filters: [],
    created_at: '2026-12-25T00:00:00.000000Z',
    updated_at: '2026-12-25T00:00:00.000000Z',
  };
  const widget = {
    id: 'w1',
    title: '订单数',
    type: 'metric',
    sql: 'SELECT COUNT(*) AS n FROM sales.orders',
    mapping: { value: 'n' },
    layout: { x: 0, y: 0, w: 3, h: 2 },
  };

  it('列表、创建、详情、重命名与删除', async () => {
    const summary = { ...dashboard, widget_count: 0 };
    const stub = installFetch((request) => {
      if (request.path === '/api/v1/dashboards' && request.method === 'GET') {
        return jsonResponse({ dashboards: [summary] });
      }
      if (request.method === 'DELETE') {
        return noContent();
      }
      return jsonResponse(dashboard, request.method === 'POST' ? 201 : 200);
    });
    const api = apiFor();

    expect(await api.dashboards.listDashboards()).toEqual([summary]);
    expect(await api.dashboards.createDashboard('销售总览')).toEqual(dashboard);
    expect(await api.dashboards.getDashboard('d1')).toEqual(dashboard);
    expect(await api.dashboards.renameDashboard('d1', '新名字')).toEqual(dashboard);
    await api.dashboards.deleteDashboard('d1');

    expect(stub.requests.map((request) => `${request.method} ${request.path}`)).toEqual([
      'GET /api/v1/dashboards',
      'POST /api/v1/dashboards',
      'GET /api/v1/dashboards/d1',
      'PATCH /api/v1/dashboards/d1',
      'DELETE /api/v1/dashboards/d1',
    ]);
    expect(stub.requests[1].body).toEqual({ title: '销售总览' });
    expect(stub.requests[3].body).toEqual({ title: '新名字' });
  });

  it('组件：添加、修改、删除与布局', async () => {
    const saved = { ...dashboard, widgets: [widget] };
    const stub = installFetch((request) => {
      if (request.method === 'DELETE') {
        return noContent();
      }
      if (request.path.endsWith('/layout')) {
        return jsonResponse({ dashboard: saved });
      }
      return jsonResponse({ dashboard: saved, widget });
    });
    const api = apiFor();
    const input = {
      title: '订单数',
      type: 'metric' as const,
      sql: widget.sql,
      mapping: { value: 'n' },
    };

    expect(await api.dashboards.addWidget('d1', input)).toEqual({ dashboard: saved, widget });
    expect(await api.dashboards.updateWidget('d1', 'w1', { title: '订单总数' })).toEqual({
      dashboard: saved,
      widget,
    });
    await api.dashboards.removeWidget('d1', 'w1');
    expect(await api.dashboards.setLayout('d1', [{ id: 'w1', ...widget.layout }])).toEqual(saved);

    expect(stub.requests.map((request) => `${request.method} ${request.path}`)).toEqual([
      'POST /api/v1/dashboards/d1/widgets',
      'PUT /api/v1/dashboards/d1/widgets/w1',
      'DELETE /api/v1/dashboards/d1/widgets/w1',
      'PUT /api/v1/dashboards/d1/layout',
    ]);
    expect(stub.requests[0].body).toEqual(input);
    expect(stub.requests[1].body).toEqual({ title: '订单总数' });
    expect(stub.requests[3].body).toEqual({ layout: [{ id: 'w1', ...widget.layout }] });
  });

  it('筛选、撤销、修订与取数', async () => {
    const filter: DashboardFilter = {
      name: 'region',
      label: '大区',
      type: 'text',
      options: ['east'],
      default: null,
    };
    const data = {
      dashboard_id: 'd1',
      user_id: 'alice',
      filters: { region: 'east' },
      widgets: [
        {
          id: 'w1',
          status: 'ok',
          columns: ['n'],
          rows: [{ n: 1 }],
          row_count: 1,
          truncated: false,
          elapsed_ms: 2,
        },
      ],
    };
    const stub = installFetch((request) => {
      if (request.path.endsWith('/data')) {
        return jsonResponse(data);
      }
      if (request.path.endsWith('/revisions')) {
        return jsonResponse({
          revisions: [{ seq: 3, ts: '2026-12-25T00:00:00.000000Z', actor: 'alice' }],
        });
      }
      return jsonResponse(dashboard);
    });
    const api = apiFor();

    expect(await api.dashboards.setFilters('d1', [filter])).toEqual(dashboard);
    expect(await api.dashboards.undo('d1')).toEqual(dashboard);
    expect(await api.dashboards.listRevisions('d1')).toEqual([
      { seq: 3, ts: '2026-12-25T00:00:00.000000Z', actor: 'alice' },
    ]);
    expect(await api.dashboards.fetchData('d1', { region: 'east' })).toEqual(data);

    expect(stub.requests.map((request) => `${request.method} ${request.path}`)).toEqual([
      'PUT /api/v1/dashboards/d1/filters',
      'POST /api/v1/dashboards/d1/undo',
      'GET /api/v1/dashboards/d1/revisions',
      'POST /api/v1/dashboards/d1/data',
    ]);
    expect(stub.requests[0].body).toEqual({ filters: [filter] });
    expect(stub.requests[3].body).toEqual({ filters: { region: 'east' } });
  });
});

describe('Agent 定义接口', () => {
  const definition = {
    id: 'support',
    name: '客服分析',
    description: '客户与工单',
    tables: ['sales.customers'],
    knowledge_store: { synonyms: {}, joins: [], sql_expressions: {}, column_values: {} },
    instructions: '',
    example_sql: [],
    trusted_assets: [],
    benchmarks: [],
  };
  const draft = {
    id: 'agent-123',
    owner: 'alice',
    agent_id: 'support',
    page: 'agents',
    definition,
    created_at: '2026-12-25T00:00:00.000000Z',
    updated_at: '2026-12-25T00:00:00.000000Z',
  };
  const evaluation = {
    id: 'e1',
    agent_id: 'support',
    agent_name: '客服分析',
    user_id: 'alice',
    status: 'running',
    total: 1,
    completed: 0,
    passed: 0,
    accuracy: 0,
    error: null,
    started_at: '2026-12-25T00:00:00.000000Z',
    finished_at: null,
  };

  it('定义的列表、创建、详情、覆盖与删除', async () => {
    const summary = {
      id: 'support',
      name: '客服分析',
      description: '客户与工单',
      tables: ['sales.customers'],
      accessible: true,
      example_count: 0,
      trusted_asset_count: 0,
      benchmark_count: 0,
    };
    const stub = installFetch((request) => {
      if (request.path === '/api/v1/agent-definitions' && request.method === 'GET') {
        return jsonResponse({ agents: [summary] });
      }
      if (request.method === 'DELETE') {
        return noContent();
      }
      if (request.method === 'GET') {
        return jsonResponse({ ...definition, accessible: true });
      }
      return jsonResponse(definition, request.method === 'POST' ? 201 : 200);
    });
    const api = apiFor();

    expect(await api.agentDefinitions.listDefinitions()).toEqual([summary]);
    expect(await api.agentDefinitions.createDefinition(definition)).toEqual(definition);
    expect(await api.agentDefinitions.getDefinition('support')).toEqual({
      ...definition,
      accessible: true,
    });
    expect(await api.agentDefinitions.updateDefinition('support', definition)).toEqual(definition);
    await api.agentDefinitions.deleteDefinition('support');

    expect(stub.requests.map((request) => `${request.method} ${request.path}`)).toEqual([
      'GET /api/v1/agent-definitions',
      'POST /api/v1/agent-definitions',
      'GET /api/v1/agent-definitions/support',
      'PUT /api/v1/agent-definitions/support',
      'DELETE /api/v1/agent-definitions/support',
    ]);
    expect(stub.requests[3].body).toEqual(definition);
  });

  it('草稿：没有时为 null，保存后返回，放弃后删除', async () => {
    const stub = installFetch((request) => {
      if (request.method === 'PUT') {
        return jsonResponse({ draft });
      }
      if (request.method === 'DELETE') {
        return noContent();
      }
      return jsonResponse({ draft: null });
    });
    const api = apiFor();

    expect(await api.agentDefinitions.getDraft('support')).toBeNull();
    expect(await api.agentDefinitions.putDraft('support', definition)).toEqual(draft);
    await api.agentDefinitions.deleteDraft('support');

    expect(stub.requests[1]).toMatchObject({
      method: 'PUT',
      path: '/api/v1/agent-definitions/support/draft',
      body: { definition },
    });
    expect(stub.requests[2]).toMatchObject({
      method: 'DELETE',
      path: '/api/v1/agent-definitions/support/draft',
    });
  });

  it('评测：发起、列表与详情', async () => {
    const stub = installFetch((request) => {
      if (request.path.endsWith('/evaluations')) {
        return request.method === 'POST'
          ? jsonResponse({ evaluation }, 202)
          : jsonResponse({ evaluations: [evaluation] });
      }
      return jsonResponse({ evaluation: { ...evaluation, results: [] } });
    });
    const api = apiFor();

    expect(await api.agentDefinitions.startEvaluation('support')).toEqual(evaluation);
    expect(await api.agentDefinitions.listEvaluations('support')).toEqual([evaluation]);
    expect(await api.agentDefinitions.getEvaluation('support', 'e1')).toEqual({
      ...evaluation,
      results: [],
    });
    expect(stub.requests.map((request) => `${request.method} ${request.path}`)).toEqual([
      'POST /api/v1/agent-definitions/support/evaluations',
      'GET /api/v1/agent-definitions/support/evaluations',
      'GET /api/v1/agent-definitions/support/evaluations/e1',
    ]);
  });

  it('校验失败带着字段级错误', async () => {
    installFetch(() =>
      errorResponse(422, 'VALIDATION_ERROR', 'agent definition is invalid', [
        { loc: ['tables', 0], message: '表不存在：sales.ghosts', type: 'value_error' },
      ]),
    );
    const error = await apiFor()
      .agentDefinitions.createDefinition(definition)
      .catch((cause: unknown) => cause);

    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 422, code: 'VALIDATION_ERROR' });
    expect((error as ApiError).details).toEqual([
      { loc: ['tables', 0], message: '表不存在：sales.ghosts', type: 'value_error' },
    ]);
  });
});

describe('治理与审计接口', () => {
  const policy = {
    users: { alice: { groups: ['sales_all'] } },
    groups: { sales_all: { tables: ['sales.*'], row_filters: [], column_masks: [] } },
  };

  it('读取与保存策略：保存时只发策略本身', async () => {
    const envelope = { demo: true, notice: '演示级', policy };
    const stub = installFetch(() => jsonResponse(envelope));
    const api = apiFor();

    expect(await api.policy.get()).toEqual(envelope);
    expect(await api.policy.save(policy)).toEqual(envelope);
    expect(stub.requests[0]).toMatchObject({ method: 'GET', path: '/api/v1/policy' });
    expect(stub.requests[1]).toMatchObject({
      method: 'PUT',
      path: '/api/v1/policy',
      body: { policy },
    });
  });

  it('预览一个用户在某张表上实际生效的权限', async () => {
    const effect = {
      user_id: 'bob',
      groups: ['sales_east'],
      table: 'sales.customers',
      allowed: true,
      row_filter: "(region = 'east')",
      masked_columns: { phone: "'***'" },
    };
    const stub = installFetch(() => jsonResponse(effect));

    expect(await apiFor().policy.effect('bob', 'sales.customers')).toEqual(effect);
    expect(stub.requests[0].path).toBe('/api/v1/policy/effect');
    expect(stub.requests[0].search.get('user_id')).toBe('bob');
    expect(stub.requests[0].search.get('table')).toBe('sales.customers');
  });

  it('审计日志：筛选条件作为查询参数，返回最新的在前', async () => {
    const entry = {
      id: 'a1',
      ts: '2026-12-25T00:00:00.000000Z',
      actor: { kind: 'genie-code', user_id: 'alice' },
      action: 'dashboard.add_widget',
      resource: { type: 'dashboard', id: 'd1' },
      result: 'success',
      summary: '添加组件',
    };
    const stub = installFetch(() => jsonResponse({ entries: [entry] }));

    expect(
      await apiFor().audit.listEntries({
        actor_kind: 'genie-code',
        user_id: 'alice',
        resource_type: 'dashboard',
        result: 'success',
        limit: 50,
      }),
    ).toEqual([entry]);
    expect(stub.requests[0].path).toBe('/api/v1/audit');
    expect(Object.fromEntries(stub.requests[0].search)).toEqual({
      actor_kind: 'genie-code',
      user_id: 'alice',
      resource_type: 'dashboard',
      result: 'success',
      limit: '50',
    });
  });

  it('没有筛选条件时不带查询参数', async () => {
    const stub = installFetch(() => jsonResponse({ entries: [] }));
    await apiFor().audit.listEntries();
    expect(stub.requests[0].search.toString()).toBe('');
  });
});

describe('问数页动作接口', () => {
  const result = {
    title: '各地区客户数',
    type: 'bar' as const,
    sql: 'SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1',
    mapping: { x: 'region', y: 'n' },
  };

  it('把一条结果加入已有仪表盘', async () => {
    const kept = { dashboard: { id: 'd1', title: '销售总览' }, widget: { id: 'w1', ...result } };
    const stub = installFetch(() => jsonResponse(kept, 201));

    expect(await apiFor('bob').chat.addResultToDashboard('d1', result)).toEqual(kept);
    expect(stub.requests[0]).toMatchObject({
      method: 'POST',
      path: '/api/v1/chat/dashboards/d1/widgets',
      userId: 'bob',
      body: result,
    });
  });

  it('新建仪表盘并把一条结果作为它的第一个组件', async () => {
    const kept = { dashboard: { id: 'd2', title: '客户洞察' }, widget: { id: 'w1', ...result } };
    const stub = installFetch(() => jsonResponse(kept, 201));

    expect(await apiFor().chat.createDashboardFromResult('客户洞察', result)).toEqual(kept);
    expect(stub.requests[0]).toMatchObject({
      method: 'POST',
      path: '/api/v1/chat/dashboards',
      body: { dashboard_title: '客户洞察', ...result },
    });
  });

  it('根据问题、SQL 与回答生成追问', async () => {
    const stub = installFetch(() => jsonResponse({ questions: ['按月看趋势', '只看华东'] }));
    const input = { question: '各地区客户数', sql: result.sql, answer: '共 4 个地区' };

    expect(await apiFor().chat.suggestFollowups(input)).toEqual(['按月看趋势', '只看华东']);
    expect(stub.requests[0]).toMatchObject({
      method: 'POST',
      path: '/api/v1/chat/followups',
      body: input,
    });
  });

  it('动作被拒绝时抛出带原因的错误', async () => {
    installFetch(() =>
      errorResponse(422, 'INVALID_QUERY', '组件查询必须是只读查询', [
        { loc: ['sql'], message: '只允许只读查询', type: 'value_error' },
      ]),
    );

    await expect(apiFor().chat.addResultToDashboard('d1', result)).rejects.toMatchObject({
      status: 422,
      code: 'INVALID_QUERY',
      message: '组件查询必须是只读查询',
    });
  });
});
