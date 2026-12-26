from __future__ import annotations

import threading
import uuid
from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any, Literal

from pydantic import BaseModel, Field

from genie.actions.registry import (
    Action,
    ActionContext,
    ActionRegistry,
    ActionResult,
    ResourceTarget,
)
from genie.api.errors import ApiError
from genie.api.queries import check_query
from genie.dashboards.model import (
    MAX_SQL_LENGTH,
    MAX_WIDGETS,
    check_filters,
    check_layout,
    check_mapping,
    next_layout,
    parameter_names,
)
from genie.dashboards.service import load
from genie.workspace import ResourceRef

DASHBOARDS_PAGE = "dashboards"
WidgetType = Literal["table", "bar", "line", "area", "pie", "metric"]

# Reading a dashboard, changing it and writing it back must not interleave with
# another change to the same dashboard.
_edits = threading.Lock()


@contextmanager
def editing() -> Iterator[None]:
    """Hold the lock for one or more dashboard changes that must land together."""
    with _edits:
        yield


class Create(BaseModel):
    title: str = Field(min_length=1, max_length=200)


class Rename(BaseModel):
    dashboard_id: str
    title: str = Field(min_length=1, max_length=200)


class Delete(BaseModel):
    dashboard_id: str


class Layout(BaseModel):
    x: int
    y: int
    w: int
    h: int


class LayoutItem(Layout):
    id: str


class AddWidget(BaseModel):
    dashboard_id: str
    title: str = Field(min_length=1, max_length=200)
    type: WidgetType
    sql: str = Field(min_length=1, max_length=MAX_SQL_LENGTH)
    mapping: dict[str, Any] = Field(default_factory=dict)
    layout: Layout | None = None


class UpdateWidget(BaseModel):
    dashboard_id: str
    widget_id: str
    title: str | None = Field(default=None, min_length=1, max_length=200)
    type: WidgetType | None = None
    sql: str | None = Field(default=None, min_length=1, max_length=MAX_SQL_LENGTH)
    mapping: dict[str, Any] | None = None
    layout: Layout | None = None


class RemoveWidget(BaseModel):
    dashboard_id: str
    widget_id: str


class SetLayout(BaseModel):
    dashboard_id: str
    layout: list[LayoutItem]


class SetFilters(BaseModel):
    dashboard_id: str
    filters: list[dict[str, Any]]


def _check_widget(ctx: ActionContext, widget: dict[str, Any], filters: list[dict[str, Any]]) -> None:
    """A widget's query is checked when it is saved, not only when it runs."""
    check_query(
        ctx.platform, ctx.actor, widget["sql"], ctx.services.settings.max_rows, "INVALID_QUERY"
    )
    unknown = sorted(parameter_names(widget["sql"]) - {f["name"] for f in filters})
    if unknown:
        raise ApiError(
            422, "UNKNOWN_FILTER", f"组件查询引用了未定义的筛选参数：{', '.join('$' + n for n in unknown)}"
        )
    check_mapping(widget["type"], widget["mapping"])


def _done(doc: dict[str, Any], summary: str, **data: Any) -> ActionResult:
    return ActionResult(
        data={"dashboard": doc, **data},
        affected=[ResourceRef("dashboard", doc["id"])],
        summary=summary,
    )


def create_dashboard(ctx: ActionContext, title: str) -> dict[str, Any]:
    """A new empty dashboard; the caller holds ``editing``."""
    return ctx.write(
        "dashboards",
        uuid.uuid4().hex,
        {"title": title, "owner": ctx.actor.user_id, "widgets": [], "filters": []},
    )


def add_widget(
    ctx: ActionContext,
    dashboard_id: str,
    title: str,
    type: WidgetType,
    sql: str,
    mapping: dict[str, Any],
    layout: dict[str, Any] | None = None,
) -> tuple[dict[str, Any], dict[str, Any]]:
    """Append one checked widget; returns the saved dashboard and the widget."""
    doc = load(ctx.platform, dashboard_id)
    if len(doc["widgets"]) >= MAX_WIDGETS:
        raise ApiError(422, "TOO_MANY_WIDGETS", f"一个仪表盘最多 {MAX_WIDGETS} 个组件")
    widget = {
        "id": uuid.uuid4().hex[:12],
        "title": title,
        "type": type,
        "sql": sql,
        "mapping": mapping,
        "layout": check_layout(layout) if layout is not None else next_layout(doc["widgets"]),
    }
    _check_widget(ctx, widget, doc.get("filters", []))
    doc["widgets"].append(widget)
    return ctx.write("dashboards", doc["id"], doc), widget


def _create(params: Create, ctx: ActionContext) -> ActionResult:
    with editing():
        doc = create_dashboard(ctx, params.title)
    return _done(doc, f"新建仪表盘 {params.title}")


def _rename(params: Rename, ctx: ActionContext) -> ActionResult:
    with editing():
        doc = load(ctx.platform, params.dashboard_id)
        doc["title"] = params.title
        return _done(ctx.write("dashboards", doc["id"], doc), f"重命名仪表盘为 {params.title}")


def _delete(params: Delete, ctx: ActionContext) -> ActionResult:
    with editing():
        doc = load(ctx.platform, params.dashboard_id)
        ctx.remove("dashboards", doc["id"])
    return _done(doc, f"删除仪表盘 {doc['title']}")


def _add_widget(params: AddWidget, ctx: ActionContext) -> ActionResult:
    with editing():
        doc, widget = add_widget(
            ctx,
            params.dashboard_id,
            params.title,
            params.type,
            params.sql,
            params.mapping,
            params.layout.model_dump() if params.layout is not None else None,
        )
    return _done(doc, f"添加组件 {widget['title']}", widget=widget)


def _update_widget(params: UpdateWidget, ctx: ActionContext) -> ActionResult:
    changes = params.model_dump(exclude_none=True, exclude={"dashboard_id", "widget_id"})
    if not changes:
        raise ApiError(422, "INVALID_PARAMS", "至少要修改组件的一个字段")
    with editing():
        doc = load(ctx.platform, params.dashboard_id)
        current = next((w for w in doc["widgets"] if w["id"] == params.widget_id), None)
        if current is None:
            raise ApiError(404, "NOT_FOUND", f"unknown widget: {params.widget_id}")
        if "layout" in changes:
            changes["layout"] = check_layout(changes["layout"])
        widget = {**current, **changes}
        _check_widget(ctx, widget, doc.get("filters", []))
        doc["widgets"] = [widget if w["id"] == widget["id"] else w for w in doc["widgets"]]
        return _done(ctx.write("dashboards", doc["id"], doc), f"修改组件 {widget['title']}", widget=widget)


def _remove_widget(params: RemoveWidget, ctx: ActionContext) -> ActionResult:
    with editing():
        doc = load(ctx.platform, params.dashboard_id)
        widget = next((w for w in doc["widgets"] if w["id"] == params.widget_id), None)
        if widget is None:
            raise ApiError(404, "NOT_FOUND", f"unknown widget: {params.widget_id}")
        doc["widgets"] = [w for w in doc["widgets"] if w["id"] != params.widget_id]
        return _done(ctx.write("dashboards", doc["id"], doc), f"删除组件 {widget['title']}")


def _set_layout(params: SetLayout, ctx: ActionContext) -> ActionResult:
    with editing():
        doc = load(ctx.platform, params.dashboard_id)
        boxes = {item.id: check_layout(item.model_dump(exclude={"id"})) for item in params.layout}
        known = {widget["id"] for widget in doc["widgets"]}
        for widget_id in boxes:
            if widget_id not in known:
                raise ApiError(404, "NOT_FOUND", f"unknown widget: {widget_id}")
        if set(boxes) != known:
            raise ApiError(422, "INVALID_LAYOUT", "布局必须包含仪表盘的全部组件，且每个组件只出现一次")
        for widget in doc["widgets"]:
            widget["layout"] = boxes[widget["id"]]
        return _done(ctx.write("dashboards", doc["id"], doc), "调整组件布局")


def _set_filters(params: SetFilters, ctx: ActionContext) -> ActionResult:
    with editing():
        doc = load(ctx.platform, params.dashboard_id)
        doc["filters"] = check_filters(params.filters)
        return _done(ctx.write("dashboards", doc["id"], doc), f"设置仪表盘筛选（{len(doc['filters'])} 个）")


def register_dashboard_actions(registry: ActionRegistry) -> None:
    """What can be done to a dashboard, by a person or by Genie Code."""
    registry.register(
        Action("dashboard.create", DASHBOARDS_PAGE, "新建一个空仪表盘", Create, _create)
    )
    registry.register(
        Action("dashboard.rename", DASHBOARDS_PAGE, "修改仪表盘的标题", Rename, _rename, resource=ResourceTarget("dashboard", "dashboard_id"))
    )
    registry.register(
        Action(
            "dashboard.delete", DASHBOARDS_PAGE, "删除整个仪表盘【删除类，需用户确认】", Delete, _delete, destructive=True,
            resource=ResourceTarget("dashboard", "dashboard_id"),
        )
    )
    registry.register(
        Action(
            "dashboard.add_widget",
            DASHBOARDS_PAGE,
            "向仪表盘添加一个组件：标题、类型（table/bar/line/area/pie/metric）、只读 SQL 与字段映射",
            AddWidget,
            _add_widget,
            resource=ResourceTarget("dashboard", "dashboard_id"),
        )
    )
    registry.register(
        Action(
            "dashboard.update_widget",
            DASHBOARDS_PAGE,
            "修改仪表盘里某个组件的标题、类型、SQL、字段映射或布局",
            UpdateWidget,
            _update_widget,
            resource=ResourceTarget("dashboard", "dashboard_id"),
        )
    )
    registry.register(
        Action(
            "dashboard.remove_widget",
            DASHBOARDS_PAGE,
            "从仪表盘删除一个组件【删除类，需用户确认】",
            RemoveWidget,
            _remove_widget,
            destructive=True,
            resource=ResourceTarget("dashboard", "dashboard_id"),
        )
    )
    registry.register(
        Action(
            "dashboard.set_layout",
            DASHBOARDS_PAGE,
            "调整组件在 12 列网格上的位置与大小（x, y, w, h）",
            SetLayout,
            _set_layout,
            resource=ResourceTarget("dashboard", "dashboard_id"),
        )
    )
    registry.register(
        Action(
            "dashboard.set_filters",
            DASHBOARDS_PAGE,
            "设置仪表盘级筛选：组件 SQL 里用 $参数名 引用，筛选有值时注入，没有值时该条件不生效",
            SetFilters,
            _set_filters,
            resource=ResourceTarget("dashboard", "dashboard_id"),
        )
    )
