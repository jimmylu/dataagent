from __future__ import annotations

from typing import Any

from fastapi import APIRouter, Depends, Query
from pydantic import BaseModel, Field

from genie.actions.sql import MAX_SQL_LENGTH, load_query
from genie.api.common import Platform, act, current_actor, get_platform
from genie.policy.identity import Actor

router = APIRouter(prefix="/api/v1/queries", tags=["queries"])

HISTORY_LIMIT = 50
MAX_HISTORY = 200


class Statement(BaseModel):
    sql: str = Field(min_length=1, max_length=MAX_SQL_LENGTH)


class Generate(BaseModel):
    instruction: str = Field(min_length=1, max_length=4000)
    sql: str | None = None


class SavedQuery(BaseModel):
    name: str = Field(min_length=1, max_length=200)
    sql: str = Field(min_length=1, max_length=MAX_SQL_LENGTH)


class Draft(BaseModel):
    sql: str = Field(max_length=MAX_SQL_LENGTH)


def _draft_id(actor: Actor) -> str:
    return f"sql-{actor.user_id}"


@router.post("/execute")
def execute(
    body: Statement,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """Run one read-only query as the identity, and record the attempt."""
    return act(platform, actor, "sql.run", sql=body.sql)


@router.post("/generate")
def generate(
    body: Generate,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """Write or rewrite a query for a request in plain language; it is not run."""
    return act(platform, actor, "sql.generate", **body.model_dump())


@router.post("/dashboards", status_code=201)
def create_dashboard_from_result(
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """A new dashboard whose first widget is a query result."""
    return act(platform, actor, "sql.create_dashboard", **body)


@router.post("/dashboards/{dashboard_id}/widgets", status_code=201)
def add_result_to_dashboard(
    dashboard_id: str,
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """A query result as a widget on an existing dashboard."""
    return act(platform, actor, "sql.add_to_dashboard", **{**body, "dashboard_id": dashboard_id})


@router.get("/history")
def list_history(
    limit: int = Query(HISTORY_LIMIT, ge=1, le=MAX_HISTORY),
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """The identity's own runs, newest first; another identity's history is not listed."""
    entries = [
        entry for entry in platform.store.list("history") if entry.get("user_id") == actor.user_id
    ]
    return {"entries": entries[:limit]}


@router.delete("/history", status_code=204)
def clear_history(
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    act(platform, actor, "sql.clear_history")


@router.get("/draft")
def get_draft(
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return {"draft": platform.store.get("drafts", _draft_id(actor))}


@router.put("/draft")
def put_draft(
    body: Draft,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    doc = platform.store.put(
        "drafts", _draft_id(actor), {"owner": actor.user_id, "page": "sql", "sql": body.sql}
    )
    return {"draft": doc}


@router.get("")
def list_queries(
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return {"queries": platform.store.list("queries")}


@router.post("", status_code=201)
def create_query(
    body: SavedQuery,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return act(platform, actor, "sql.save", name=body.name, sql=body.sql)["query"]


@router.get("/{query_id}")
def get_query(
    query_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return load_query(platform.store, query_id)


@router.put("/{query_id}")
def update_query(
    query_id: str,
    body: SavedQuery,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return act(platform, actor, "sql.save", query_id=query_id, name=body.name, sql=body.sql)["query"]


@router.delete("/{query_id}", status_code=204)
def delete_query(
    query_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    act(platform, actor, "sql.delete", query_id=query_id)
