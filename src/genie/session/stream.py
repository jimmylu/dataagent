from __future__ import annotations

import json
import uuid
from collections.abc import Iterator, Mapping
from typing import Any

from langchain_core.messages import AIMessage, BaseMessage, ToolMessage

from genie.agents.definition import AgentDefinition
from genie.runtime.context import GenieContext
from genie.session.events import (
    AgentSelected,
    DelegationFailed,
    SessionEvent,
    SqlCall,
    SqlResult,
    TextDelta,
)

SQL_TOOLS = ("run_sql", "run_trusted_asset")


class TurnStream:
    """One turn of a compiled agent or router, as session events.

    Iterating consumes the LangGraph stream. Text comes from the incremental
    `messages` chunks; tool calls are read from the complete AI messages that
    `updates` reports when a model node finishes, so partial tool arguments are
    never parsed. Events from subagents carry a namespace and are rendered, but
    only the root graph's messages are recorded in `new_messages` for the
    session history.

    `agents` holds the definitions this turn may run, keyed by id; it is what a
    trusted asset call is resolved against. The entry agent is the one named by
    the context until the turn delegates to another agent.
    """

    def __init__(
        self,
        compiled: Any,
        messages: list[BaseMessage],
        context: GenieContext,
        agent_names: dict[str, str] | None = None,
        agents: Mapping[str, AgentDefinition] | None = None,
    ) -> None:
        self._compiled = compiled
        self._messages = messages
        self._context = context
        self._agent_names = agent_names or {}
        self._agents = agents or {}
        self._current_agent = context.agent_id
        self._iterator: Iterator[SessionEvent] | None = None
        self.new_messages: list[BaseMessage] = []

    def __iter__(self) -> Iterator[SessionEvent]:
        self._iterator = self._events()
        return self._iterator

    def close(self) -> None:
        """Stop consuming the graph stream. Safe before, during and after iteration."""
        if self._iterator is not None:
            self._iterator.close()

    def _events(self) -> Iterator[SessionEvent]:
        config = {"configurable": {"thread_id": f"session-{uuid.uuid4().hex}"}}
        for namespace, mode, data in self._compiled.stream(
            {"messages": self._messages},
            config,
            context=self._context,
            stream_mode=["messages", "updates"],
            subgraphs=True,
        ):
            if mode == "messages":
                yield from self._from_chunk(data[0])
            elif mode == "updates":
                yield from self._from_update(data, namespace)

    def _from_chunk(self, message: BaseMessage) -> Iterator[SessionEvent]:
        if (
            isinstance(message, AIMessage)
            and isinstance(message.content, str)
            and message.content
        ):
            yield TextDelta(message.content)
        elif isinstance(message, ToolMessage) and message.name in SQL_TOOLS:
            yield _result(message.content)

    def _from_update(self, data: Any, namespace: tuple) -> Iterator[SessionEvent]:
        if not isinstance(data, dict):
            return
        root = not namespace
        for update in data.values():
            if not isinstance(update, dict):
                continue
            for message in update.get("messages") or []:
                if root:
                    self.new_messages.append(message)
                if isinstance(message, AIMessage):
                    for call in message.tool_calls:
                        yield from self._from_tool_call(call)

    def _from_tool_call(self, call: dict) -> Iterator[SessionEvent]:
        name = call.get("name")
        args = call.get("args") or {}
        if name == "task":
            agent_id = args.get("subagent_type", "")
            if agent_id in self._agent_names:
                self._current_agent = agent_id
                yield AgentSelected(agent_id=agent_id, name=self._agent_names[agent_id])
            else:
                yield DelegationFailed(agent_id=agent_id)
        elif name == "run_sql":
            yield SqlCall(tool="run_sql", sql=args.get("sql", ""))
        elif name == "run_trusted_asset":
            asset = args.get("name", "")
            yield SqlCall(
                tool="run_trusted_asset",
                sql=self._asset_sql(self._current_agent, asset),
                asset=asset,
                params=args.get("params") or {},
            )

    def _asset_sql(self, agent_id: str, asset: str) -> str:
        """The SQL an agent's trusted asset runs; empty when it cannot be resolved."""
        agent = self._agents.get(agent_id)
        if agent is None:
            return ""
        found = next((item for item in agent.trusted_assets if item.name == asset), None)
        return found.sql if found else ""


def _result(content: Any) -> SqlResult:
    """Turn a SQL tool's return value into a result event."""
    if not isinstance(content, str) or content.startswith("ERROR"):
        return SqlResult(sql="", columns=(), rows=(), error=str(content))
    try:
        payload = json.loads(content)
        return SqlResult(
            sql=payload["sql"],
            columns=tuple(payload["columns"]),
            rows=tuple(payload["rows"]),
        )
    except ValueError, KeyError, TypeError:
        return SqlResult(sql="", columns=(), rows=(), error=str(content))
