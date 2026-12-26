import type { CompletionTable } from '@/lib/api';

export interface SqlCompletionTable {
  label: string;
  type: 'table';
}

export interface SqlCompletion {
  /** 库 → 表 → 列名。 */
  schema: Record<string, Record<string, string[]>>;
  /** 限定表名（库.表），在顶层按名字的一部分也能补全。 */
  tables: SqlCompletionTable[];
}

/**
 * 编辑器的补全候选：接口给出的每张表（已按当前身份的权限过滤）及其列。
 */
export function buildSqlCompletion(tables: readonly CompletionTable[]): SqlCompletion {
  const schema: Record<string, Record<string, string[]>> = {};
  const completionTables: SqlCompletionTable[] = [];
  for (const table of tables) {
    const tablesInSchema = schema[table.schema] ?? {};
    tablesInSchema[table.table] = [...table.columns];
    schema[table.schema] = tablesInSchema;
    completionTables.push({ label: table.name, type: 'table' });
  }
  return { schema, tables: completionTables };
}
