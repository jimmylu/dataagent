/** 登记给 Genie Code 的 SQL 最长多少字符；超出的部分截掉并标明。 */
const SQL_CONTEXT_LIMIT = 2000;

export function truncateSql(sql: string, limit = SQL_CONTEXT_LIMIT): string {
  return sql.length > limit ? `${sql.slice(0, limit)}…` : sql;
}
