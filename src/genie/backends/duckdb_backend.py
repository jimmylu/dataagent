from __future__ import annotations

import threading
from pathlib import Path

import duckdb

from genie.backends.base import ColumnMeta, ResultSet, TableMeta

_COLUMNS_SQL = """
SELECT schema_name, table_name, column_name, data_type, comment
FROM duckdb_columns()
WHERE NOT internal AND schema_name NOT IN ('information_schema', 'pg_catalog')
ORDER BY schema_name, table_name, column_index
"""
_TABLES_SQL = """
SELECT schema_name, table_name, comment
FROM duckdb_tables()
WHERE NOT internal AND schema_name NOT IN ('information_schema', 'pg_catalog')
"""


class DuckDbBackend:
    """Read-only DuckDB executor with a per-statement timeout."""

    def __init__(self, path: Path, timeout_s: float = 10.0) -> None:
        self.path = Path(path)
        self.timeout_s = timeout_s

    def _connect(self) -> duckdb.DuckDBPyConnection:
        return duckdb.connect(str(self.path), read_only=True)

    def execute(self, sql: str) -> ResultSet:
        con = self._connect()
        result: list[ResultSet] = []
        error: list[BaseException] = []

        def run() -> None:
            try:
                cursor = con.execute(sql)
                rows = cursor.fetchall()
                columns = [d[0] for d in cursor.description]
                result.append(ResultSet(columns=columns, rows=rows))
            except BaseException as exc:  # noqa: BLE001 - 捕获后在调用线程重新抛出，包括中断
                error.append(exc)

        worker = threading.Thread(target=run, daemon=True)
        worker.start()
        worker.join(self.timeout_s)
        if worker.is_alive():
            con.interrupt()
            worker.join(1.0)
            con.close()
            raise TimeoutError(f"query exceeded {self.timeout_s}s")
        con.close()
        if error:
            raise error[0]
        return result[0]

    def tables(self) -> dict[str, TableMeta]:
        con = self._connect()
        try:
            tables: dict[str, TableMeta] = {}
            for schema, name, comment in con.execute(_TABLES_SQL).fetchall():
                table = TableMeta(schema=schema, name=name, comment=comment)
                tables[table.fq_name] = table
            for schema, name, column, dtype, comment in con.execute(_COLUMNS_SQL).fetchall():
                table = tables.get(f"{schema}.{name}")
                if table is not None:
                    table.columns.append(ColumnMeta(name=column, data_type=dtype, comment=comment))
            return tables
        finally:
            con.close()
