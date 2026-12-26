from __future__ import annotations

from typing import Literal

from fastapi import APIRouter, Depends, Query

from genie.api.common import Platform, current_actor, get_platform
from genie.policy.identity import Actor

router = APIRouter(prefix="/api/v1/audit", tags=["audit"])


@router.get("")
def list_audit(
    actor_kind: Literal["user", "genie-code"] | None = None,
    user_id: str | None = None,
    resource_type: str | None = None,
    result: Literal["success", "failure"] | None = None,
    limit: int = Query(100, ge=1, le=500),
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """Audit entries, newest first; every filter is optional and they combine with AND."""
    return {
        "entries": platform.audit.query(
            actor_kind=actor_kind,
            user_id=user_id,
            resource_type=resource_type,
            result=result,
            limit=limit,
        )
    }
