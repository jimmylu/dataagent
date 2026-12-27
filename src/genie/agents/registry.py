from __future__ import annotations

from pathlib import Path

from genie.agents.definition import AgentDefinition, load_agent
from genie.backends.base import TableMeta


class AgentRegistry:
    def __init__(self, agents: dict[str, AgentDefinition]) -> None:
        self._agents = agents

    @classmethod
    def load(cls, agents_dir: Path, catalog: dict[str, TableMeta] | None = None) -> "AgentRegistry":
        """Load every agents/<id>/agent.yaml. Pass a catalog to validate tables and SQL."""
        agents = {}
        for path in sorted(Path(agents_dir).glob("*/agent.yaml")):
            agent = load_agent(path, catalog)
            agents[agent.id] = agent
        return cls(agents)

    def list(self) -> list[AgentDefinition]:
        return list(self._agents.values())

    def get(self, agent_id: str) -> AgentDefinition:
        return self._agents[agent_id]

    def put(self, agent: AgentDefinition) -> None:
        """Add a definition or replace the one with the same id."""
        self._agents[agent.id] = agent

    def remove(self, agent_id: str) -> None:
        self._agents.pop(agent_id, None)
