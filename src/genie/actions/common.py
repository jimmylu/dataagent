from __future__ import annotations

import uuid
from typing import Any

from pydantic import BaseModel, Field

from genie.actions.registry import (
    Action,
    ActionContext,
    ActionRegistry,
    ActionResult,
    ResourceTarget,
)
from genie.agents.definition import AgentDefinition
from genie.api.errors import ApiError
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext

COMMON_PAGE = "common"
MAX_MATCHES = 20
MAX_ASK_ROWS = 50


class SearchParams(BaseModel):
    query: str = Field(min_length=1)


class TableParams(BaseModel):
    table: str


class AskParams(BaseModel):
    agent_id: str
    question: str = Field(min_length=1)


class NoParams(BaseModel):
    pass


def _agent(ctx: ActionContext, agent_id: str) -> AgentDefinition:
    try:
        agent = ctx.platform.registry.get(agent_id)
    except KeyError:
        raise ApiError(404, "NOT_FOUND", f"unknown agent: {agent_id}")
    if not any(ctx.permissions().allows(table) for table in agent.tables):
        raise ApiError(403, "FORBIDDEN", f"no access to agent {agent_id}")
    return agent


def _search(params: SearchParams, ctx: ActionContext) -> ActionResult:
    """Tables the user may read whose name, comment or columns mention the query."""
    needle = params.query.lower()
    permissions = ctx.permissions()
    matches: list[dict[str, Any]] = []
    for name, meta in sorted(ctx.services.catalog.items()):
        if not permissions.allows(name):
            continue
        columns = [c.name for c in meta.columns]
        hit_columns = [c for c in columns if needle in c.lower()]
        if needle in name.lower() or needle in (meta.comment or "").lower():
            hit_columns = hit_columns or columns
        if hit_columns:
            matches.append({"table": name, "comment": meta.comment, "columns": hit_columns})
    return ActionResult(
        data={"matches": matches[:MAX_MATCHES]},
        summary=f"检索目录：{params.query}（{len(matches[:MAX_MATCHES])} 张表）",
    )


def _describe(params: TableParams, ctx: ActionContext) -> ActionResult:
    meta = ctx.services.catalog.get(params.table)
    if meta is None:
        raise ApiError(404, "NOT_FOUND", f"unknown table: {params.table}")
    if not ctx.permissions().allows(params.table):
        raise ApiError(403, "FORBIDDEN", f"no access to table {params.table}")
    return ActionResult(
        data={
            "table": params.table,
            "comment": meta.comment,
            "columns": [
                {"name": c.name, "type": c.data_type, "comment": c.comment} for c in meta.columns
            ],
        },
        summary=f"查看表结构：{params.table}",
    )


def _agents(_params: NoParams, ctx: ActionContext) -> ActionResult:
    permissions = ctx.permissions()
    agents = [
        {"id": a.id, "name": a.name, "description": a.description}
        for a in ctx.platform.registry.list()
        if any(permissions.allows(table) for table in a.tables)
    ]
    return ActionResult(data={"agents": agents}, summary=f"列出可访问的 agent（{len(agents)} 个）")


def _ask(params: AskParams, ctx: ActionContext) -> ActionResult:
    """Ask one Genie Agent a question and bring back its answer, SQL and rows."""
    agent = _agent(ctx, params.agent_id)
    services = ctx.services
    context = GenieContext(agent_id=agent.id, user_id=ctx.actor.user_id, mode="chat")
    compiled = build_agent(
        agent, "chat", services, model=ctx.platform.make_model(services.settings)
    )
    out = compiled.invoke(
        {"messages": [{"role": "user", "content": params.question}]},
        {"configurable": {"thread_id": uuid.uuid4().hex}},
        context=context,
    )
    artifact = context.artifacts[-1] if context.artifacts else None
    rows = artifact.rows if artifact else []
    return ActionResult(
        data={
            "answer": out["messages"][-1].content,
            "sql": artifact.sql if artifact else None,
            "columns": artifact.columns if artifact else [],
            "rows": rows[:MAX_ASK_ROWS],
            "row_count": len(rows),
            "truncated": len(rows) > MAX_ASK_ROWS,
        },
        summary=f"向 {agent.name} 提问：{params.question}",
    )


def register_common_actions(registry: ActionRegistry) -> None:
    """Read-only actions that are available on every page."""
    registry.register(
        Action(
            "catalog.search",
            COMMON_PAGE,
            "按关键词检索数据目录（表名、注释、列名），只返回当前身份可读的表",
            SearchParams,
            _search,
            mutates=False,
        )
    )
    registry.register(
        Action(
            "catalog.describe_table",
            COMMON_PAGE,
            "查看一张表的列、类型与注释",
            TableParams,
            _describe,
            mutates=False,
            resource=ResourceTarget("table", "table"),
        )
    )
    registry.register(
        Action(
            "agents.list",
            COMMON_PAGE,
            "列出当前身份可访问的 Genie Agent",
            NoParams,
            _agents,
            mutates=False,
        )
    )
    registry.register(
        Action(
            "chat.ask",
            COMMON_PAGE,
            "向某个 Genie Agent 提问并取回答案、SQL 与结果行（最多返回 50 行）",
            AskParams,
            _ask,
            mutates=False,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
