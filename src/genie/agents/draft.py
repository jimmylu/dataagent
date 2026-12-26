from __future__ import annotations

import copy
import hashlib
from typing import Any

from genie.agents.definition import AGENT_ID, AGENT_ID_MESSAGE, AgentInvalid
from genie.validation import field_error


def draft_id(user_id: str, agent_id: str) -> str:
    """The workspace id of the draft one user is editing for one agent."""
    return "agent-" + hashlib.sha1(f"{user_id}:{agent_id}".encode()).hexdigest()[:20]


def check_id(agent_id: str) -> None:
    if not isinstance(agent_id, str) or not AGENT_ID.match(agent_id):
        raise AgentInvalid([field_error(["agent_id"], AGENT_ID_MESSAGE)])


def skeleton(agent_id: str) -> dict[str, Any]:
    """An empty definition, the starting point for an agent that does not exist yet."""
    return {
        "id": agent_id,
        "name": "",
        "description": "",
        "tables": [],
        "instructions": "",
        "knowledge_store": {
            "synonyms": {},
            "joins": [],
            "sql_expressions": {},
            "column_values": {},
        },
        "example_sql": [],
        "trusted_assets": [],
        "benchmarks": [],
    }


def load_draft(platform: Any, actor: Any, agent_id: str) -> dict[str, Any] | None:
    check_id(agent_id)
    return platform.store.get("drafts", draft_id(actor.user_id, agent_id))


def current(platform: Any, actor: Any, agent_id: str) -> tuple[str, dict[str, Any]]:
    """The definition being edited: the draft, else the saved one, else an empty one."""
    doc = load_draft(platform, actor, agent_id)
    if doc is not None:
        return "draft", copy.deepcopy(doc["definition"])
    try:
        agent = platform.registry.get(agent_id)
    except KeyError:
        return "new", skeleton(agent_id)
    return "saved", agent.model_dump()
