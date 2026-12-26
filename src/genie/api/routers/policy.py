from __future__ import annotations

from typing import Any

from fastapi import APIRouter, Body, Depends

from genie.api.common import Platform, act, current_actor, get_platform
from genie.policy.identity import Actor
from genie.policy.service import PolicyService, api_error

router = APIRouter(prefix="/api/v1/policy", tags=["policy"])

DEMO_NOTICE = "演示级身份体系：策略编辑未接入真实认证，任何用户都可以编辑策略。"


def _service(platform: Platform) -> PolicyService:
    return PolicyService(platform.services)


@router.get("")
def get_policy(
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return {"demo": True, "notice": DEMO_NOTICE, "policy": _service(platform).read()}


@router.put("")
def save_policy(
    body: Any = Body(...),
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    envelope = body if isinstance(body, dict) else {"policy": body}
    saved = act(platform, actor, "policy.save", envelope)
    return {"demo": True, "notice": DEMO_NOTICE, "policy": saved["policy"]}


@router.get("/effect")
def preview_effect(
    user_id: str,
    table: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    try:
        return _service(platform).effect(user_id, table)
    except LookupError as exc:
        raise api_error(exc) from exc
