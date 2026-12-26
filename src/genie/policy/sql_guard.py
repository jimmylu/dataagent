from __future__ import annotations

import sqlglot
from sqlglot import exp
from sqlglot.errors import SqlglotError

from genie.policy.store import Permissions

DIALECT = "duckdb"


class SqlGuardError(ValueError):
    """Raised when a query is rejected; the message is safe to show the model.

    ``reason`` and ``table`` let callers answer in their own terms (the platform
    API tells "no such table" from "not your table") without parsing the message.
    """

    def __init__(self, message: str, reason: str = "", table: str | None = None) -> None:
        super().__init__(message)
        self.reason = reason
        self.table = table


class SqlGuard:
    """Rewrites a read-only SELECT so row filters and column masks apply.

    Every base table is replaced by a subquery that selects the table's columns
    (masked where required) and applies the user's row filter. This holds for
    joins, CTEs and subqueries alike, and it is the single place where data
    authorization happens: tools must never call a backend directly.
    """

    def __init__(
        self,
        catalog: dict[str, list[str]],
        permissions: Permissions,
        allowed_tables: set[str],
        max_rows: int = 1000,
    ) -> None:
        self.catalog = catalog
        self.permissions = permissions
        self.allowed_tables = allowed_tables
        self.max_rows = max_rows

    def rewrite(self, sql: str) -> str:
        try:
            statements = sqlglot.parse(sql, read=DIALECT)
        except SqlglotError as exc:
            raise SqlGuardError(f"could not parse the query: {exc}", "parse_error") from exc
        if len(statements) != 1:
            raise SqlGuardError("only a single statement is allowed", "multiple_statements")
        tree = statements[0]
        if not isinstance(tree, exp.Query):
            raise SqlGuardError(
                f"only SELECT queries are allowed, got {type(tree).__name__}", "not_readonly"
            )
        self._apply(tree, depth=0)
        tree = self._cap_limit(tree)
        return tree.sql(dialect=DIALECT)

    def _cap_limit(self, tree: exp.Query) -> exp.Query:
        """Add a row cap, or lower one that is above the cap. Returns the new tree."""
        limit = tree.args.get("limit")
        current = None
        if limit is not None:
            try:
                current = int(limit.expression.this)
            except (AttributeError, TypeError, ValueError):
                current = None  # LIMIT ALL or a non-literal: cap it
        if current is None or current > self.max_rows:
            tree = tree.limit(self.max_rows)
        return tree

    def _apply(self, node: exp.Expression, depth: int) -> None:
        cte_names = {cte.alias_or_name for cte in node.find_all(exp.CTE)}
        for table in list(node.find_all(exp.Table)):
            if table.name in cte_names and not table.db:
                continue  # a reference to a CTE defined in the same query
            fq = f"{table.db}.{table.name}" if table.db else table.name
            if fq not in self.allowed_tables:
                raise SqlGuardError(
                    f"table {fq} is not available; use a schema-qualified table "
                    "from the agent's table list",
                    "not_available",
                    fq,
                )
            if not self.permissions.allows(fq):
                raise SqlGuardError(
                    f"table {fq} is not authorized for this user", "not_authorized", fq
                )
            columns = self.catalog.get(fq)
            if columns is None:
                raise SqlGuardError(f"unknown table {fq}", "unknown_table", fq)
            select = exp.select(
                *[
                    exp.alias_(
                        sqlglot.parse_one(self.permissions.column_masks[(fq, column)], read=DIALECT),
                        column,
                    )
                    if (fq, column) in self.permissions.column_masks
                    else exp.column(column)
                    for column in columns
                ]
            ).from_(table.copy())
            predicate_sql = self.permissions.row_filters.get(fq)
            if predicate_sql and depth < 2:
                predicate = sqlglot.parse_one(predicate_sql, read=DIALECT)
                self._apply(predicate, depth + 1)
                select = select.where(predicate)
            table.replace(
                exp.Subquery(
                    this=select,
                    alias=exp.TableAlias(this=exp.to_identifier(table.alias_or_name)),
                )
            )
