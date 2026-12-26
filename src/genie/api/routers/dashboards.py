from __future__ import annotations

from typing import Any

from fastapi import APIRouter, Depends
from pydantic import BaseModel, Field

from genie.api.common import Platform, act, current_actor, get_platform
from genie.dashboards import service
from genie.policy.identity import Actor

router = APIRouter(prefix="/api/v1/dashboards", tags=["dashboards"])


class DataRequest(BaseModel):
    filters: dict[str, Any] = Field(default_factory=dict)


@router.get("")
def list_dashboards(
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return {
        "dashboards": [
            {
                "id": doc["id"],
                "title": doc["title"],
                "owner": doc.get("owner"),
                "widget_count": len(doc.get("widgets", [])),
                "created_at": doc["created_at"],
                "updated_at": doc["updated_at"],
            }
            for doc in platform.store.list("dashboards")
        ]
    }


@router.post("", status_code=201)
def create_dashboard(
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return act(platform, actor, "dashboard.create", **body)["dashboard"]


@router.get("/{dashboard_id}")
def get_dashboard(
    dashboard_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return service.load(platform, dashboard_id)


@router.patch("/{dashboard_id}")
def rename_dashboard(
    dashboard_id: str,
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    service.load(platform, dashboard_id)
    return act(platform, actor, "dashboard.rename", **{**body, "dashboard_id": dashboard_id})["dashboard"]


@router.delete("/{dashboard_id}", status_code=204)
def delete_dashboard(
    dashboard_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    service.load(platform, dashboard_id)
    act(platform, actor, "dashboard.delete", dashboard_id=dashboard_id)


@router.post("/{dashboard_id}/widgets", status_code=201)
def add_widget(
    dashboard_id: str,
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    service.load(platform, dashboard_id)
    return act(platform, actor, "dashboard.add_widget", **{**body, "dashboard_id": dashboard_id})


@router.put("/{dashboard_id}/widgets/{widget_id}")
def update_widget(
    dashboard_id: str,
    widget_id: str,
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    service.load(platform, dashboard_id)
    return act(
        platform,
        actor,
        "dashboard.update_widget",
        **{**body, "dashboard_id": dashboard_id, "widget_id": widget_id},
    )


@router.delete("/{dashboard_id}/widgets/{widget_id}", status_code=204)
def remove_widget(
    dashboard_id: str,
    widget_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    service.load(platform, dashboard_id)
    act(platform, actor, "dashboard.remove_widget", dashboard_id=dashboard_id, widget_id=widget_id)


@router.post("/{dashboard_id}/widgets/{widget_id}/data")
def fetch_widget_data(
    dashboard_id: str,
    widget_id: str,
    body: DataRequest,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    dashboard = service.load(platform, dashboard_id)
    return service.fetch_widget(platform, actor, dashboard, widget_id, body.filters)


@router.put("/{dashboard_id}/layout")
def set_layout(
    dashboard_id: str,
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    service.load(platform, dashboard_id)
    return act(platform, actor, "dashboard.set_layout", **{**body, "dashboard_id": dashboard_id})["dashboard"]


@router.put("/{dashboard_id}/filters")
def set_filters(
    dashboard_id: str,
    body: dict[str, Any],
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    service.load(platform, dashboard_id)
    return act(platform, actor, "dashboard.set_filters", **{**body, "dashboard_id": dashboard_id})["dashboard"]


@router.post("/{dashboard_id}/undo")
def undo_dashboard(
    dashboard_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    return service.undo(platform, actor, dashboard_id)


@router.get("/{dashboard_id}/revisions")
def list_revisions(
    dashboard_id: str,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    service.load(platform, dashboard_id)
    return {"revisions": service.revisions(platform, dashboard_id)}


@router.post("/{dashboard_id}/data")
def fetch_data(
    dashboard_id: str,
    body: DataRequest,
    actor: Actor = Depends(current_actor),
    platform: Platform = Depends(get_platform),
):
    dashboard = service.load(platform, dashboard_id)
    return service.fetch(platform, actor, dashboard, body.filters)
