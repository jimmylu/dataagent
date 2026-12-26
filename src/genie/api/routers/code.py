from __future__ import annotations

from typing import Any, Literal

from fastapi import APIRouter, Depends, Request
from fastapi.responses import JSONResponse, StreamingResponse
from pydantic import BaseModel, Field

from genie.api.common import Platform, current_actor, get_platform
from genie.policy.identity import Actor

router = APIRouter(prefix="/api/v1/code", tags=["code"])

SSE_HEADERS = {"Cache-Control": "no-cache", "X-Accel-Buffering": "no"}


class Selection(BaseModel):
    type: str
    id: str


class PageContext(BaseModel):
    page: Literal["chat", "sql", "dashboards", "catalog", "agents", "governance"]
    title: str | None = None
    selection: Selection | None = None
    summary: dict[str, Any] | None = None


class Message(BaseModel):
    text: str = Field(min_length=1, max_length=4000)
    context: PageContext


class Stop(BaseModel):
    turn_id: str


@router.get("/conversation")
def get_conversation(
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return platform.code.conversation(actor)


@router.post("/messages")
async def send_message(
    body: Message,
    request: Request,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    runner = platform.code.start_turn(actor, body.text, body.context.model_dump(exclude_none=True))
    return StreamingResponse(runner.stream(request), media_type="text/event-stream", headers=SSE_HEADERS)


@router.post("/stop")
def stop_turn(
    body: Stop,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    result = platform.code.stop(actor, body.turn_id)
    return JSONResponse(result, status_code=202 if result["status"] == "stopping" else 200)


@router.post("/steps/{turn_id}/{step_id}/confirm")
def confirm_step(
    turn_id: str,
    step_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return platform.code.confirm(actor, turn_id, step_id)


@router.post("/steps/{turn_id}/{step_id}/cancel")
def cancel_step(
    turn_id: str,
    step_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return platform.code.cancel(actor, turn_id, step_id)


@router.post("/steps/{turn_id}/{step_id}/undo")
def undo_step(
    turn_id: str,
    step_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return platform.code.undo(actor, turn_id, step_id)
