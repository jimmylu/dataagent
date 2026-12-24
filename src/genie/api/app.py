from __future__ import annotations

import asyncio
import json
import uuid
from typing import Callable

from fastapi import Depends, FastAPI, Header, Request
from fastapi.responses import JSONResponse, StreamingResponse
from langchain_core.messages import AIMessage
from langgraph.checkpoint.memory import InMemorySaver
from pydantic import BaseModel

from genie.agents.definition import AgentDefinition
from genie.agents.registry import AgentRegistry
from genie.config.models import build_model
from genie.one.router import build_router
from genie.policy.identity import UnknownUser, User
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services


class ApiError(Exception):
    def __init__(self, status_code: int, code: str, message: str) -> None:
        super().__init__(message)
        self.status_code = status_code
        self.code = code
        self.message = message


class Question(BaseModel):
    question: str


def _sse(event: str, data: dict) -> str:
    return f"event: {event}\ndata: {json.dumps(data, ensure_ascii=False, default=str)}\n\n"


def create_app(services: Services, model_factory: Callable | None = None) -> FastAPI:
    """Build the HTTP API.

    Identity is demo-level: the caller names a user in X-User-Id and the local
    policy decides what that user may read. Messages and conversation memory
    live in this process only.
    """
    app = FastAPI(title="Genie")
    registry = AgentRegistry.load(services.settings.agents_dir, services.catalog)
    make_model = model_factory or (lambda settings: build_model(settings))
    checkpointer = InMemorySaver()
    messages: dict[str, dict] = {}
    tasks: set[asyncio.Task] = set()

    @app.exception_handler(ApiError)
    async def api_error_handler(_request: Request, exc: ApiError) -> JSONResponse:
        return JSONResponse(
            status_code=exc.status_code, content={"error": {"code": exc.code, "message": exc.message}}
        )

    def current_user(x_user_id: str = Header(...)) -> User:
        try:
            return services.policy.user(x_user_id)
        except UnknownUser:
            raise ApiError(401, "UNKNOWN_USER", "unknown user")

    def get_agent(agent_id: str, user: User) -> AgentDefinition:
        try:
            agent = registry.get(agent_id)
        except KeyError:
            raise ApiError(404, "NOT_FOUND", f"unknown agent {agent_id}")
        permissions = services.policy.permissions(user)
        if not any(permissions.allows(table) for table in agent.tables):
            raise ApiError(403, "FORBIDDEN", "no access to this agent")
        return agent

    @app.get("/api/v1/agents")
    def list_agents(user: User = Depends(current_user)):
        permissions = services.policy.permissions(user)
        return [
            {"id": a.id, "name": a.name, "description": a.description}
            for a in registry.list()
            if any(permissions.allows(table) for table in a.tables)
        ]

    @app.post("/api/v1/agents/{agent_id}/conversations")
    async def start_conversation(
        agent_id: str, body: Question, user: User = Depends(current_user)
    ):
        agent = get_agent(agent_id, user)
        conversation_id, message_id = uuid.uuid4().hex, uuid.uuid4().hex
        messages[message_id] = {
            "status": "RUNNING",
            "text": None,
            "sql": None,
            "columns": [],
            "rows": [],
            "error": None,
        }
        ctx = GenieContext(agent_id=agent_id, user_id=user.user_id, mode="chat")

        async def run() -> None:
            try:
                compiled = build_agent(
                    agent, "chat", services, model=make_model(services.settings), checkpointer=checkpointer
                )
                out = await asyncio.to_thread(
                    lambda: compiled.invoke(
                        {"messages": [{"role": "user", "content": body.question}]},
                        {"configurable": {"thread_id": conversation_id}},
                        context=ctx,
                    )
                )
                artifact = ctx.artifacts[-1] if ctx.artifacts else None
                messages[message_id].update(
                    status="COMPLETED",
                    text=out["messages"][-1].content,
                    sql=artifact.sql if artifact else None,
                    columns=artifact.columns if artifact else [],
                    rows=artifact.rows if artifact else [],
                )
            except Exception as exc:
                messages[message_id].update(status="FAILED", error=str(exc))

        task = asyncio.create_task(run())
        tasks.add(task)
        task.add_done_callback(tasks.discard)
        return {"conversation_id": conversation_id, "message_id": message_id, "status": "RUNNING"}

    @app.get("/api/v1/agents/{agent_id}/conversations/{conversation_id}/messages/{message_id}")
    def get_message(
        agent_id: str, conversation_id: str, message_id: str, user: User = Depends(current_user)
    ):
        get_agent(agent_id, user)
        message = messages.get(message_id)
        if message is None:
            raise ApiError(404, "NOT_FOUND", "unknown message")
        return message

    @app.post("/api/v1/one/ask")
    async def one_ask(body: Question, user: User = Depends(current_user)):
        """Genie One: route the question to the best Genie Agent and return its result."""
        ctx = GenieContext(agent_id="one", user_id=user.user_id, mode="chat")
        try:
            router = build_router(services, model=make_model(services.settings), context=ctx)
        except PermissionError as exc:
            raise ApiError(403, "FORBIDDEN", str(exc))
        out = await asyncio.to_thread(
            lambda: router.invoke(
                {"messages": [{"role": "user", "content": body.question}]},
                {"configurable": {"thread_id": uuid.uuid4().hex}},
                context=ctx,
            )
        )
        delegated = [
            call["args"].get("subagent_type")
            for message in out["messages"]
            if isinstance(message, AIMessage)
            for call in message.tool_calls
            if call["name"] == "task"
        ]
        artifact = ctx.artifacts[-1] if ctx.artifacts else None
        return {
            "text": out["messages"][-1].content,
            "agent": delegated[-1] if delegated else None,
            "sql": artifact.sql if artifact else None,
            "columns": artifact.columns if artifact else [],
            "rows": artifact.rows if artifact else [],
        }

    @app.post("/api/v1/agents/{agent_id}/agent-mode")
    async def agent_mode(agent_id: str, body: Question, user: User = Depends(current_user)):
        agent = get_agent(agent_id, user)
        compiled = build_agent(
            agent, "agent", services, model=make_model(services.settings), checkpointer=checkpointer
        )
        ctx = GenieContext(agent_id=agent_id, user_id=user.user_id, mode="agent")

        def events():
            seen = 0
            try:
                for chunk in compiled.stream(
                    {"messages": [{"role": "user", "content": body.question}]},
                    {"configurable": {"thread_id": uuid.uuid4().hex}},
                    context=ctx,
                    stream_mode="messages",
                ):
                    message = chunk[0]
                    if isinstance(message, AIMessage) and message.content:
                        yield _sse("text", {"text": message.content})
                    while seen < len(ctx.artifacts):
                        artifact = ctx.artifacts[seen]
                        seen += 1
                        yield _sse(
                            "sql_result",
                            {"sql": artifact.sql, "columns": artifact.columns, "rows": artifact.rows},
                        )
            except Exception as exc:
                yield _sse("error", {"message": str(exc)})
            yield _sse("done", {})

        return StreamingResponse(events(), media_type="text/event-stream")

    return app
