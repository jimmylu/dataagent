from __future__ import annotations

from fastapi import APIRouter, Depends

from genie.api.common import Platform, current_actor, get_platform
from genie.policy.identity import Actor

router = APIRouter(prefix="/api/v1/actions", tags=["actions"])


@router.get("")
def list_actions(
    page: str | None = None,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """What can be done on a page, by people and by Genie Code alike."""
    return platform.actions.describe(page)
