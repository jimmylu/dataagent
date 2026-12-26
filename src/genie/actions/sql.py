"""What can be done in the SQL workspace: generate, run, save and delete queries."""

from __future__ import annotations

import re
import threading
import time
import uuid
from typing import Any

from pydantic import BaseModel, Field

from genie.actions.keep_result import (
    AddToDashboard,
    CreateDashboard,
    add_result_to_dashboard,
    create_dashboard_from_result,
)
from genie.actions.llm import ask
from genie.actions.registry import (
    Action,
    ActionContext,
    ActionRegistry,
    ActionResult,
    ResourceTarget,
)
from genie.api.errors import ApiError
from genie.api.queries import check_query, run_query
from genie.workspace import ResourceRef
from genie.workspace.store import InvalidResourceId, stamp, utcnow

SQL_PAGE = "sql"
MAX_SQL_LENGTH = 100_000
GENERATE_SYSTEM = (
    "你是 SQL 专家。根据给定的表结构（只能使用列出的表和列）写出满足要求的 DuckDB 只读查询。"
    "只输出一条 SQL，放在 ```sql 代码块里，代码块之后可以用一句话说明。"
)
_FENCE = re.compile(r"```(?:sql)?\s*(.*?)```", re.DOTALL | re.IGNORECASE)

# Saved-query names are unique across the workspace, so checking a name and
# writing under it is one step.
_names = threading.Lock()


class Statement(BaseModel):
    sql: str = Field(min_length=1, max_length=MAX_SQL_LENGTH)


class Generate(BaseModel):
    instruction: str = Field(min_length=1, max_length=4000)
    sql: str | None = None


class Save(BaseModel):
    name: str = Field(min_length=1, max_length=200)
    sql: str = Field(min_length=1, max_length=MAX_SQL_LENGTH)
    query_id: str | None = None


class Delete(BaseModel):
    query_id: str


class ClearHistory(BaseModel):
    pass


def load_query(store: Any, query_id: str) -> dict[str, Any]:
    try:
        doc = store.get("queries", query_id)
    except InvalidResourceId:
        doc = None
    if doc is None:
        raise ApiError(404, "NOT_FOUND", f"unknown query: {query_id}")
    return doc


def _taken(store: Any, name: str, except_id: str | None = None) -> bool:
    return any(
        query["name"] == name and query["id"] != except_id for query in store.list("queries")
    )


def _elapsed_ms(started: float) -> int:
    return round((time.perf_counter() - started) * 1000)


def _entry(ctx: ActionContext, sql: str, status: str, row_count: int, elapsed_ms: int, error: str | None) -> dict[str, Any]:
    return {
        "sql": sql,
        "user_id": ctx.actor.user_id,
        "status": status,
        "row_count": row_count,
        "elapsed_ms": elapsed_ms,
        "error": error,
        "executed_at": stamp(utcnow()),
    }


def _run(params: Statement, ctx: ActionContext) -> ActionResult:
    cap = ctx.services.settings.max_rows
    started = time.perf_counter()
    try:
        # One row past the cap tells whether more rows were waiting.
        result = run_query(ctx.platform, ctx.actor, params.sql, cap + 1)
    except ApiError as exc:
        # A refused or failed attempt is still part of the history. It goes
        # straight to the store: the action fails, and a failed action is
        # rolled back to what it had written through the context.
        status = "rejected" if exc.code == "QUERY_REJECTED" else "failed"
        ctx.store.put(
            "history", uuid.uuid4().hex, _entry(ctx, params.sql, status, 0, _elapsed_ms(started), exc.message)
        )
        raise
    elapsed = _elapsed_ms(started)
    rows = result["rows"][:cap]
    entry = ctx.write(
        "history",
        uuid.uuid4().hex,
        _entry(ctx, params.sql, "succeeded", len(rows), elapsed, None),
    )
    return ActionResult(
        data={
            "id": entry["id"],
            "sql": result["sql"],
            "columns": result["columns"],
            "rows": rows,
            "row_count": len(rows),
            "truncated": len(result["rows"]) > cap,
            "elapsed_ms": elapsed,
            "user_id": ctx.actor.user_id,
            "executed_at": entry["executed_at"],
        },
        affected=[ResourceRef("history", entry["id"])],
        summary=f"运行查询，返回 {len(rows)} 行",
    )


def _schema(ctx: ActionContext) -> str:
    """The tables and columns the identity may read."""
    permissions = ctx.permissions()
    lines: list[str] = []
    for name, meta in sorted(ctx.services.catalog.items()):
        if not permissions.allows(name):
            continue
        columns = ", ".join(
            f"{c.name} {c.data_type}" + (f" -- {c.comment}" if c.comment else "")
            for c in meta.columns
        )
        lines.append(f"{name}({columns})" + (f" -- {meta.comment}" if meta.comment else ""))
    return "\n".join(lines)


def _extract(reply: str) -> tuple[str, str]:
    """The SQL and the explanation: the first fenced block, or the whole reply as SQL."""
    match = _FENCE.search(reply)
    if match is None:
        return reply.strip(), ""
    return match.group(1).strip(), (reply[: match.start()] + reply[match.end() :]).strip()


def _generate(params: Generate, ctx: ActionContext) -> ActionResult:
    reply = ask(
        ctx,
        GENERATE_SYSTEM,
        f"表结构：\n{_schema(ctx)}\n\n当前 SQL：{params.sql or '（无）'}\n要求：{params.instruction}",
    )
    sql, explanation = _extract(reply)
    if not sql:
        raise ApiError(422, "SQL_GENERATION_FAILED", "模型没有给出 SQL")
    # What the editor gets is checked before it is offered: a query the
    # identity may not run is an error here, not a surprise when it is run.
    check_query(ctx.platform, ctx.actor, sql, ctx.services.settings.max_rows, "INVALID_QUERY")
    return ActionResult(
        data={"sql": sql, "explanation": explanation},
        summary=f"生成 SQL：{params.instruction}",
    )


def _save(params: Save, ctx: ActionContext) -> ActionResult:
    with _names:
        if params.query_id is None:
            if _taken(ctx.store, params.name):
                raise ApiError(409, "NAME_TAKEN", f"名称已被占用：{params.name}")
            doc = ctx.write(
                "queries",
                uuid.uuid4().hex,
                {"name": params.name, "sql": params.sql, "owner": ctx.actor.user_id},
            )
            return _saved(doc, True)
        doc = load_query(ctx.store, params.query_id)
        _owned(doc, ctx, "修改")
        if _taken(ctx.store, params.name, except_id=params.query_id):
            raise ApiError(409, "NAME_TAKEN", f"名称已被占用：{params.name}")
        return _saved(ctx.write("queries", doc["id"], {**doc, "name": params.name, "sql": params.sql}), False)


def _owned(doc: dict[str, Any], ctx: ActionContext, verb: str) -> None:
    """Only the identity that saved a query may change it; everyone else may open it."""
    if doc.get("owner") != ctx.actor.user_id:
        raise ApiError(403, "FORBIDDEN", f"只有创建者可以{verb}这个查询")


def _saved(doc: dict[str, Any], created: bool) -> ActionResult:
    verb = "保存查询" if created else "更新查询"
    return ActionResult(
        data={"query": doc, "created": created},
        affected=[ResourceRef("query", doc["id"])],
        summary=f"{verb} {doc['name']}",
    )


def _delete(params: Delete, ctx: ActionContext) -> ActionResult:
    doc = load_query(ctx.store, params.query_id)
    _owned(doc, ctx, "删除")
    ctx.remove("queries", doc["id"])
    return ActionResult(
        affected=[ResourceRef("query", doc["id"])], summary=f"删除查询 {doc['name']}"
    )


def _clear_history(_params: ClearHistory, ctx: ActionContext) -> ActionResult:
    """Forget the identity's own runs; another identity's history is left as it is."""
    entries = [
        entry for entry in ctx.store.list("history") if entry.get("user_id") == ctx.actor.user_id
    ]
    for entry in entries:
        ctx.remove("history", entry["id"])
    return ActionResult(
        data={"cleared": len(entries)},
        affected=[ResourceRef("history")],
        summary=f"清空执行历史（{len(entries)} 条）",
    )


def _add_to_dashboard(params: AddToDashboard, ctx: ActionContext) -> ActionResult:
    return add_result_to_dashboard(params, ctx, "查询结果")


def _create_dashboard(params: CreateDashboard, ctx: ActionContext) -> ActionResult:
    return create_dashboard_from_result(params, ctx, "查询结果")


def register_sql_actions(registry: ActionRegistry) -> None:
    """What a person or Genie Code can do in the SQL workspace."""
    registry.register(
        Action(
            "sql.generate",
            SQL_PAGE,
            "根据自然语言要求生成或改写一条只读 SQL（参考当前身份可读的表结构与编辑器里的现有 SQL），返回 SQL 与说明，不会执行",
            Generate,
            _generate,
            mutates=False,
        )
    )
    registry.register(
        Action(
            "sql.run",
            SQL_PAGE,
            "以当前身份运行一条只读 SQL，返回列、行与耗时，并记入执行历史",
            Statement,
            _run,
        )
    )
    registry.register(
        Action(
            "sql.save",
            SQL_PAGE,
            "把一条 SQL 保存为命名查询；带 query_id 时覆盖保存该查询（只有创建者可以覆盖）",
            Save,
            _save,
            resource=ResourceTarget("query", "query_id"),
        )
    )
    registry.register(
        Action(
            "sql.delete",
            SQL_PAGE,
            "删除一个已保存的查询（只有创建者可以删除）【删除类，需用户确认】",
            Delete,
            _delete,
            destructive=True,
            resource=ResourceTarget("query", "query_id"),
        )
    )
    registry.register(
        Action(
            "sql.clear_history",
            SQL_PAGE,
            "清空当前身份的执行历史（其他身份的历史不受影响）【删除类，需用户确认】",
            ClearHistory,
            _clear_history,
            destructive=True,
            resource=ResourceTarget("history"),
        )
    )
    registry.register(
        Action(
            "sql.add_to_dashboard",
            SQL_PAGE,
            "把一条查询结果加入已有仪表盘：标题、图表类型（table/bar/line/area/pie/metric）、只读 SQL 与字段映射",
            AddToDashboard,
            _add_to_dashboard,
            resource=ResourceTarget("dashboard", "dashboard_id"),
        )
    )
    registry.register(
        Action(
            "sql.create_dashboard",
            SQL_PAGE,
            "新建一个仪表盘并把一条查询结果作为它的第一个组件",
            CreateDashboard,
            _create_dashboard,
        )
    )
