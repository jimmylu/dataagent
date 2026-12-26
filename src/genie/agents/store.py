from __future__ import annotations

import contextlib
import threading
from pathlib import Path
from typing import Any

import yaml

from genie.agents.definition import (
    AGENT_ID,
    AGENT_ID_MESSAGE,
    AgentDefinition,
    AgentInvalid,
    load_agent,
    validate_agent,
)
from genie.api.errors import ApiError
from genie.backends.base import TableMeta
from genie.validation import field_error
from genie.workspace.store import write_atomic

# Checking that a definition exists or that an id is free, and then writing,
# must not interleave with another change to the same directory.
_writes = threading.Lock()


class AgentNotFound(LookupError):
    pass


class AgentExists(ValueError):
    pass


def api_error(exc: Exception) -> ApiError:
    """The API's answer to a refusal from the definition store."""
    if isinstance(exc, AgentInvalid):
        return ApiError(422, "VALIDATION_ERROR", "agent definition is invalid", exc.errors)
    if isinstance(exc, AgentExists):
        return ApiError(409, "ID_TAKEN", f"标识已被占用：{exc}")
    return ApiError(404, "NOT_FOUND", f"unknown agent: {exc}")


class AgentStore:
    """Agent definitions as agents/<id>/agent.yaml.

    Every definition written goes through the same validation as loading, and
    is written atomically, so a crash leaves the old file or the new one.
    """

    def __init__(self, root: Path, catalog: dict[str, TableMeta]) -> None:
        self.root = Path(root)
        self.catalog = catalog

    def path(self, agent_id: str) -> Path:
        if not isinstance(agent_id, str) or not AGENT_ID.match(agent_id):
            raise AgentInvalid([field_error(["id"], AGENT_ID_MESSAGE)])
        return self.root / agent_id / "agent.yaml"

    def read(self, agent_id: str) -> AgentDefinition:
        path = self.path(agent_id)
        if not path.exists():
            raise AgentNotFound(agent_id)
        return load_agent(path, self.catalog)

    def create(self, data: dict[str, Any]) -> AgentDefinition:
        agent = validate_agent(data, self.catalog)
        with _writes:
            path = self.path(agent.id)
            if path.exists():
                raise AgentExists(agent.id)
            self._write(path, agent)
        return agent

    def update(self, agent_id: str, data: dict[str, Any]) -> AgentDefinition:
        with _writes:
            path = self.path(agent_id)
            if not path.exists():
                raise AgentNotFound(agent_id)
            if data.get("id", agent_id) != agent_id:
                raise AgentInvalid([field_error(["id"], "标识创建后不可修改")])
            agent = validate_agent(data, self.catalog)
            self._write(path, agent)
        return agent

    def delete(self, agent_id: str) -> None:
        with _writes:
            path = self.path(agent_id)
            if not path.exists():
                raise AgentNotFound(agent_id)
            path.unlink()
            with contextlib.suppress(OSError):
                path.parent.rmdir()  # only succeeds when the agent has no other files

    @staticmethod
    def _write(path: Path, agent: AgentDefinition) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        write_atomic(
            path,
            yaml.safe_dump(
                agent.model_dump(), allow_unicode=True, sort_keys=False, default_flow_style=False
            ),
        )


class AgentFiles:
    """Agent definitions seen as a store by the revision mechanism.

    Putting a definition back writes its file and loads it; deleting removes
    both, so undoing a save leaves no file and no loaded definition behind.
    """

    def __init__(self, store: AgentStore, registry: Any) -> None:
        self._store = store
        self._registry = registry

    def put(self, kind: str, id: str, data: dict[str, Any]) -> dict[str, Any]:
        agent = validate_agent(data, self._store.catalog)
        with _writes:
            self._store._write(self._store.path(id), agent)
        self._registry.put(agent)
        return data

    def delete(self, kind: str, id: str) -> bool:
        try:
            self._store.delete(id)
        except AgentNotFound:
            return False
        self._registry.remove(id)
        return True
