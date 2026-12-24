from __future__ import annotations

import json
import uuid
from collections.abc import Iterator
from typing import Any

from langchain_core.messages import AIMessage, BaseMessage, ToolMessage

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
    """

    def __init__(
        self,
        compiled: Any,
        messages: list[BaseMessage],
        context: GenieContext,
        agent_names: dict[str, str] | None = None,
    ) -> None:
        self._compiled = compiled
        self._messages = messages
        self._context = context
        self._agent_names = agent_names or {}
        self.new_messages: list[BaseMessage] = []

    def __iter__(self) -> Iterator[SessionEvent]:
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
                yield AgentSelected(agent_id=agent_id, name=self._agent_names[agent_id])
            else:
                yield DelegationFailed(agent_id=agent_id)
        elif name == "run_sql":
            yield SqlCall(tool="run_sql", sql=args.get("sql", ""))
        elif name == "run_trusted_asset":
            yield SqlCall(
                tool="run_trusted_asset",
                asset=args.get("name", ""),
                params=args.get("params") or {},
            )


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
