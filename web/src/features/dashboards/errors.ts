import { ApiError, type FieldError, isApiError } from '@/lib/api';

/** 后端 422 给出的字段级错误里的一条。 */
export interface FieldIssue {
  /** `loc` 用点连起来的路径，例如 `filters.0.name`。 */
  path: string;
  /** `loc` 里最后一个字符串段，即字段名。 */
  field: string;
  /** `loc` 里最后一个数字段（列表下标），没有则为 null。 */
  index: number | null;
  message: string;
}

function isFieldError(value: unknown): value is FieldError {
  if (typeof value !== 'object' || value === null) {
    return false;
  }
  const candidate = value as Partial<FieldError>;
  return Array.isArray(candidate.loc) && typeof candidate.message === 'string';
}

/** 把 422 的 `details`（`[{loc, message, type}]`）整理成按字段归类的错误。 */
export function fieldIssues(error: unknown): FieldIssue[] {
  if (!isApiError(error) || !Array.isArray(error.details)) {
    return [];
  }
  const issues: FieldIssue[] = [];
  for (const detail of error.details) {
    if (!isFieldError(detail)) {
      continue;
    }
    const field = [...detail.loc]
      .reverse()
      .find((part): part is string => typeof part === 'string');
    if (!field) {
      continue;
    }
    const index = [...detail.loc]
      .reverse()
      .find((part): part is number => typeof part === 'number');
    issues.push({
      path: detail.loc.map(String).join('.'),
      field,
      index: index ?? null,
      message: detail.message,
    });
  }
  return issues;
}

/** 某个字段的错误信息；没有则为空数组。 */
export function issuesOfField(error: unknown, field: string): string[] {
  return fieldIssues(error)
    .filter((issue) => issue.field === field)
    .map((issue) => issue.message);
}

/** 后端判定缺少的字段映射（`INVALID_MAPPING` 的 `details.missing`）。 */
export function missingMappingFields(error: unknown): string[] {
  if (!isApiError(error)) {
    return [];
  }
  const details = error.details as { missing?: unknown } | null | undefined;
  if (!details || !Array.isArray(details.missing)) {
    return [];
  }
  return details.missing.filter((field): field is string => typeof field === 'string');
}

/** 组件取数失败：按错误码还原成 ApiError，交给统一的错误呈现。 */
export function widgetFailure(error: { code: string; message: string }): ApiError {
  return new ApiError(error.code === 'FORBIDDEN' ? 403 : 500, error.code, error.message);
}

/** 404 显示“未找到”；其余交给 ErrorState 自己判断（403 → 无权访问，其他 → 加载失败）。 */
export function errorTitle(error: unknown): string | undefined {
  return isApiError(error) && error.status === 404 ? '未找到' : undefined;
}

/** 表单级的错误说明：不是字段级错误的那些。 */
export function formError(error: unknown): string | null {
  if (!error) {
    return null;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}
