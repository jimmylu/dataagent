import type { TableSummary } from '@/lib/api';

export interface TableGroup {
  schema: string;
  tables: TableSummary[];
}

/** 按库（schema）分组，库按名称排序，库内的表保持后端给出的顺序。 */
export function groupBySchema(tables: readonly TableSummary[]): TableGroup[] {
  const groups = new Map<string, TableSummary[]>();
  for (const table of tables) {
    const existing = groups.get(table.schema);
    if (existing) {
      existing.push(table);
    } else {
      groups.set(table.schema, [table]);
    }
  }
  return [...groups]
    .sort(([left], [right]) => left.localeCompare(right))
    .map(([schema, grouped]) => ({ schema, tables: grouped }));
}
