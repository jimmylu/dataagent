from __future__ import annotations

import asyncio
import json
import uuid
from collections.abc import Callable
from pathlib import Path

from fastapi import Depends, FastAPI, Header
from fastapi.responses import StreamingResponse
from langchain_core.messages import AIMessage
from langgraph.checkpoint.memory import InMemorySaver
from pydantic import BaseModel

from genie.actions import ActionRegistry
from genie.actions.agents import register_agent_actions
from genie.actions.catalog import register_catalog_actions
from genie.actions.chat import register_chat_actions
from genie.actions.common import register_common_actions
from genie.actions.dashboards import register_dashboard_actions
from genie.actions.governance import register_governance_actions
from genie.actions.sql import register_sql_actions
from genie.agents.definition import AgentDefinition
from genie.agents.registry import AgentRegistry
from genie.agents.store import AgentFiles, AgentStore
from genie.api.common import ApiError, Platform, install_error_handlers
from genie.api.routers import actions as actions_router
from genie.api.routers import agents as agents_router
from genie.api.routers import audit as audit_router
from genie.api.routers import catalog as catalog_router
from genie.api.routers import chat as chat_router
from genie.api.routers import code as code_router
from genie.api.routers import dashboards as dashboards_router
from genie.api.routers import policy as policy_router
from genie.api.routers import queries as queries_router
from genie.api.static import mount_frontend
from genie.chat import ChatService
from genie.code import CodeService
from genie.config.models import build_model
from genie.evals.service import EvaluationService
from genie.one.router import build_router
from genie.policy.identity import UnknownUser, User
from genie.policy.service import PolicyFiles, PolicyService
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services
from genie.workspace import AuditLog, ResourceStore, Revisions
from genie.workspace.seed import seed_workspace


class Question(BaseModel):
    question: str


def _sse(event: str, data: dict) -> str:
    return f"event: {event}\ndata: {json.dumps(data, ensure_ascii=False, default=str)}\n\n"


def default_workspace_dir(services: Services) -> Path:
    return services.settings.workspace_dir or Path.cwd() / "workspace"


def default_web_dist(services: Services) -> Path:
    return services.settings.web_dist or Path.cwd() / "web" / "dist"


def create_app(
    services: Services,
    model_factory: Callable | None = None,
    workspace_dir: Path | None = None,
    web_dist: Path | None = None,
    seed: bool = True,
) -> FastAPI:
    """Build the HTTP API.

    Identity is demo-level: the caller names a user in X-User-Id and the local
    policy decides what that user may read. Messages and conversation memory
    live in this process only.

    A workspace used for the first time gets the sample dashboard and queries;
    pass ``seed=False`` to leave the workspace untouched.
    """
    app = FastAPI(title="Genie")
    install_error_handlers(app)
    registry = AgentRegistry.load(services.settings.agents_dir, services.catalog)
    make_model = model_factory or (lambda settings: build_model(settings))
    checkpointer = InMemorySaver()
    messages: dict[str, dict] = {}
    tasks: set[asyncio.Task] = set()

    workspace = Path(workspace_dir) if workspace_dir is not None else default_workspace_dir(services)
    platform = Platform(
        services=services,
        store=ResourceStore(workspace),
        revisions=Revisions(workspace),
        audit=AuditLog(workspace),
        registry=registry,
        make_model=make_model,
        actions=ActionRegistry(),
        chat=ChatService(services, ResourceStore(workspace), registry, make_model),
    )
    app.state.platform = platform
    platform.code = CodeService(platform)
    platform.evaluations = EvaluationService(platform)
    platform.restorers = {
        "agents": AgentFiles(AgentStore(services.settings.agents_dir, services.catalog), registry),
        "policy": PolicyFiles(PolicyService(services)),
    }
    if seed:
        seed_workspace(platform)
    register_common_actions(platform.actions)
    register_dashboard_actions(platform.actions)
    register_chat_actions(platform.actions)
    register_catalog_actions(platform.actions)
    register_sql_actions(platform.actions)
    register_agent_actions(platform.actions)
    register_governance_actions(platform.actions)
    app.include_router(actions_router.router)
    app.include_router(agents_router.router)
    app.include_router(audit_router.router)
    app.include_router(policy_router.router)
    app.include_router(catalog_router.router)
    app.include_router(dashboards_router.router)
    app.include_router(chat_router.router)
    app.include_router(code_router.router)
    app.include_router(queries_router.router)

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
            except Exception as exc:  # noqa: BLE001 - 后台任务必须把任何失败落到消息状态上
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
            except Exception as exc:  # noqa: BLE001 - 流式响应必须以 error 事件收尾，不能断流
                yield _sse("error", {"message": str(exc)})
            yield _sse("done", {})

        return StreamingResponse(events(), media_type="text/event-stream")

    mount_frontend(app, Path(web_dist) if web_dist is not None else default_web_dist(services))
    return app
