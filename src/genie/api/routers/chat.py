from __future__ import annotations

from typing import Any, Literal

from fastapi import APIRouter, Depends, Request
from fastapi.responses import JSONResponse, StreamingResponse
from pydantic import BaseModel, Field

from genie.api.common import Platform, act, current_actor, get_platform
from genie.policy.identity import Actor

router = APIRouter(prefix="/api/v1/chat", tags=["chat"])


class CreateSession(BaseModel):
    entry: Literal["one", "agent"]
    agent_id: str | None = None
    mode: Literal["chat", "agent"] = "chat"


class UpdateSession(BaseModel):
    title: str | None = Field(default=None, min_length=1, max_length=200)
    mode: Literal["chat", "agent"] | None = None


class Question(BaseModel):
    question: str = Field(min_length=1, max_length=4000)


@router.post("/sessions", status_code=201)
def create_session(
    body: CreateSession,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return platform.chat.create(actor, body.entry, body.agent_id, body.mode)


@router.get("/sessions")
def list_sessions(
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return platform.chat.list(actor)


@router.get("/sessions/{session_id}")
def get_session(
    session_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return platform.chat.get(actor, session_id)


@router.patch("/sessions/{session_id}")
def update_session(
    session_id: str,
    body: UpdateSession,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return platform.chat.update(actor, session_id, body.title, body.mode)


@router.delete("/sessions/{session_id}", status_code=204)
def delete_session(
    session_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    platform.chat.delete(actor, session_id)


@router.get("/suggestions")
def suggestions(
    entry: Literal["one", "agent"],
    agent_id: str | None = None,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return {"questions": platform.chat.suggestions(actor, entry, agent_id)}


@router.post("/sessions/{session_id}/messages")
async def send_message(
    session_id: str,
    body: Question,
    request: Request,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    runner = platform.chat.start_turn(actor, session_id, body.question)
    return StreamingResponse(
        runner.stream(request),
        media_type="text/event-stream",
        headers={"Cache-Control": "no-cache", "X-Accel-Buffering": "no"},
    )


@router.post("/sessions/{session_id}/messages/{message_id}/stop")
def stop_turn(
    session_id: str,
    message_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    result = platform.chat.stop(actor, session_id, message_id)
    return JSONResponse(result, status_code=202 if result["status"] == "stopping" else 200)


@router.post("/dashboards", status_code=201)
def create_dashboard_from_result(
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """A new dashboard whose first widget is a chat result."""
    return act(platform, actor, "chat.create_dashboard", **body)


@router.post("/dashboards/{dashboard_id}/widgets", status_code=201)
def add_result_to_dashboard(
    dashboard_id: str,
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """A chat result as a widget on an existing dashboard."""
    return act(platform, actor, "chat.add_to_dashboard", **{**body, "dashboard_id": dashboard_id})


@router.post("/followups")
def followups(
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return act(platform, actor, "chat.suggest_followups", **body)
