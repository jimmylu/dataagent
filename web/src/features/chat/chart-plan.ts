import { dimensionColumns, numericColumns, type Row } from './columns';

/** 分类色按固定顺序分配，最多八条系列；更多数值列不画。 */
export const MAX_SERIES = 8;
/** 饼图最多六片，其余合并为“其他”。 */
export const MAX_PIE_SLICES = 6;

export type ChartPlan =
  | { ok: true; dimension: string; series: string[]; droppedSeries: string[] }
  | { ok: false; reason: string };

/** 结果能不能画图：需要同时有维度列（分类轴）与数值列（数值轴）。 */
export function planChart(columns: readonly string[], rows: readonly Row[]): ChartPlan {
  if (rows.length === 0) {
    return { ok: false, reason: '没有数据行，无法画图。' };
  }
  if (columns.length < 2) {
    return { ok: false, reason: '结果只有一列，无法画图。' };
  }
  const numeric = numericColumns(columns, rows);
  const dimensions = dimensionColumns(columns, rows);
  if (numeric.length === 0) {
    return { ok: false, reason: '结果没有数值列，无法画图。' };
  }
  if (dimensions.length === 0) {
    return { ok: false, reason: '结果只有数值列，缺少维度列。' };
  }
  return {
    ok: true,
    dimension: dimensions[0],
    series: numeric.slice(0, MAX_SERIES),
    droppedSeries: numeric.slice(MAX_SERIES),
  };
}

export interface PieSlice {
  name: string;
  value: number;
  /** 合并出来的“其他”。 */
  other: boolean;
}

/** 饼图数据：一个数值列按维度列切分，从大到小，超出六片的部分合并。 */
export function pieSlices(
  rows: readonly Row[],
  dimension: string,
  valueColumn: string,
): PieSlice[] {
  const slices: PieSlice[] = [];
  for (const row of rows) {
    const value = row[valueColumn];
    if (typeof value !== 'number' || !Number.isFinite(value)) {
      continue;
    }
    const name = row[dimension];
    slices.push({
      name: name === null || name === undefined ? '—' : String(name),
      value,
      other: false,
    });
  }
  slices.sort((a, b) => b.value - a.value);
  if (slices.length <= MAX_PIE_SLICES) {
    return slices;
  }
  const head = slices.slice(0, MAX_PIE_SLICES - 1);
  const tail = slices.slice(MAX_PIE_SLICES - 1);
  return [
    ...head,
    { name: '其他', value: tail.reduce((sum, slice) => sum + slice.value, 0), other: true },
  ];
}
