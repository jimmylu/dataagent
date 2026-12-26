from __future__ import annotations

import json
import math
import re
from datetime import date
from typing import Any

import sqlglot
from langchain.tools import ToolRuntime, tool
from sqlglot import exp

from genie.agents.definition import AgentDefinition, TrustedAsset
from genie.backends.base import SqlBackend, TableMeta
from genie.policy.identity import UnknownUser
from genie.policy.sql_guard import DIALECT, SqlGuard, SqlGuardError
from genie.policy.store import PolicyStore
from genie.runtime.context import GenieContext, SqlArtifact

MAX_ROWS = 1000


def build_guard(
    agent: AgentDefinition,
    catalog: dict[str, TableMeta],
    policy: PolicyStore,
    user_id: str,
    max_rows: int = MAX_ROWS,
) -> SqlGuard:
    """The guard for one user on one agent: agent tables ∩ the user's tables."""
    user = policy.user(user_id)
    return SqlGuard(
        catalog={name: [c.name for c in meta.columns] for name, meta in catalog.items()},
        permissions=policy.permissions(user),
        allowed_tables=set(agent.tables),
        max_rows=max_rows,
    )


def _run(guard: SqlGuard, backend: SqlBackend, sql: str, context: GenieContext) -> str:
    try:
        rewritten = guard.rewrite(sql)
    except SqlGuardError as exc:
        return f"ERROR: {exc}"
    try:
        result = backend.execute(rewritten)
    except TimeoutError as exc:
        return f"ERROR: {exc}"
    except Exception as exc:  # shown to the model so it can fix the SQL
        return f"ERROR: database rejected the query: {exc}"
    rows = [dict(zip(result.columns, row)) for row in result.rows]
    context.artifacts.append(SqlArtifact(sql=rewritten, columns=result.columns, rows=rows))
    return json.dumps(
        {"sql": rewritten, "columns": result.columns, "rows": rows, "row_count": len(rows)},
        ensure_ascii=False,
        default=str,
    )


def _as_integer(value: Any) -> int | None:
    """A whole number, however the caller wrote it; None when it is not one.

    Models regularly send "3" or 3.0 for an integer parameter. Only digits are
    accepted from text, so nothing that is not a plain number gets through.
    """
    if isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value
    if isinstance(value, float):
        return int(value) if value.is_integer() else None
    if isinstance(value, str) and re.fullmatch(r"\s*[+-]?\d+\s*", value):
        return int(value)
    return None


def _as_number(value: Any) -> int | float | None:
    """A finite number, however the caller wrote it; None when it is not one."""
    if isinstance(value, bool):
        return None
    if isinstance(value, (int, float)):
        return value
    if isinstance(value, str):
        try:
            parsed = float(value)
        except ValueError:
            return None
        return parsed if math.isfinite(parsed) else None
    return None


def _bind_params(asset: TrustedAsset, params: dict[str, Any]) -> dict[str, Any] | str:
    """Type-check the caller's parameters against the asset's declaration.

    Returns the values to bind, or an error message. Values are bound as SQL
    literals afterwards, never spliced into the statement text.
    """
    declared = {p.name: p for p in asset.parameters}
    unknown = set(params) - set(declared)
    if unknown:
        return f"ERROR: unknown parameters {sorted(unknown)}"
    values: dict[str, Any] = {}
    for name, spec in declared.items():
        if name not in params:
            if spec.required:
                return f"ERROR: missing parameter {name}"
            values[name] = None
            continue
        value = params[name]
        ok = True
        if spec.type == "integer":
            coerced = _as_integer(value)
            ok = coerced is not None
            value = coerced
        elif spec.type == "number":
            coerced = _as_number(value)
            ok = coerced is not None
            value = coerced
        elif spec.type == "string":
            ok = isinstance(value, str)
        elif spec.type == "date":
            try:
                date.fromisoformat(value)
                ok = True
            except (TypeError, ValueError):
                ok = False
        else:
            return f"ERROR: parameter {name} has unsupported type {spec.type}"
        if not ok:
            return f"ERROR: parameter {name} must be {spec.type}"
        values[name] = value
    return values


def build_tools(
    agent: AgentDefinition,
    catalog: dict[str, TableMeta],
    backend: SqlBackend,
    policy: PolicyStore,
    max_rows: int = MAX_ROWS,
) -> list:
    """The three tools every Genie Agent gets. None of them bypasses the guard."""

    @tool
    def describe_table(table: str, runtime: ToolRuntime[GenieContext]) -> str:
        """Return the columns, types and comments of one table. Use a schema-qualified name such as sales.orders."""
        meta = catalog.get(table)
        if meta is None or table not in agent.tables:
            return f"ERROR: unknown table {table}; available: {', '.join(agent.tables)}"
        return "\n".join(
            f"{c.name}\t{c.data_type}\t{c.comment or ''}" for c in meta.columns
        )

    @tool
    def run_sql(sql: str, runtime: ToolRuntime[GenieContext]) -> str:
        """Execute one read-only SELECT and return the rows as JSON. Always schema-qualify table names."""
        try:
            guard = build_guard(agent, catalog, policy, runtime.context.user_id, max_rows)
        except UnknownUser:
            return "ERROR: unknown user"
        return _run(guard, backend, sql, runtime.context)

    @tool
    def run_trusted_asset(
        name: str, params: dict[str, Any], runtime: ToolRuntime[GenieContext]
    ) -> str:
        """Run a verified, parameterized query by its name. Prefer this over run_sql when one fits."""
        asset = next((a for a in agent.trusted_assets if a.name == name), None)
        if asset is None:
            return f"ERROR: unknown trusted asset {name}"
        values = _bind_params(asset, params)
        if isinstance(values, str):
            return values
        try:
            tree = sqlglot.parse_one(asset.sql, read=DIALECT)
        except sqlglot.errors.SqlglotError as exc:
            return f"ERROR: could not parse the trusted asset: {exc}"
        for placeholder in list(tree.find_all(exp.Placeholder)):
            placeholder.replace(exp.convert(values[placeholder.name]))
        try:
            guard = build_guard(agent, catalog, policy, runtime.context.user_id, max_rows)
        except UnknownUser:
            return "ERROR: unknown user"
        return _run(guard, backend, tree.sql(dialect=DIALECT), runtime.context)

    return [describe_table, run_sql, run_trusted_asset]
