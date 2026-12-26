"""What can be done from a table in the catalog: ask about it, or open it in a chat."""

from __future__ import annotations

from pydantic import BaseModel, Field

from genie.actions.llm import ask, parse_questions
from genie.actions.registry import (
    Action,
    ActionContext,
    ActionRegistry,
    ActionResult,
    ResourceTarget,
)
from genie.api.errors import ApiError
from genie.backends.base import TableMeta
from genie.workspace import ResourceRef

CATALOG_PAGE = "catalog"
SUGGEST_SYSTEM = (
    "你是数据分析助手。根据给定的表结构，提出 3 个适合向数据分析 agent 提问的中文问题。"
    "只输出一个 JSON 数组，数组里是 3 个问句，不要解释。"
)


class Table(BaseModel):
    table: str


class OpenInChat(BaseModel):
    table: str
    question: str = Field(min_length=1, max_length=4000)
    agent_id: str | None = None


def _readable(ctx: ActionContext, table: str) -> TableMeta:
    meta = ctx.services.catalog.get(table)
    if meta is None:
        raise ApiError(404, "NOT_FOUND", f"unknown table: {table}")
    if not ctx.permissions().allows(table):
        raise ApiError(403, "FORBIDDEN", f"no access to table {table}")
    return meta


def _suggest_questions(params: Table, ctx: ActionContext) -> ActionResult:
    meta = _readable(ctx, params.table)
    columns = "\n".join(
        f"- {c.name} {c.data_type}" + (f"：{c.comment}" if c.comment else "")
        for c in meta.columns
    )
    reply = ask(
        ctx,
        SUGGEST_SYSTEM,
        f"表：{meta.fq_name}\n说明：{meta.comment or '（无）'}\n列：\n{columns}",
    )
    questions = parse_questions(reply)
    return ActionResult(
        data={"table": meta.fq_name, "questions": questions},
        summary=f"为 {meta.fq_name} 生成 {len(questions)} 个推荐问题",
    )


def _open_in_chat(params: OpenInChat, ctx: ActionContext) -> ActionResult:
    meta = _readable(ctx, params.table)
    # No agent named: Genie One routes the question. A named agent must be one the
    # identity can reach; the chat service refuses an unknown or unreachable one.
    if params.agent_id is None:
        session = ctx.platform.chat.create(ctx.actor, "one", None, "chat", write=ctx.write)
    else:
        session = ctx.platform.chat.create(ctx.actor, "agent", params.agent_id, "chat", write=ctx.write)
    # Written through the context so the step can be undone: the session goes away.
    return ActionResult(
        data={"session": session, "question": params.question},
        affected=[ResourceRef("chat", session["id"])],
        summary=f"从 {meta.fq_name} 打开问数会话",
    )


def register_catalog_actions(registry: ActionRegistry) -> None:
    """What a person or Genie Code can do from a table in the catalog."""
    registry.register(
        Action(
            "catalog.suggest_questions",
            CATALOG_PAGE,
            "根据一张表的结构，生成 3 个可以拿去问数的推荐问题",
            Table,
            _suggest_questions,
            mutates=False,
            resource=ResourceTarget("table", "table"),
        )
    )
    registry.register(
        Action(
            "catalog.open_in_chat",
            CATALOG_PAGE,
            "从一张表打开一个新的问数会话，并带上要问的问题；不指定 agent 时交给 Genie One",
            OpenInChat,
            _open_in_chat,
            resource=ResourceTarget("table", "table"),
        )
    )
