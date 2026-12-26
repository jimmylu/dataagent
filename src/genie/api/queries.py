from __future__ import annotations

from typing import Any

from genie.api.common import Platform
from genie.api.errors import ApiError
from genie.policy.identity import Actor
from genie.policy.sql_guard import SqlGuardError
from genie.runtime.query import guard_for


def _refusal(platform: Platform, exc: SqlGuardError, rejected: str) -> ApiError:
    if exc.table is not None:
        if exc.table not in platform.services.catalog:
            return ApiError(422, "UNKNOWN_TABLE", f"表不存在：{exc.table}")
        return ApiError(403, "FORBIDDEN", f"无权访问表 {exc.table}")
    return ApiError(422, rejected, str(exc))


def check_query(
    platform: Platform, actor: Actor, sql: str, max_rows: int, rejected: str = "QUERY_REJECTED"
) -> str:
    """Pass a query through the identity's guard without running it; returns the guarded SQL.

    ``rejected`` is the error code for a query the guard will not run at all,
    as opposed to one that names a table the identity may not read.
    """
    try:
        return guard_for(platform.services, actor.user_id, max_rows).rewrite(sql)
    except SqlGuardError as exc:
        raise _refusal(platform, exc, rejected) from exc


def run_query(platform: Platform, actor: Actor, sql: str, max_rows: int) -> dict[str, Any]:
    """Execute a query as the identity and return it in the shape every surface shows."""
    rewritten = check_query(platform, actor, sql, max_rows)
    try:
        result = platform.services.backend.execute(rewritten)
    except TimeoutError as exc:
        raise ApiError(504, "QUERY_TIMEOUT", str(exc)) from exc
    except Exception as exc:
        raise ApiError(500, "QUERY_FAILED", f"database rejected the query: {exc}") from exc
    rows = [dict(zip(result.columns, row)) for row in result.rows]
    return {"sql": rewritten, "columns": result.columns, "rows": rows, "row_count": len(rows)}
