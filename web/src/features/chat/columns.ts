/** 结果列的判定：图表与表格的数值列都按这里的规则识别。 */

export type Row = Record<string, unknown>;

/** 列里的值全部是有限数字（空值忽略）时算数值列；至少要有一个值。 */
export function isNumericColumn(rows: readonly Row[], column: string): boolean {
  let seen = false;
  for (const row of rows) {
    const value = row[column];
    if (value === null || value === undefined) {
      continue;
    }
    if (typeof value !== 'number' || !Number.isFinite(value)) {
      return false;
    }
    seen = true;
  }
  return seen;
}

export function numericColumns(columns: readonly string[], rows: readonly Row[]): string[] {
  return columns.filter((column) => isNumericColumn(rows, column));
}

export function dimensionColumns(columns: readonly string[], rows: readonly Row[]): string[] {
  return columns.filter((column) => !isNumericColumn(rows, column));
}
