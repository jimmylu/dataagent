import type { AuditEntry, FieldError, PolicyDocument, TableDetail } from '@/lib/api';
import {
  errorResponse,
  type FetchHandler,
  type FetchStub,
  installFetch,
  jsonResponse,
} from '@/test/api-stub';
import {
  firstOf,
  type PartialHandler,
  type WorkspaceBackend,
  type WorkspaceData,
  workspaceHandler,
} from '@/test/workspace-backend';

/**
 * 治理页用的工作区桩：在共享的 workspaceHandler 外面补上策略保存的两件事——
 * 保存前按后端规则校验（`src/genie/policy/service.py` 的 validate_policy），
 * 以及每次保存都记一条审计（`src/genie/api/routers/policy.py`）。
 * 读取策略时返回副本，这样测试里模拟 Genie Code 改动后，页面能看出内容变了。
 */

const NOTICE = '演示级身份体系：策略编辑未接入真实认证，任何用户都可以编辑策略。';
const NAME = /^[a-z0-9][a-z0-9_-]{0,63}$/;
export const NAME_MESSAGE =
  '名称只能由小写字母、数字、下划线与连字符组成，以字母或数字开头，最长 64 个字符';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function fieldError(loc: (string | number)[], message: string): FieldError {
  return { loc, message, type: 'value_error' };
}

/** fnmatch 的 `*` 与 `?`；其余字符按字面匹配。 */
function matches(pattern: string, name: string): boolean {
  const source = pattern
    .replace(/[.+^${}()|[\]\\]/g, '\\$&')
    .replace(/\*/g, '.*')
    .replace(/\?/g, '.');
  return new RegExp(`^${source}$`).test(name);
}

/**
 * 能拼进 WHERE 的表达式。这里只认明显不是表达式的写法（语句、分号、没闭合的引号），
 * 完整的解析在后端用 sqlglot 做。
 */
function isExpression(sql: unknown): boolean {
  if (typeof sql !== 'string' || sql.trim() === '') {
    return false;
  }
  if (sql.includes(';')) {
    return false;
  }
  if (/^\s*(select|insert|update|delete|drop|create|alter)\b/i.test(sql)) {
    return false;
  }
  return (sql.match(/'/g)?.length ?? 0) % 2 === 0;
}

/** 与后端 validate_policy 相同的检查与错误位置。 */
export function validatePolicy(document: unknown, catalog: readonly TableDetail[]): FieldError[] {
  if (!isRecord(document)) {
    return [fieldError([], '策略必须是对象')];
  }
  const errors: FieldError[] = [];
  for (const key of Object.keys(document)) {
    if (key !== 'users' && key !== 'groups') {
      errors.push(fieldError([key], `未知字段：${key}`));
    }
  }
  const rawUsers = isRecord(document.users) ? document.users : {};
  const rawGroups = isRecord(document.groups) ? document.groups : {};
  if (document.users !== undefined && !isRecord(document.users)) {
    errors.push(fieldError(['users'], '必须是对象'));
  }
  if (document.groups !== undefined && !isRecord(document.groups)) {
    errors.push(fieldError(['groups'], '必须是对象'));
  }

  for (const [name, definition] of Object.entries(rawGroups)) {
    if (!NAME.test(name)) {
      errors.push(fieldError(['groups', name], NAME_MESSAGE));
      continue;
    }
    if (!isRecord(definition)) {
      errors.push(fieldError(['groups', name], '组必须是对象'));
      continue;
    }
    const tables = Array.isArray(definition.tables) ? definition.tables : [];
    tables.forEach((table, index) => {
      const known = typeof table === 'string' && catalog.some((item) => matches(table, item.name));
      if (!known) {
        errors.push(fieldError(['groups', name, 'tables', index], `表不存在：${String(table)}`));
      }
    });

    const rowFilters = Array.isArray(definition.row_filters) ? definition.row_filters : [];
    rowFilters.forEach((rule, index) => {
      const base = ['groups', name, 'row_filters', index];
      if (!isRecord(rule)) {
        errors.push(fieldError(base, '必须是对象'));
        return;
      }
      if (typeof rule.table !== 'string' || !catalog.some((item) => item.name === rule.table)) {
        errors.push(fieldError([...base, 'table'], `表不存在：${String(rule.table)}`));
      }
      if (!isExpression(rule.sql)) {
        errors.push(fieldError([...base, 'sql'], '行过滤必须是合法的 SQL 表达式'));
      }
    });

    const masks = Array.isArray(definition.column_masks) ? definition.column_masks : [];
    masks.forEach((rule, index) => {
      const base = ['groups', name, 'column_masks', index];
      if (!isRecord(rule)) {
        errors.push(fieldError(base, '必须是对象'));
        return;
      }
      const meta = catalog.find((item) => item.name === rule.table);
      if (!meta) {
        errors.push(fieldError([...base, 'table'], `表不存在：${String(rule.table)}`));
      } else if (
        typeof rule.column !== 'string' ||
        !meta.columns.some((column) => column.name === rule.column)
      ) {
        errors.push(
          fieldError([...base, 'column'], `列不存在：${String(rule.table)}.${String(rule.column)}`),
        );
      }
      if (!isExpression(rule.sql)) {
        errors.push(fieldError([...base, 'sql'], '列掩码必须是合法的 SQL 表达式'));
      }
    });
  }

  for (const [userId, entry] of Object.entries(rawUsers)) {
    if (!NAME.test(userId)) {
      errors.push(fieldError(['users', userId], NAME_MESSAGE));
      continue;
    }
    const names = isRecord(entry) && Array.isArray(entry.groups) ? entry.groups : [];
    names.forEach((name, index) => {
      if (typeof name !== 'string' || !(name in rawGroups)) {
        errors.push(fieldError(['users', userId, 'groups', index], `组不存在：${String(name)}`));
      }
    });
  }
  return errors;
}

/** 与后端 `_normalized` 相同的形状：每个组都列出三类规则。 */
function normalize(document: Record<string, unknown>): PolicyDocument {
  const users = isRecord(document.users) ? document.users : {};
  const groups = isRecord(document.groups) ? document.groups : {};
  return {
    users: Object.fromEntries(
      Object.entries(users).map(([userId, entry]) => [
        userId,
        {
          groups:
            isRecord(entry) && Array.isArray(entry.groups) ? [...(entry.groups as string[])] : [],
        },
      ]),
    ),
    groups: Object.fromEntries(
      Object.entries(groups).map(([name, definition]) => [
        name,
        {
          tables:
            isRecord(definition) && Array.isArray(definition.tables) ? [...definition.tables] : [],
          row_filters:
            isRecord(definition) && Array.isArray(definition.row_filters)
              ? [...definition.row_filters]
              : [],
          column_masks:
            isRecord(definition) && Array.isArray(definition.column_masks)
              ? [...definition.column_masks]
              : [],
        },
      ]),
    ),
  } as PolicyDocument;
}

export interface GovernanceBackend extends WorkspaceBackend {
  stub: FetchStub;
  /** 处理全部请求的函数：交给别的桩（例如 Genie Code 的）当兜底。 */
  fetchHandler: FetchHandler;
}

export function governanceBackend(data: WorkspaceData = {}): GovernanceBackend {
  const workspace = workspaceHandler(data);
  let auditCounter = 0;

  const handler: PartialHandler = (request) => {
    if (request.path === '/api/v1/policy' && request.method === 'GET') {
      return jsonResponse({
        demo: true,
        notice: NOTICE,
        policy: structuredClone(workspace.policy),
      });
    }
    if (request.path === '/api/v1/policy/effect' && request.method === 'GET') {
      // 后端对不存在的用户或不存在的表返回 404（`PolicyService.effect`）。
      const userId = request.search.get('user_id') ?? '';
      const table = request.search.get('table') ?? '';
      if (!workspace.policy.users[userId]) {
        return errorResponse(404, 'NOT_FOUND', `not found: ${userId}`);
      }
      if (!workspace.tables.some((item) => item.name === table)) {
        return errorResponse(404, 'NOT_FOUND', `not found: ${table}`);
      }
      return undefined;
    }
    if (request.path === '/api/v1/policy' && request.method === 'PUT') {
      const body = isRecord(request.body) ? request.body : {};
      const errors = validatePolicy(body.policy, workspace.tables);
      const record = (result: 'success' | 'failure', summary: string): void => {
        auditCounter += 1;
        const entry: AuditEntry = {
          id: `save-${auditCounter}`,
          ts: new Date(Date.parse('2026-12-25T02:00:00.000Z') + auditCounter * 1000).toISOString(),
          actor: { kind: 'user', user_id: request.userId ?? 'alice' },
          action: 'policy.save',
          resource: { type: 'policy', id: null },
          result,
          summary,
        };
        workspace.audit.unshift(entry);
      };
      if (errors.length > 0) {
        record('failure', `${errors.length} 项校验未通过`);
        return errorResponse(422, 'VALIDATION_ERROR', 'policy is invalid', errors);
      }
      const document = normalize(body.policy as Record<string, unknown>);
      workspace.policy.users = document.users;
      workspace.policy.groups = document.groups;
      record('success', '保存策略');
      return jsonResponse({
        demo: true,
        notice: NOTICE,
        policy: structuredClone(workspace.policy),
      });
    }
    return undefined;
  };

  const fetchHandler: FetchHandler = firstOf(handler, workspace.handler);
  return { ...workspace, stub: installFetch(fetchHandler), fetchHandler };
}
