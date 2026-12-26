import type {
  AgentDefinition,
  AgentDefinitionDetail,
  FieldError,
  KnowledgeStore,
  TrustedAssetParam,
} from '@/lib/api';
import { isApiError } from '@/lib/api';

/** 定义相关的纯函数：规范化、比较与字段级错误的定位。 */

/** 与后端 `AGENT_ID` 相同的规则：草稿按 agent 的标识存放，标识必须是安全的文件名。 */
export const AGENT_ID_PATTERN = /^[a-z0-9][a-z0-9_-]{0,63}$/;
export const AGENT_ID_MESSAGE =
  '标识只能由小写字母、数字、下划线与连字符组成，以字母或数字开头，最长 64 个字符';

export function emptyDefinition(agentId: string, name = ''): AgentDefinition {
  return {
    id: agentId,
    name,
    description: '',
    tables: [],
    knowledge_store: { synonyms: {}, joins: [], sql_expressions: {}, column_values: {} },
    instructions: '',
    example_sql: [],
    trusted_assets: [],
    benchmarks: [],
  };
}

function record(value: unknown): Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

function text(value: unknown): string {
  return typeof value === 'string' ? value : '';
}

function items<T>(value: unknown, map: (item: Record<string, unknown>) => T): T[] {
  return Array.isArray(value) ? value.map((item) => map(record(item))) : [];
}

function textMap(value: unknown): Record<string, string> {
  return Object.fromEntries(Object.entries(record(value)).map(([key, item]) => [key, text(item)]));
}

function knowledgeStoreOf(value: unknown): KnowledgeStore {
  const store = record(value);
  return {
    synonyms: textMap(store.synonyms),
    joins: items(store.joins, (join) => ({ left: text(join.left), right: text(join.right) })),
    sql_expressions: textMap(store.sql_expressions),
    column_values: Object.fromEntries(
      Object.entries(record(store.column_values)).map(([key, item]) => [
        key,
        Array.isArray(item) ? item.map(text) : [],
      ]),
    ),
  };
}

function parametersOf(value: unknown): TrustedAssetParam[] {
  return items(value, (parameter) => ({
    name: text(parameter.name),
    type: text(parameter.type),
    required: parameter.required !== false,
  }));
}

/**
 * 把服务端给的内容整理成表单用的定义：字段齐全、顺序固定。
 * 草稿可以是不完整的，缺什么就补成空值；键顺序固定，JSON 比较才有意义。
 */
export function normalizeDefinition(input: unknown, agentId: string): AgentDefinition {
  const raw = record(input);
  return {
    id: text(raw.id) || agentId,
    name: text(raw.name),
    description: text(raw.description),
    tables: Array.isArray(raw.tables) ? raw.tables.map(text) : [],
    knowledge_store: knowledgeStoreOf(raw.knowledge_store),
    instructions: text(raw.instructions),
    example_sql: items(raw.example_sql, (example) => ({
      question: text(example.question),
      sql: text(example.sql),
    })),
    trusted_assets: items(raw.trusted_assets, (asset) => ({
      name: text(asset.name),
      description: text(asset.description),
      parameters: parametersOf(asset.parameters),
      sql: text(asset.sql),
    })),
    benchmarks: items(raw.benchmarks, (benchmark) => ({
      question: text(benchmark.question),
      expected_sql: typeof benchmark.expected_sql === 'string' ? benchmark.expected_sql : null,
    })),
  };
}

/** 详情比定义多一个 `accessible`；表单只保留定义的字段。 */
export function definitionOf(detail: AgentDefinitionDetail | AgentDefinition): AgentDefinition {
  return normalizeDefinition(detail, detail.id);
}

export function sameDefinition(left: AgentDefinition, right: AgentDefinition): boolean {
  return JSON.stringify(left) === JSON.stringify(right);
}

export function removeAt<T>(list: readonly T[], index: number): T[] {
  return list.filter((_item, position) => position !== index);
}

/** 后端 422 的 `details`：每个错误带字段路径（`loc`）、说明与类型。 */
export function fieldErrorsOf(error: unknown): FieldError[] {
  if (!isApiError(error) || !Array.isArray(error.details)) {
    return [];
  }
  return error.details.flatMap((item) => {
    const { loc, message, type } = record(item);
    if (!Array.isArray(loc) || typeof message !== 'string') {
      return [];
    }
    const path = loc.filter(
      (part): part is string | number => typeof part === 'string' || typeof part === 'number',
    );
    return [
      {
        // 统一错误体里字段路径不带 `body` 前缀；带上时去掉。
        loc: path[0] === 'body' ? path.slice(1) : path,
        message,
        type: typeof type === 'string' ? type : 'value_error',
      },
    ];
  });
}

export interface ErrorDescription {
  title: string;
  message: string;
}

/** 写操作失败时给用户看的标题与说明。 */
export function describeError(error: unknown, fieldErrorCount = 0): ErrorDescription {
  if (isApiError(error)) {
    if (error.status === 403) {
      return { title: '无权访问', message: error.message };
    }
    if (error.status === 404) {
      return { title: '未找到', message: error.message };
    }
    if (error.code === 'ID_TAKEN') {
      return { title: '标识已被占用', message: error.message };
    }
    if (error.status === 422) {
      return {
        title: '定义校验未通过',
        message:
          fieldErrorCount > 0
            ? `有 ${fieldErrorCount} 处字段有问题，修正后再保存。`
            : error.message,
      };
    }
  }
  return {
    title: '操作失败',
    message: error instanceof Error ? error.message : String(error),
  };
}

export function formatAccuracy(accuracy: number): string {
  return `${Math.round(accuracy * 100)}%`;
}

/** 保存前清掉编辑过程中留下的空行：取值字典里的空取值不该进正式定义。 */
export function toPayload(definition: AgentDefinition): AgentDefinition {
  const { column_values: columnValues, ...rest } = definition.knowledge_store;
  return {
    ...definition,
    knowledge_store: {
      ...rest,
      column_values: Object.fromEntries(
        Object.entries(columnValues).map(([column, values]) => [
          column,
          values.filter((value) => value.trim().length > 0),
        ]),
      ),
    },
  };
}
