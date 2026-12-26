"""Keeping a query result on a dashboard: the one implementation behind the chat and SQL pages.

Both pages register their own actions over these functions, so a person and Genie Code
go through the same code whichever page they are on.
"""

from __future__ import annotations

from typing import Any

from pydantic import BaseModel, Field

from genie.actions.dashboards import WidgetType, add_widget, create_dashboard, editing
from genie.actions.registry import ActionContext, ActionResult
from genie.dashboards.model import MAX_SQL_LENGTH
from genie.workspace import ResourceRef


class WidgetFromResult(BaseModel):
    title: str = Field(min_length=1, max_length=200)
    type: WidgetType = "table"
    sql: str = Field(min_length=1, max_length=MAX_SQL_LENGTH)
    mapping: dict[str, Any] = Field(default_factory=dict)


class AddToDashboard(WidgetFromResult):
    dashboard_id: str


class CreateDashboard(WidgetFromResult):
    dashboard_title: str = Field(min_length=1, max_length=200)


def _kept(doc: dict[str, Any], widget: dict[str, Any], summary: str) -> ActionResult:
    return ActionResult(
        data={"dashboard": doc, "widget": widget},
        affected=[ResourceRef("dashboard", doc["id"])],
        summary=summary,
    )


def add_result_to_dashboard(params: AddToDashboard, ctx: ActionContext, source: str) -> ActionResult:
    """``source`` names the result in the summary: 问数结果 or 查询结果."""
    with editing():
        doc, widget = add_widget(
            ctx, params.dashboard_id, params.title, params.type, params.sql, params.mapping
        )
    return _kept(doc, widget, f"把{source}「{widget['title']}」加入仪表盘 {doc['title']}")


def create_dashboard_from_result(
    params: CreateDashboard, ctx: ActionContext, source: str
) -> ActionResult:
    # One critical section: the dashboard and its first widget appear together.
    with editing():
        created = create_dashboard(ctx, params.dashboard_title)
        doc, widget = add_widget(
            ctx, created["id"], params.title, params.type, params.sql, params.mapping
        )
    return _kept(doc, widget, f"新建仪表盘 {doc['title']} 并加入{source}「{widget['title']}」")
