import { isApiError } from '@/lib/api';

interface ValidationDetail {
  loc?: unknown;
  message?: unknown;
  type?: unknown;
}

export interface FieldError {
  field: string;
  message: string;
}

const FIELD_LABELS: Record<string, string> = {
  sql: 'SQL',
  name: '名称',
  instruction: '要求',
};

const TYPE_MESSAGES: Record<string, string> = {
  missing: '不能为空',
  string_too_short: '不能为空',
  string_too_long: '超过长度上限',
  value_error: '格式不正确',
};

/** 后端 422 的校验明细：`details` 是 `[{loc, message, type}]`。 */
export function fieldErrors(error: unknown): FieldError[] {
  if (!isApiError(error) || !Array.isArray(error.details)) {
    return [];
  }
  const errors: FieldError[] = [];
  for (const detail of error.details as ValidationDetail[]) {
    const loc = Array.isArray(detail?.loc) ? detail.loc : [];
    const field = String(loc.at(-1) ?? '');
    const type = typeof detail?.type === 'string' ? detail.type : '';
    const raw = typeof detail?.message === 'string' ? detail.message : '';
    const message = TYPE_MESSAGES[type] ?? raw;
    if (field && message) {
      errors.push({ field, message });
    }
  }
  return errors;
}

/** 某个字段的校验错误，带上字段名；没有时返回 null。 */
export function fieldErrorText(error: unknown, field: string): string | null {
  const found = fieldErrors(error).find((item) => item.field === field);
  return found ? `${FIELD_LABELS[field] ?? field}：${found.message}` : null;
}
