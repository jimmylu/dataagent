/**
 * 目录页 → SQL 工作区的一次性交接。
 *
 * 路由不携带 SQL 文本：目录页把预填的查询写进 sessionStorage 后跳转，
 * SQL 工作区挂载时取走并立即删除，所以刷新或再次进入不会重复预填。
 */

const HANDOFF_KEY = 'genie:sql-handoff';

export interface SqlHandoff {
  sql: string;
  /** 来源表。 */
  table: string;
}

export function writeSqlHandoff(handoff: SqlHandoff): void {
  try {
    window.sessionStorage.setItem(HANDOFF_KEY, JSON.stringify(handoff));
  } catch {
    // 存储不可用（隐私模式等）时放弃预填，SQL 工作区照常打开。
  }
}

/** 取走交接内容；键只读一次，读取后立即删除。内容不合法时按没有交接处理。 */
export function takeSqlHandoff(): SqlHandoff | null {
  let raw: string | null = null;
  try {
    raw = window.sessionStorage.getItem(HANDOFF_KEY);
    window.sessionStorage.removeItem(HANDOFF_KEY);
  } catch {
    return null;
  }
  if (!raw) {
    return null;
  }
  try {
    const parsed = JSON.parse(raw) as Partial<SqlHandoff> | null;
    if (typeof parsed?.sql === 'string' && typeof parsed.table === 'string') {
      return { sql: parsed.sql, table: parsed.table };
    }
  } catch {
    // 交接内容不是合法 JSON：当作没有交接。
  }
  return null;
}

/** 对一张表的预填查询。 */
export function tableQuery(table: string): string {
  return `SELECT * FROM ${table} LIMIT 100`;
}
