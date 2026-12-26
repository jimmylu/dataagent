from __future__ import annotations

from typing import Any

from fastapi import APIRouter, Depends

from genie.agents.definition import AgentDefinition, AgentInvalid
from genie.agents.draft import check_id, draft_id
from genie.agents.store import api_error
from genie.api.common import Platform, act, current_actor, get_platform
from genie.api.errors import ApiError
from genie.policy.identity import Actor
from genie.validation import field_error

router = APIRouter(prefix="/api/v1/agent-definitions", tags=["agent-definitions"])


def _agent(platform: Platform, agent_id: str) -> AgentDefinition:
    try:
        return platform.registry.get(agent_id)
    except KeyError:
        raise ApiError(404, "NOT_FOUND", f"unknown agent: {agent_id}") from None


def _accessible(platform: Platform, actor: Actor, agent: AgentDefinition) -> bool:
    permissions = platform.permissions(actor)
    return any(permissions.allows(table) for table in agent.tables)


def _check_id(agent_id: str) -> None:
    """A draft is filed under its agent's id, so that id has to be a safe name."""
    try:
        check_id(agent_id)
    except AgentInvalid as exc:
        raise api_error(exc) from exc


@router.get("")
def list_definitions(
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """Every registered agent, whether or not the identity may use it."""
    agents = sorted(platform.registry.list(), key=lambda a: a.id)
    return {
        "agents": [
            {
                "id": agent.id,
                "name": agent.name,
                "description": agent.description,
                "tables": agent.tables,
                "accessible": _accessible(platform, actor, agent),
                "example_count": len(agent.example_sql),
                "trusted_asset_count": len(agent.trusted_assets),
                "benchmark_count": len(agent.benchmarks),
            }
            for agent in agents
        ]
    }


@router.post("", status_code=201)
def create_definition(
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    saved = act(
        platform, actor, "agent.save", agent_id=str(body.get("id") or ""), definition=body, only="create"
    )
    return saved["agent"]


@router.get("/{agent_id}")
def get_definition(
    agent_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    agent = _agent(platform, agent_id)
    return {**agent.model_dump(), "accessible": _accessible(platform, actor, agent)}


@router.put("/{agent_id}")
def update_definition(
    agent_id: str,
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    saved = act(platform, actor, "agent.save", agent_id=agent_id, definition=body, only="update")
    return saved["agent"]


@router.delete("/{agent_id}", status_code=204)
def delete_definition(
    agent_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    act(platform, actor, "agent.delete", agent_id=agent_id)


@router.get("/{agent_id}/draft")
def get_draft(
    agent_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    _check_id(agent_id)
    return {"draft": platform.store.get("drafts", draft_id(actor.user_id, agent_id))}


@router.put("/{agent_id}/draft")
def put_draft(
    agent_id: str,
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    """Keep a definition being edited, valid or not, until it is saved or discarded."""
    _check_id(agent_id)
    definition = body.get("definition")
    if not isinstance(definition, dict):
        raise ApiError(
            422,
            "VALIDATION_ERROR",
            "agent definition is invalid",
            [field_error(["definition"], "需要定义内容", "missing")],
        )
    doc = platform.store.put(
        "drafts",
        draft_id(actor.user_id, agent_id),
        {
            "owner": actor.user_id,
            "agent_id": agent_id,
            "page": "agents",
            "definition": definition,
        },
    )
    return {"draft": doc}


@router.delete("/{agent_id}/draft", status_code=204)
def delete_draft(
    agent_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    _check_id(agent_id)
    platform.store.delete("drafts", draft_id(actor.user_id, agent_id))


@router.post("/{agent_id}/evaluations", status_code=202)
def start_evaluation(
    agent_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return {"evaluation": platform.evaluations.start(actor, agent_id)}


@router.get("/{agent_id}/evaluations")
def list_evaluations(
    agent_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    _agent(platform, agent_id)
    return {"evaluations": platform.evaluations.list(agent_id)}


@router.get("/{agent_id}/evaluations/{evaluation_id}")
def get_evaluation(
    agent_id: str,
    evaluation_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    _agent(platform, agent_id)
    return {"evaluation": platform.evaluations.get(agent_id, evaluation_id)}
