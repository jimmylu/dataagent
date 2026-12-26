from __future__ import annotations

from typing import Any

from fastapi import APIRouter, Depends, Query
from sqlglot import exp

from genie.api.common import Platform, act, current_actor, get_platform
from genie.api.errors import ApiError
from genie.api.queries import run_query
from genie.backends.base import TableMeta
from genie.policy.identity import Actor
from genie.policy.sql_guard import DIALECT

router = APIRouter(prefix="/api/v1/catalog", tags=["catalog"])

DEFAULT_SAMPLE = 20
MAX_SAMPLE = 100


def _summary(meta: TableMeta) -> dict[str, Any]:
    return {
        "name": meta.fq_name,
        "schema": meta.schema,
        "table": meta.name,
        "comment": meta.comment,
        "column_count": len(meta.columns),
    }


def _mentions(meta: TableMeta, needle: str) -> bool:
    """Does the table's name, its comment, or any column's name or comment mention the word?"""
    if needle in meta.fq_name.lower() or needle in (meta.comment or "").lower():
        return True
    return any(
        needle in column.name.lower() or needle in (column.comment or "").lower()
        for column in meta.columns
    )


def _readable(platform: Platform, actor: Actor, table: str) -> TableMeta:
    meta = platform.services.catalog.get(table)
    if meta is None:
        raise ApiError(404, "NOT_FOUND", f"unknown table: {table}")
    if not platform.permissions(actor).allows(table):
        raise ApiError(403, "FORBIDDEN", f"no access to table {table}")
    return meta


@router.get("/completion")
def completion(
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """Every table the identity may read with its column names: what the SQL editor completes from.

    One response for the whole catalog, so completion never depends on how much of
    it a page has loaded.
    """
    permissions = platform.permissions(actor)
    return {
        "tables": [
            {
                "name": meta.fq_name,
                "schema": meta.schema,
                "table": meta.name,
                "columns": [column.name for column in meta.columns],
            }
            for name, meta in sorted(platform.services.catalog.items())
            if permissions.allows(name)
        ]
    }


@router.get("/tables")
def list_tables(
    q: str = "",
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """Tables the identity may read, newest search term applied, in name order."""
    permissions = platform.permissions(actor)
    needle = q.strip().lower()
    return {
        "tables": [
            _summary(meta)
            for name, meta in sorted(platform.services.catalog.items())
            if permissions.allows(name) and (not needle or _mentions(meta, needle))
        ]
    }


@router.get("/tables/{table}")
def get_table(
    table: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    meta = _readable(platform, actor, table)
    return {
        **_summary(meta),
        "columns": [
            {"name": c.name, "type": c.data_type, "comment": c.comment} for c in meta.columns
        ],
    }


@router.get("/tables/{table}/sample")
def sample_rows(
    table: str,
    limit: int = Query(DEFAULT_SAMPLE, ge=1, le=MAX_SAMPLE),
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """A few rows of the table, read through the guard like any other query."""
    meta = _readable(platform, actor, table)
    source = exp.Table(
        this=exp.to_identifier(meta.name), db=exp.to_identifier(meta.schema)
    )
    sql = exp.select("*").from_(source).limit(limit).sql(dialect=DIALECT)
    result = run_query(platform, actor, sql, limit)
    # The page says how much of the table the sample covers. Counted through the
    # guard, so it is the identity's view of the table: row filters apply.
    count_sql = exp.select(exp.Count(this=exp.Star()).as_("n")).from_(source).sql(dialect=DIALECT)
    total = run_query(platform, actor, count_sql, 1)["rows"][0]["n"]
    return {
        "table": meta.fq_name,
        "limit": limit,
        "columns": result["columns"],
        "rows": result["rows"],
        "row_count": result["row_count"],
        "total_rows": total,
    }


@router.post("/tables/{table}/questions")
def suggest_questions(
    table: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """Questions worth asking about a table, for the identity that may read it."""
    return act(platform, actor, "catalog.suggest_questions", table=table)


@router.post("/tables/{table}/ask", status_code=201)
def open_in_chat(
    table: str,
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """A new chat session about a table, with the question to ask in it."""
    return act(platform, actor, "catalog.open_in_chat", **{**body, "table": table})
