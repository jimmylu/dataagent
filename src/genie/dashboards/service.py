from __future__ import annotations

import time
from concurrent.futures import ThreadPoolExecutor
from typing import Any

from genie.api.errors import ApiError
from genie.api.queries import run_query
from genie.dashboards.model import inject, resolve
from genie.policy.identity import Actor
from genie.workspace import ResourceRef
from genie.workspace.store import InvalidResourceId

MAX_PARALLEL = 8


def load(platform: Any, dashboard_id: str) -> dict[str, Any]:
    try:
        doc = platform.store.get("dashboards", dashboard_id)
    except InvalidResourceId:
        doc = None
    if doc is None:
        raise ApiError(404, "NOT_FOUND", f"unknown dashboard: {dashboard_id}")
    return doc


def _widget(platform: Any, actor: Actor, widget: dict[str, Any], active: dict[str, Any], cap: int) -> dict[str, Any]:
    """One widget's data. Whatever goes wrong here stays with this widget."""
    started = time.perf_counter()
    try:
        result = run_query(platform, actor, inject(widget["sql"], active), cap + 1)
    except ApiError as exc:
        return {"id": widget["id"], "status": "error", "error": {"code": exc.code, "message": exc.message}}
    except Exception as exc:  # noqa: BLE001 - one broken widget must not fail the dashboard
        return {
            "id": widget["id"],
            "status": "error",
            "error": {"code": "QUERY_FAILED", "message": f"组件查询无法执行：{exc}"},
        }
    rows = result["rows"][:cap]
    return {
        "id": widget["id"],
        "status": "ok",
        "columns": result["columns"],
        "rows": rows,
        "row_count": len(rows),
        "truncated": len(result["rows"]) > cap,
        "elapsed_ms": round((time.perf_counter() - started) * 1000),
    }


def fetch(platform: Any, actor: Actor, dashboard: dict[str, Any], values: dict[str, Any]) -> dict[str, Any]:
    """Every widget's data as the viewer may see it, fetched side by side."""
    active = resolve(dashboard.get("filters", []), values)
    cap = platform.services.settings.max_rows
    widgets = dashboard.get("widgets", [])
    with ThreadPoolExecutor(max_workers=min(MAX_PARALLEL, max(1, len(widgets)))) as pool:
        results = list(pool.map(lambda w: _widget(platform, actor, w, active, cap), widgets))
    return {
        "dashboard_id": dashboard["id"],
        "user_id": actor.user_id,
        "filters": active,
        "widgets": results,
    }


def fetch_widget(
    platform: Any, actor: Actor, dashboard: dict[str, Any], widget_id: str, values: dict[str, Any]
) -> dict[str, Any]:
    """One widget's data as the viewer may see it: what a retry on that widget re-runs."""
    widget = next((w for w in dashboard.get("widgets", []) if w["id"] == widget_id), None)
    if widget is None:
        raise ApiError(404, "NOT_FOUND", f"unknown widget: {widget_id}")
    active = resolve(dashboard.get("filters", []), values)
    return _widget(platform, actor, widget, active, platform.services.settings.max_rows)


def revisions(platform: Any, dashboard_id: str) -> list[dict[str, Any]]:
    """The versions a dashboard can be put back to, newest first."""
    return [
        {"seq": record["seq"], "ts": record["ts"], "actor": record["actor"]}
        for record in platform.revisions.list("dashboards", dashboard_id)
        if record["data"] is not None
    ]


def undo(platform: Any, actor: Actor, dashboard_id: str) -> dict[str, Any]:
    """Put the dashboard back to the version before its latest change.

    A revision that says the dashboard did not exist belongs to its creation,
    which the editor does not treat as a change to undo.
    """
    record = None
    while (candidate := platform.revisions.pop("dashboards", dashboard_id)) is not None:
        if candidate["data"] is not None:
            record = candidate
            break
    if record is None:
        load(platform, dashboard_id)  # 404 when there is no such dashboard
        raise ApiError(409, "NOTHING_TO_UNDO", "没有可撤销的修订")
    restored = platform.store.put("dashboards", dashboard_id, record["data"])
    platform.audit.record(
        actor,
        "dashboard.undo",
        ResourceRef("dashboard", dashboard_id),
        "success",
        f"撤销到修订 {record['seq']} 之前的版本",
    )
    return restored
