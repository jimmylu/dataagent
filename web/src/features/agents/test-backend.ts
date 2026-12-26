import type {
  AgentDefinition,
  AgentDraft,
  Benchmark,
  BenchmarkResult,
  Evaluation,
  FieldError,
} from '@/lib/api';
import {
  errorResponse,
  type FetchHandler,
  type FetchStub,
  installFetch,
  jsonResponse,
  type RecordedRequest,
} from '@/test/api-stub';
import { type ChatBackend, chatBackend } from '@/test/chat-backend';
import {
  firstOf,
  SAMPLE_TABLES,
  type WorkspaceBackend,
  workspaceHandler,
} from '@/test/workspace-backend';

/**
 * Agent 构建器用的内存后端：在共享的工作区桩之上补上构建器依赖的行为——
 * 保存前的字段级校验（422 `details`）、评测的进行中状态与 409 / 403、以及试用的问数会话。
 * 只桩网络层；被测的页面、hooks 与状态逻辑跑的是真实代码。
 */

const BASE_TIME = Date.parse('2026-12-25T00:00:00.000Z');
const AGENT_ID_PATTERN = /^[a-z0-9][a-z0-9_-]{0,63}$/;
export const AGENT_ID_MESSAGE =
  '标识只能由小写字母、数字、下划线与连字符组成，以字母或数字开头，最长 64 个字符';

export const SALES: AgentDefinition = {
  id: 'sales',
  name: '销售分析',
  description: '订单、客户与商品的分析',
  tables: ['sales.orders', 'sales.customers'],
  knowledge_store: {
    synonyms: { 华东: "sales.customers.region = 'east'" },
    joins: [{ left: 'sales.orders.customer_id', right: 'sales.customers.id' }],
    sql_expressions: { 订单数: 'COUNT(*)' },
    column_values: { 'sales.customers.region': ['east', 'west'] },
  },
  instructions: '金额一律指净销售额。',
  example_sql: [{ question: '客户数', sql: 'SELECT COUNT(*) FROM sales.customers' }],
  trusted_assets: [
    {
      name: 'top_customers',
      description: '按净销售额排名前 n 的客户',
      parameters: [{ name: 'n', type: 'integer', required: true }],
      sql: 'SELECT name FROM sales.customers LIMIT :n',
    },
  ],
  benchmarks: [{ question: '客户总数', expected_sql: 'SELECT COUNT(*) FROM sales.customers' }],
};

export const RETURNS: AgentDefinition = {
  id: 'returns',
  name: '退货分析',
  description: '退货原因与趋势',
  tables: ['sales.orders'],
  knowledge_store: { synonyms: {}, joins: [], sql_expressions: {}, column_values: {} },
  instructions: '',
  example_sql: [],
  trusted_assets: [],
  benchmarks: [],
};

/** 共享工作区桩里草稿的键：每个用户、每个 agent 一条。 */
export function draftKey(userId: string, agentId: string): string {
  return `agent-${userId}-${agentId}`;
}

export function draftOf(
  userId: string,
  definition: AgentDefinition,
  updatedAt = '2026-12-25T02:00:00.000000Z',
): AgentDraft {
  return {
    id: draftKey(userId, definition.id),
    owner: userId,
    agent_id: definition.id,
    page: 'agents',
    definition,
    created_at: '2026-12-25T01:00:00.000000Z',
    updated_at: updatedAt,
  };
}

export interface AgentsBackendOptions {
  definitions?: readonly AgentDefinition[];
  /** 当前身份能否使用某个 agent；默认都能。 */
  accessible?: (definition: AgentDefinition) => boolean;
  /** 故障注入：返回响应时该请求不再走正常逻辑。 */
  fault?: (request: RecordedRequest) => Response | undefined;
  /** 一道基准题的评测结果；默认全部通过。 */
  evaluate?: (benchmark: Benchmark, index: number) => Partial<BenchmarkResult>;
  /** 评测开始后，前几次读取仍是进行中；默认 0（第一次读取即完成）。 */
  runningReads?: number;
}

export interface AgentsBackend {
  stub: FetchStub;
  /** 请求处理函数；Genie Code 的桩可以把它当作兜底。 */
  handler: FetchHandler;
  workspace: WorkspaceBackend;
  chat: ChatBackend;
  evaluations: Evaluation[];
}

function sqlProblem(sql: string, tables: ReadonlySet<string>): string | null {
  const text = sql.trim().replace(/;+\s*$/, '');
  if (!text) {
    return '空语句';
  }
  if (text.includes(';')) {
    return '多条语句';
  }
  if (!/^(select|with)\b/i.test(text)) {
    return '只允许 SELECT';
  }
  const referenced = [...text.matchAll(/\b(?:from|join)\s+([a-zA-Z_][\w.]*)/gi)].map(
    (match) => match[1],
  );
  const outside = referenced.filter((name) => !tables.has(name));
  return outside.length > 0 ? `引用了 agent 之外的表：${outside.join(', ')}` : null;
}

/** 与后端 `validate_agent` 同类的检查：必填字段、表存在、SQL 只读且只引用 agent 的表、参数与占位符一致。 */
export function validateDefinition(
  definition: AgentDefinition,
  catalog: ReadonlySet<string>,
): FieldError[] {
  const errors: FieldError[] = [];
  const add = (loc: (string | number)[], message: string, type = 'value_error'): void => {
    errors.push({ loc, message, type });
  };
  const tables = new Set(definition.tables);
  const checkSql = (sql: string, loc: (string | number)[], what: string): void => {
    const problem = sqlProblem(sql, tables);
    if (problem) {
      add(loc, `${what}不是单条只读查询，或引用了 agent 之外的表：${problem}`);
    }
  };

  if (!AGENT_ID_PATTERN.test(definition.id)) {
    add(['id'], AGENT_ID_MESSAGE);
  }
  if (!definition.name) {
    add(['name'], '名称不能为空', 'string_too_short');
  }
  if (!definition.description) {
    add(['description'], '描述不能为空', 'string_too_short');
  }
  if (definition.tables.length === 0) {
    add(['tables'], '至少要有一张表', 'list_too_short');
  }
  definition.tables.forEach((table, index) => {
    if (!catalog.has(table)) {
      add(['tables', index], `表不存在：${table}`);
    }
  });
  definition.example_sql.forEach((example, index) => {
    if (!example.question) {
      add(['example_sql', index, 'question'], '问题不能为空', 'string_too_short');
    }
    checkSql(example.sql, ['example_sql', index, 'sql'], '示例 SQL ');
  });
  definition.benchmarks.forEach((benchmark, index) => {
    if (!benchmark.question) {
      add(['benchmarks', index, 'question'], '问题不能为空', 'string_too_short');
    }
    if (benchmark.expected_sql) {
      checkSql(benchmark.expected_sql, ['benchmarks', index, 'expected_sql'], '期望 SQL ');
    }
  });
  definition.trusted_assets.forEach((asset, index) => {
    if (!asset.name) {
      add(['trusted_assets', index, 'name'], '名称不能为空', 'string_too_short');
    }
    const used = new Set(
      [...asset.sql.matchAll(/:([a-zA-Z_][a-zA-Z0-9_]*)/g)].map((match) => match[1]),
    );
    const declared = new Set(asset.parameters.map((parameter) => parameter.name));
    const sorted = (names: Set<string>): string => JSON.stringify([...names].sort());
    if (sorted(used) !== sorted(declared)) {
      add(
        ['trusted_assets', index, 'parameters'],
        `可信资产 ${asset.name}：声明的参数 ${sorted(declared)} 与 SQL 中的占位符 ${sorted(used)} 不一致`,
      );
    }
    checkSql(asset.sql, ['trusted_assets', index, 'sql'], '可信资产 SQL ');
  });
  return errors;
}

export function agentsBackend(options: AgentsBackendOptions = {}): AgentsBackend {
  const accessible = options.accessible ?? (() => true);
  const workspace = workspaceHandler({
    definitions: options.definitions ?? [SALES],
    accessible,
  });
  const chat = chatBackend({
    agents: workspace.definitions.map((definition) => ({
      id: definition.id,
      name: definition.name,
      description: definition.description,
    })),
  });
  const evaluations: Evaluation[] = [];
  const reads = new Map<string, number>();
  const catalog = new Set((workspace.tables ?? SAMPLE_TABLES).map((item) => item.name));
  let clock = 0;
  const tick = (): string => {
    clock += 1000;
    return new Date(BASE_TIME + clock).toISOString();
  };

  const summaryOf = (evaluation: Evaluation) => {
    const { results: _results, ...summary } = evaluation;
    return summary;
  };
  const resultOf = (benchmark: Benchmark, index: number): BenchmarkResult => ({
    question: benchmark.question,
    passed: true,
    generated_sql: benchmark.expected_sql ?? 'SELECT 1',
    detail: 'result sets match',
    error: null,
    columns: ['n'],
    rows: [[52]],
    row_count: 1,
    expected_columns: ['n'],
    expected_rows: [[52]],
    expected_row_count: 1,
    ...(options.evaluate?.(benchmark, index) ?? {}),
  });
  /** 每读一次详情，评测前进一题；读满 runningReads 次后完成。 */
  const advance = (evaluation: Evaluation, definition: AgentDefinition): void => {
    if (evaluation.status !== 'running') {
      return;
    }
    const count = (reads.get(evaluation.id) ?? 0) + 1;
    reads.set(evaluation.id, count);
    const finishing = count > (options.runningReads ?? 0);
    const done = finishing ? evaluation.total : Math.min(evaluation.total, count);
    evaluation.results = definition.benchmarks.slice(0, done).map(resultOf);
    evaluation.completed = done;
    evaluation.passed = evaluation.results.filter((result) => result.passed).length;
    evaluation.accuracy = evaluation.total > 0 ? evaluation.passed / evaluation.total : 0;
    if (finishing) {
      evaluation.status = 'completed';
      evaluation.finished_at = tick();
    }
  };

  const save = (body: unknown, agentId: string | null): Response => {
    const definition = body as AgentDefinition;
    const errors = validateDefinition(definition, catalog);
    if (errors.length > 0) {
      return errorResponse(422, 'VALIDATION_ERROR', 'agent definition is invalid', errors);
    }
    if (agentId === null) {
      if (workspace.definitions.some((item) => item.id === definition.id)) {
        return errorResponse(409, 'ID_TAKEN', `标识已被占用：${definition.id}`);
      }
      workspace.definitions.push(definition);
      return jsonResponse(definition, 201);
    }
    const existing = workspace.definitions.find((item) => item.id === agentId);
    if (!existing) {
      return errorResponse(404, 'NOT_FOUND', `unknown agent: ${agentId}`);
    }
    Object.assign(existing, definition);
    return jsonResponse(existing);
  };

  const handler = (request: RecordedRequest): Response | undefined => {
    const fault = options.fault?.(request);
    if (fault) {
      return fault;
    }
    const { method, path } = request;
    const body = (request.body ?? {}) as Record<string, unknown>;

    if (path === '/api/v1/agent-definitions' && method === 'POST') {
      return save(body, null);
    }
    const definitionItem = /^\/api\/v1\/agent-definitions\/([^/]+)$/.exec(path);
    if (definitionItem && method === 'PUT') {
      return save(body, definitionItem[1]);
    }

    const evaluationItem =
      /^\/api\/v1\/agent-definitions\/([^/]+)\/evaluations(?:\/([^/]+))?$/.exec(path);
    if (evaluationItem) {
      const definition = workspace.definitions.find((item) => item.id === evaluationItem[1]);
      if (!definition) {
        return errorResponse(404, 'NOT_FOUND', `unknown agent: ${evaluationItem[1]}`);
      }
      const evaluationId = evaluationItem[2];
      if (method === 'POST' && !evaluationId) {
        if (!accessible(definition)) {
          return errorResponse(403, 'FORBIDDEN', '当前身份无权访问该 agent，无法运行评测');
        }
        if (definition.benchmarks.length === 0) {
          return errorResponse(422, 'NO_BENCHMARKS', '该 agent 没有基准题，请先添加基准题');
        }
        if (
          evaluations.some((item) => item.agent_id === definition.id && item.status === 'running')
        ) {
          return errorResponse(409, 'EVALUATION_RUNNING', '该 agent 已有评测在进行中');
        }
        const evaluation: Evaluation = {
          id: `eval-${evaluations.length + 1}`,
          agent_id: definition.id,
          agent_name: definition.name,
          user_id: request.userId ?? 'alice',
          status: 'running',
          total: definition.benchmarks.length,
          completed: 0,
          passed: 0,
          accuracy: 0,
          error: null,
          started_at: tick(),
          finished_at: null,
          results: [],
        };
        evaluations.unshift(evaluation);
        reads.set(evaluation.id, 0);
        return jsonResponse({ evaluation: summaryOf(evaluation) }, 202);
      }
      if (method === 'GET' && evaluationId) {
        const evaluation = evaluations.find((item) => item.id === evaluationId);
        if (!evaluation) {
          return errorResponse(404, 'NOT_FOUND', `unknown evaluation: ${evaluationId}`);
        }
        advance(evaluation, definition);
        return jsonResponse({ evaluation });
      }
      if (method === 'GET') {
        const mine = evaluations
          .filter((item) => item.agent_id === definition.id)
          .sort((a, b) => b.started_at.localeCompare(a.started_at));
        for (const evaluation of mine) {
          advance(evaluation, definition);
        }
        return jsonResponse({ evaluations: mine.map(summaryOf) });
      }
    }
    return undefined;
  };

  const composed = firstOf(handler, workspace.handler, chat.handler);
  const stub = installFetch(composed);
  return { stub, handler: composed, workspace, chat, evaluations };
}
