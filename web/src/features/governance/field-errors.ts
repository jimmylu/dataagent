import type { FieldError } from '@/lib/api';

/**
 * 后端 422 的 `details` 是 `[{loc, message, type}]`：`loc` 指向文档里的字段，
 * 例如 `["groups", "sales_east", "row_filters", 0, "sql"]`。字段级错误由表单映射到
 * 对应的输入框上；落不到任何输入框的错误（整份文档、users / groups 本身、未知字段）
 * 留在保存失败的说明里。
 */

function isFieldError(value: unknown): value is FieldError {
  if (typeof value !== 'object' || value === null) {
    return false;
  }
  const candidate = value as Partial<FieldError>;
  return (
    Array.isArray(candidate.loc) &&
    candidate.loc.every((part) => typeof part === 'string' || typeof part === 'number') &&
    typeof candidate.message === 'string'
  );
}

/** 解析 422 的 details；不是字段错误列表时得到空列表。 */
export function fieldErrorsFrom(details: unknown): FieldError[] {
  return Array.isArray(details) ? details.filter(isFieldError) : [];
}

/** 落不到页面上某个字段的错误（整份文档、users / groups 本身、未知字段）。 */
export function isDocumentError(error: FieldError): boolean {
  const [head] = error.loc;
  return error.loc.length <= 1 || (head !== 'users' && head !== 'groups');
}
