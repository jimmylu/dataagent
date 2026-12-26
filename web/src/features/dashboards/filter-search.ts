import type { DashboardFilter } from '@/lib/api';

/**
 * 地址栏里的筛选值：每个筛选一个 `f_<参数名>`，值按字符串存；没有值的筛选不出现在地址栏。
 * 前缀让筛选参数与 `id` 这类页面参数互不冲突。
 */
export const FILTER_PARAM_PREFIX = 'f_';

export function filterParam(name: string): string {
  return `${FILTER_PARAM_PREFIX}${name}`;
}

/** 用户明确设置过的筛选值；没有设置的筛选不在里面。 */
export type AppliedFilters = Record<string, string | number | null>;

/** 地址栏里某个筛选的值；类型不符或不在选项里的值按“没有”处理。 */
function parseFilterValue(filter: DashboardFilter, raw: string): string | number | undefined {
  if (filter.type === 'number') {
    const parsed = Number(raw);
    return Number.isFinite(parsed) ? parsed : undefined;
  }
  if (filter.options && !filter.options.includes(raw)) {
    return undefined;
  }
  return raw;
}

/** 地址栏 → 设置过的筛选值：只认当前仪表盘定义了的筛选。 */
export function valuesFromSearch(
  filters: readonly DashboardFilter[],
  search: Record<string, string | undefined>,
): AppliedFilters {
  const values: AppliedFilters = {};
  for (const filter of filters) {
    const raw = search[filterParam(filter.name)];
    if (raw === undefined) {
      continue;
    }
    const value = parseFilterValue(filter, raw);
    if (value !== undefined) {
      values[filter.name] = value;
    }
  }
  return values;
}

/** 筛选值 → 地址栏参数：没有值的筛选不写。 */
export function searchFromValues(
  filters: readonly DashboardFilter[],
  values: AppliedFilters,
): Record<string, string> {
  const params: Record<string, string> = {};
  for (const filter of filters) {
    const value = values[filter.name];
    if (value === null || value === undefined || value === '') {
      continue;
    }
    params[filterParam(filter.name)] = String(value);
  }
  return params;
}

/** 换掉地址栏里的筛选参数：页面参数照旧，旧的筛选参数（包括已不存在的筛选）全部去掉。 */
export function nextSearch(
  search: { id?: string },
  params: Record<string, string>,
): { id?: string } & Record<string, string> {
  return { ...(search.id === undefined ? {} : { id: search.id }), ...params };
}
