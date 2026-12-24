from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any


@dataclass(frozen=True)
class SqlArtifact:
    """One query the agent actually ran, after the guard rewrote it."""

    sql: str
    columns: list[str]
    rows: list[dict[str, Any]]


@dataclass
class GenieContext:
    """Per-invocation context passed to the agent and read by tools.

    Tools append to `artifacts`; the API reads them after the run to show the
    SQL and rows to the caller. The same instance must reach the tools.
    """

    agent_id: str
    user_id: str
    mode: str
    artifacts: list[SqlArtifact] = field(default_factory=list)
