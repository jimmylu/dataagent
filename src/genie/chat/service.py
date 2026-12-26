from __future__ import annotations

import asyncio
import logging
import threading
import uuid
from collections.abc import Callable
from typing import Any

from langchain_core.messages import AIMessage, BaseMessage, HumanMessage

from genie.agents.definition import AgentDefinition
from genie.agents.registry import AgentRegistry
from genie.api.errors import ApiError
from genie.one.router import build_router
from genie.policy.identity import Actor
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services
from genie.session.events import (
    AgentSelected,
    DelegationFailed,
    SessionEvent,
    SqlCall,
    SqlResult,
    TextDelta,
)
from genie.session.history import dump_messages, load_messages
from genie.session.stream import TurnStream
from genie.streaming import StreamedTurn
from genie.workspace import InvalidResourceId, ResourceStore
from genie.workspace.store import stamp, utcnow

logger = logging.getLogger("genie.chat")

HISTORY_TURNS = 20
MAX_SUGGESTIONS = 6
TITLE_LENGTH = 60


class ChatService:
    """Chat sessions and their turns.

    A session is a JSON document in the workspace; a turn runs in a worker
    thread that feeds an asyncio queue, and the request that started it streams
    from that queue. Closing the connection, or the stop endpoint, asks the
    worker to stop; it does so at the next event the graph yields, so a model
    call or query that is already in flight is allowed to return first.
    """

    def __init__(
        self,
        services: Services,
        store: ResourceStore,
        registry: AgentRegistry,
        make_model: Callable,
    ) -> None:
        self._services = services
        self._store = store
        self._registry = registry
        self._make_model = make_model
        self._guard = threading.Lock()
        self._session_locks: dict[str, threading.Lock] = {}
        self._runners: dict[str, TurnRunner] = {}

    # --- sessions ---------------------------------------------------------

    def create(
        self,
        actor: Actor,
        entry: str,
        agent_id: str | None,
        mode: str,
        write: Callable[[str, str, dict[str, Any]], dict[str, Any]] | None = None,
    ) -> dict[str, Any]:
        """A new session. ``write`` is how it is stored, for callers that record a revision."""
        self._entry_agents(actor, entry, agent_id)
        doc = (write or self._store.put)(
            "chats",
            uuid.uuid4().hex,
            {
                "title": "",
                "entry": entry,
                "agent_id": agent_id if entry == "agent" else None,
                "mode": mode,
                "owner": actor.user_id,
                "messages": [],
                "history": [],
            },
        )
        return self._summary(doc)

    def list(self, actor: Actor) -> list[dict[str, Any]]:
        return [
            self._summary(doc)
            for doc in self._store.list("chats")
            if doc.get("owner") == actor.user_id
        ]

    def get(self, actor: Actor, session_id: str) -> dict[str, Any]:
        with self._session_lock(session_id):
            doc = self._settle(self._load(actor, session_id))
        return {**self._summary(doc), "owner": doc["owner"], "messages": doc["messages"]}

    def update(
        self, actor: Actor, session_id: str, title: str | None, mode: str | None
    ) -> dict[str, Any]:
        with self._session_lock(session_id):
            doc = self._load(actor, session_id)
            if title is not None:
                doc["title"] = title
            if mode is not None and doc["entry"] == "agent":
                doc["mode"] = mode
            doc = self._store.put("chats", session_id, doc)
        return self._summary(doc)

    def delete(self, actor: Actor, session_id: str) -> None:
        with self._session_lock(session_id):
            self._load(actor, session_id)
            runner = self._runner(session_id)
            if runner is not None:
                runner.cancel.set()
            self._store.delete("chats", session_id)

    def suggestions(self, actor: Actor, entry: str, agent_id: str | None) -> list[str]:
        pools = [
            [b.question for b in agent.benchmarks] + [e.question for e in agent.example_sql]
            for agent in self._entry_agents(actor, entry, agent_id)
        ]
        questions: list[str] = []
        for index in range(max((len(pool) for pool in pools), default=0)):
            for pool in pools:
                if index < len(pool) and pool[index] not in questions:
                    questions.append(pool[index])
        return questions[:MAX_SUGGESTIONS]

    # --- turns ------------------------------------------------------------

    def start_turn(self, actor: Actor, session_id: str, question: str) -> TurnRunner:
        with self._session_lock(session_id):
            doc = self._load(actor, session_id)
            if self._runner(session_id) is not None:
                raise ApiError(409, "TURN_RUNNING", "a turn is already running in this session")
            self._entry_agents(actor, doc["entry"], doc["agent_id"])
            message_id = uuid.uuid4().hex
            doc["messages"].append(
                {
                    "id": message_id,
                    "question": question,
                    "user_id": actor.user_id,
                    "status": "running",
                    "events": [],
                    "answer": "",
                    "error": None,
                    "created_at": stamp(utcnow()),
                    "completed_at": None,
                }
            )
            if not doc["title"]:
                doc["title"] = question[:TITLE_LENGTH]
            doc = self._store.put("chats", session_id, doc)
            runner = TurnRunner(
                self, doc, message_id, actor, asyncio.get_running_loop()
            )
            with self._guard:
                self._runners[session_id] = runner
        runner.start()
        return runner

    def stop(self, actor: Actor, session_id: str, message_id: str) -> dict[str, str]:
        doc = self._load(actor, session_id)
        turn = next((m for m in doc["messages"] if m["id"] == message_id), None)
        if turn is None:
            raise ApiError(404, "NOT_FOUND", f"unknown message: {message_id}")
        runner = self._runner(session_id)
        if runner is None or runner.message_id != message_id:
            return {"status": turn["status"]}
        runner.cancel.set()
        return {"status": "stopping"}

    def is_running(self, session_id: str) -> bool:
        return self._runner(session_id) is not None

    # --- internals --------------------------------------------------------

    def _runner(self, session_id: str) -> TurnRunner | None:
        with self._guard:
            return self._runners.get(session_id)

    def _session_lock(self, session_id: str) -> threading.Lock:
        with self._guard:
            return self._session_locks.setdefault(session_id, threading.Lock())

    def _load(self, actor: Actor, session_id: str) -> dict[str, Any]:
        try:
            doc = self._store.get("chats", session_id)
        except InvalidResourceId:
            doc = None
        if doc is None or doc.get("owner") != actor.user_id:
            raise ApiError(404, "NOT_FOUND", f"unknown chat session: {session_id}")
        return doc

    def _settle(self, doc: dict[str, Any]) -> dict[str, Any]:
        """A turn still marked running with no worker behind it died with its process."""
        if self.is_running(doc["id"]):
            return doc
        stale = [m for m in doc["messages"] if m["status"] == "running"]
        if not stale:
            return doc
        now = stamp(utcnow())
        for turn in stale:
            turn["status"] = "stopped"
            turn["completed_at"] = now
        return self._store.put("chats", doc["id"], doc)

    def _summary(self, doc: dict[str, Any]) -> dict[str, Any]:
        agent = self._agent(doc["agent_id"]) if doc.get("agent_id") else None
        return {
            "id": doc["id"],
            "title": doc["title"],
            "entry": doc["entry"],
            "agent_id": doc.get("agent_id"),
            "agent_name": agent.name if agent else None,
            "mode": doc["mode"],
            "created_at": doc["created_at"],
            "updated_at": doc["updated_at"],
            "message_count": len(doc["messages"]),
        }

    def _agent(self, agent_id: str) -> AgentDefinition | None:
        try:
            return self._registry.get(agent_id)
        except KeyError:
            return None

    def _accessible(self, actor: Actor) -> list[AgentDefinition]:
        policy = self._services.policy
        permissions = policy.permissions(policy.user(actor.user_id))
        return [
            agent
            for agent in self._registry.list()
            if any(permissions.allows(table) for table in agent.tables)
        ]

    def _entry_agents(
        self, actor: Actor, entry: str, agent_id: str | None
    ) -> list[AgentDefinition]:
        """The agents an entry may use right now; 403 when the entry is unusable."""
        if entry == "one":
            agents = self._accessible(actor)
            if not agents:
                raise ApiError(403, "FORBIDDEN", "Genie One 暂时无法使用：当前身份没有可访问的 agent")
            return agents
        if not agent_id:
            raise ApiError(
                422,
                "VALIDATION_ERROR",
                "an agent session needs agent_id",
                [{"loc": ["body", "agent_id"], "message": "field required", "type": "missing"}],
            )
        agent = self._agent(agent_id)
        if agent is None:
            raise ApiError(404, "NOT_FOUND", f"unknown agent: {agent_id}")
        if agent not in self._accessible(actor):
            raise ApiError(403, "FORBIDDEN", f"no access to agent {agent_id}")
        return [agent]

    def _open_turn(self, doc: dict[str, Any], actor: Actor, question: str) -> TurnStream:
        services = self._services
        model = self._make_model(services.settings)
        history = load_messages(doc.get("history", []))
        if doc["entry"] == "one":
            context = GenieContext(agent_id="one", user_id=actor.user_id, mode="chat")
            compiled = build_router(services, model=model, context=context)
            accessible = self._accessible(actor)
            names = {agent.id: agent.name for agent in accessible}
            agents = {agent.id: agent for agent in accessible}
        else:
            agent = self._registry.get(doc["agent_id"])
            context = GenieContext(agent_id=agent.id, user_id=actor.user_id, mode=doc["mode"])
            compiled = build_agent(agent, doc["mode"], services, model=model)
            names = {}
            agents = {agent.id: agent}
        return TurnStream(
            compiled,
            [*history, HumanMessage(question)],
            context,
            agent_names=names,
            agents=agents,
        )

    def _finalize(self, runner: TurnRunner, new_messages: list[BaseMessage]) -> None:
        """Write the finished turn and extend the history the next turn starts from."""
        with self._session_lock(runner.session_id):
            doc = self._store.get("chats", runner.session_id)
            if doc is None:
                return
            turn = next((m for m in doc["messages"] if m["id"] == runner.message_id), None)
            if turn is None:
                return
            answer = "".join(e["text"] for e in runner.events if e["type"] == "text")
            turn.update(
                status=runner.status,
                events=runner.events,
                answer=answer,
                error=runner.error,
                completed_at=stamp(utcnow()),
            )
            group: list[BaseMessage] = [HumanMessage(turn["question"])]
            if runner.status == "completed":
                # The full exchange, tool calls and results included.
                group.extend(new_messages)
            elif answer:
                # A stopped or failed turn may end mid tool call; only the text is safe to keep.
                group.append(AIMessage(answer))
            history = [*doc.get("history", []), dump_messages(group)]
            doc["history"] = history[-HISTORY_TURNS:]
            self._store.put("chats", runner.session_id, doc)

    def _finished(self, runner: TurnRunner) -> None:
        with self._guard:
            if self._runners.get(runner.session_id) is runner:
                del self._runners[runner.session_id]


class TurnRunner(StreamedTurn):
    """One running chat turn: a worker thread, its event queue, and the SSE stream over it."""

    def __init__(
        self,
        service: ChatService,
        doc: dict[str, Any],
        message_id: str,
        actor: Actor,
        loop: asyncio.AbstractEventLoop,
    ) -> None:
        super().__init__(message_id, loop)
        self._service = service
        self._doc = doc
        self._actor = actor
        self._stream: TurnStream | None = None

    @property
    def session_id(self) -> str:
        return self._doc["id"]

    def produce(self) -> None:
        question = self._doc["messages"][-1]["question"]
        self._stream = self._service._open_turn(self._doc, self._actor, question)
        try:
            for event in self._stream:
                if self.cancel.is_set():
                    break
                self.record(**self._payload(event))
        finally:
            self._stream.close()

    def finish(self) -> None:
        self._service._finalize(self, list(self._stream.new_messages))

    def settled(self) -> None:
        self._service._finished(self)

    def failure(self, exc: Exception) -> str:
        return f"本轮执行失败：{exc}"

    def _payload(self, event: SessionEvent) -> dict[str, Any]:
        match event:
            case TextDelta():
                return {"type": "text", "text": event.text}
            case AgentSelected():
                return {"type": "agent", "agent_id": event.agent_id, "name": event.name}
            case DelegationFailed():
                return {"type": "delegation_failed", "agent_id": event.agent_id}
            case SqlCall():
                return {
                    "type": "sql_call",
                    "tool": event.tool,
                    "sql": event.sql,
                    "asset": event.asset,
                    "params": event.params,
                }
            case SqlResult():
                rows = list(event.rows)
                return {
                    "type": "sql_result",
                    "sql": event.sql,
                    "columns": list(event.columns),
                    "rows": rows,
                    "row_count": len(rows),
                    "truncated": len(rows) >= self._service._services.settings.max_rows,
                    "error": event.error,
                }
        raise TypeError(f"unhandled session event: {event!r}")
