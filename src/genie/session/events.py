from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any


@dataclass(frozen=True)
class TextDelta:
    """A piece of model text, as it is generated."""

    text: str


@dataclass(frozen=True)
class AgentSelected:
    """Genie One's router picked an agent to delegate to."""

    agent_id: str
    name: str = ""


@dataclass(frozen=True)
class DelegationFailed:
    """Genie One's router tried to delegate to an agent the user cannot use.

    The router only has the user's accessible agents compiled in, so a call
    with any other id never reaches an agent and never runs a query.
    """

    agent_id: str


@dataclass(frozen=True)
class SqlCall:
    """The agent asked for a query to run."""

    tool: str
    sql: str = ""
    asset: str = ""
    params: dict[str, Any] = field(default_factory=dict)


@dataclass(frozen=True)
class SqlResult:
    """The outcome of a query: rows, or the error the tool returned."""

    sql: str
    columns: tuple[str, ...]
    rows: tuple[dict[str, Any], ...]
    error: str | None = None


SessionEvent = TextDelta | AgentSelected | DelegationFailed | SqlCall | SqlResult
