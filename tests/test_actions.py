from __future__ import annotations

import json
import shutil
import time
from dataclasses import replace
from types import SimpleNamespace
from typing import Any

import pytest
from fastapi import Depends
from fastapi.testclient import TestClient
from pydantic import BaseModel

from genie.actions import (
    Action,
    ActionContext,
    ActionError,
    ActionRegistry,
    ActionResult,
    Change,
    ResourceTarget,
)
from genie.api.app import create_app
from genie.api.common import ApiError, current_actor, get_platform
from genie.policy.identity import GENIE_CODE, Actor
from genie.workspace import ResourceRef
from tests.agents_dir import agents_dir_with_sales_only

ALICE = {"X-User-Id": "alice"}


class CreateDashboard(BaseModel):
    title: str
    widgets: int = 0


@pytest.fixture
def platform(env):
    app = create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", seed=False)
    platform = app.state.platform
    platform.actions = ActionRegistry()
    return platform


def register_sample_actions(registry: ActionRegistry) -> list[CreateDashboard]:
    """Three actions: one that creates a dashboard, one destructive, one read-only."""
    seen: list[CreateDashboard] = []

    def create(params: CreateDashboard, ctx: ActionContext) -> ActionResult:
        seen.append(params)
        doc = ctx.store.put("dashboards", "d1", {"title": params.title})
        return ActionResult(
            data={"dashboard": doc},
            affected=[ResourceRef("dashboard", "d1")],
            summary=f"新建仪表盘 {params.title}",
        )

    registry.register(
        Action(
            name="dashboard.create",
            page="dashboards",
            description="新建仪表盘",
            params=CreateDashboard,
            handler=create,
        )
    )
    registry.register(
        Action(
            name="dashboard.delete",
            page="dashboards",
            description="删除仪表盘",
            params=CreateDashboard,
            handler=lambda params, ctx: ActionResult(),
            destructive=True,
        )
    )
    registry.register(
        Action(
            name="catalog.describe",
            page="catalog",
            description="查看表结构",
            params=CreateDashboard,
            handler=lambda params, ctx: ActionResult(),
            mutates=False,
        )
    )
    return seen


@pytest.fixture
def calls(platform):
    return register_sample_actions(platform.actions)


def invoke(platform, name, params, actor: Actor | None = None, tag: str | None = None):
    actor = actor or Actor("alice")
    return platform.actions.invoke(name, params, ActionContext(platform=platform, actor=actor), tag=tag)


def test_list_returns_the_actions_of_one_page_sorted_by_name(platform, calls):
    assert [a.name for a in platform.actions.list("dashboards")] == [
        "dashboard.create",
        "dashboard.delete",
    ]
    assert [a.name for a in platform.actions.list()] == [
        "catalog.describe",
        "dashboard.create",
        "dashboard.delete",
    ]
    assert platform.actions.list("nope") == []


def test_registering_the_same_name_twice_is_rejected(platform, calls):
    with pytest.raises(ValueError):
        platform.actions.register(
            Action(
                name="dashboard.create",
                page="dashboards",
                description="x",
                params=CreateDashboard,
                handler=lambda params, ctx: ActionResult(),
            )
        )


def test_describe_includes_the_parameter_schema(platform, calls):
    described = {d["name"]: d for d in platform.actions.describe("dashboards")}
    assert described["dashboard.create"] == {
        "name": "dashboard.create",
        "page": "dashboards",
        "description": "新建仪表盘",
        "params_schema": {
            "properties": {
                "title": {"title": "Title", "type": "string"},
                "widgets": {"default": 0, "title": "Widgets", "type": "integer"},
            },
            "required": ["title"],
            "title": "CreateDashboard",
            "type": "object",
        },
        "destructive": False,
        "mutates": True,
    }
    assert described["dashboard.delete"]["destructive"] is True


def test_invoke_validates_parameters_and_returns_the_result(platform, calls):
    result = invoke(platform, "dashboard.create", {"title": "销售总览", "widgets": "3"})
    assert calls == [CreateDashboard(title="销售总览", widgets=3)]
    assert result.data["dashboard"]["title"] == "销售总览"
    assert result.affected == [ResourceRef("dashboard", "d1")]
    assert result.summary == "新建仪表盘 销售总览"


def test_successful_invoke_is_audited(platform, calls):
    invoke(platform, "dashboard.create", {"title": "销售总览"})
    (entry,) = platform.audit.query()
    assert entry["actor"] == {"kind": "user", "user_id": "alice"}
    assert entry["action"] == "dashboard.create"
    assert entry["resource"] == {"type": "dashboard", "id": "d1"}
    assert entry["result"] == "success"
    assert entry["summary"] == "新建仪表盘 销售总览"


def test_genie_code_is_audited_as_its_own_actor_kind(platform, calls):
    invoke(platform, "dashboard.create", {"title": "x"}, actor=Actor("alice", GENIE_CODE))
    assert platform.audit.query(actor_kind=GENIE_CODE)[0]["actor"]["user_id"] == "alice"


def test_unknown_action_is_rejected_and_audited(platform, calls):
    with pytest.raises(ActionError) as excinfo:
        invoke(platform, "dashboard.nope", {})
    assert excinfo.value.code == "UNKNOWN_ACTION"
    assert excinfo.value.status_code == 404
    (entry,) = platform.audit.query()
    assert entry["action"] == "dashboard.nope"
    assert entry["result"] == "failure"
    assert entry["resource"] is None


def test_a_failed_action_names_the_resource_it_was_aimed_at(platform):
    def deny(params, ctx):
        raise ApiError(404, "NOT_FOUND", "unknown dashboard")

    platform.actions.register(
        Action(
            "dashboard.rename",
            "dashboards",
            "改名",
            CreateDashboard,
            deny,
            resource=ResourceTarget("dashboard", "title"),
        )
    )
    with pytest.raises(ApiError):
        invoke(platform, "dashboard.rename", {"title": "d9"})
    (entry,) = platform.audit.query()
    assert entry["result"] == "failure"
    assert entry["resource"] == {"type": "dashboard", "id": "d9"}


def test_a_resource_without_an_id_is_named_by_its_type_alone(platform):
    def deny(params, ctx):
        raise PermissionError("nope")

    platform.actions.register(
        Action(
            "policy.grant_table",
            "governance",
            "授权",
            CreateDashboard,
            deny,
            resource=ResourceTarget("policy"),
        )
    )
    with pytest.raises(ApiError):
        invoke(platform, "policy.grant_table", {"title": "x"})
    (entry,) = platform.audit.query()
    assert entry["resource"] == {"type": "policy", "id": None}


def test_invalid_parameters_name_the_resource_too(platform):
    def never(params, ctx):
        raise AssertionError("the handler must not run")

    platform.actions.register(
        Action(
            "dashboard.rename",
            "dashboards",
            "改名",
            CreateDashboard,
            never,
            resource=ResourceTarget("dashboard", "title"),
        )
    )
    with pytest.raises(ActionError) as excinfo:
        invoke(platform, "dashboard.rename", {"title": "d9", "widgets": "many"})
    assert excinfo.value.code == "INVALID_PARAMS"
    (entry,) = platform.audit.query()
    assert entry["resource"] == {"type": "dashboard", "id": "d9"}


def test_an_action_without_a_declared_resource_still_names_none(platform, calls):
    with pytest.raises(ActionError):
        invoke(platform, "dashboard.create", {"widgets": 1})
    assert platform.audit.query()[0]["resource"] is None


def test_the_product_actions_declare_their_resources(product):
    with pytest.raises(ApiError) as excinfo:
        invoke(product.platform, "dashboard.delete", {"dashboard_id": "nope"})
    assert excinfo.value.status_code == 404
    (entry,) = product.platform.audit.query()
    assert entry["action"] == "dashboard.delete"
    assert entry["resource"] == {"type": "dashboard", "id": "nope"}

    unknown_table = product.client.post("/api/v1/catalog/tables/sales.ghosts/questions", headers=ALICE)
    assert unknown_table.status_code == 404
    assert product.platform.audit.query()[0]["resource"] == {"type": "table", "id": "sales.ghosts"}


def test_a_rejected_policy_change_names_the_policy(workbench):
    with pytest.raises(ApiError):
        invoke(workbench.platform, "policy.grant_table", {"group": "nope", "table": "sales.customers"})
    (entry,) = workbench.platform.audit.query()
    assert entry["action"] == "policy.grant_table"
    assert entry["resource"] == {"type": "policy", "id": None}


def test_invalid_parameters_are_rejected_before_the_handler_runs(platform, calls):
    with pytest.raises(ActionError) as excinfo:
        invoke(platform, "dashboard.create", {"widgets": 1})
    assert excinfo.value.code == "INVALID_PARAMS"
    assert excinfo.value.status_code == 422
    assert excinfo.value.details[0]["loc"] == ["title"]
    assert calls == []
    assert platform.audit.query()[0]["result"] == "failure"


def test_unknown_user_is_401(platform, calls):
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "dashboard.create", {"title": "x"}, actor=Actor("mallory"))
    assert excinfo.value.status_code == 401
    assert platform.audit.query()[0]["actor"]["user_id"] == "mallory"
    assert platform.audit.query()[0]["result"] == "failure"


def test_forbidden_from_the_handler_propagates_and_is_audited(platform):
    def deny(params, ctx):
        raise ApiError(403, "FORBIDDEN", "no access to sales.orders")

    platform.actions.register(
        Action("dashboard.create", "dashboards", "x", CreateDashboard, deny)
    )
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "dashboard.create", {"title": "x"})
    assert excinfo.value.status_code == 403
    assert platform.audit.query()[0]["result"] == "failure"


def test_permission_error_from_the_handler_becomes_403(platform):
    def deny(params, ctx):
        raise PermissionError("dave cannot reach any agent")

    platform.actions.register(
        Action("dashboard.create", "dashboards", "x", CreateDashboard, deny)
    )
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "dashboard.create", {"title": "x"})
    assert excinfo.value.status_code == 403
    assert excinfo.value.code == "FORBIDDEN"


def test_unexpected_handler_failure_is_wrapped_and_audited(platform):
    def crash(params, ctx):
        raise RuntimeError("disk on fire")

    platform.actions.register(
        Action("dashboard.create", "dashboards", "x", CreateDashboard, crash)
    )
    with pytest.raises(ActionError) as excinfo:
        invoke(platform, "dashboard.create", {"title": "x"})
    assert excinfo.value.code == "ACTION_FAILED"
    assert excinfo.value.status_code == 500
    assert "disk on fire" in excinfo.value.message
    assert platform.audit.query()[0]["result"] == "failure"


def test_handler_that_returns_something_else_fails(platform):
    platform.actions.register(
        Action("dashboard.create", "dashboards", "x", CreateDashboard, lambda params, ctx: None)
    )
    with pytest.raises(ActionError) as excinfo:
        invoke(platform, "dashboard.create", {"title": "x"})
    assert excinfo.value.code == "ACTION_FAILED"


def test_actions_endpoint_lists_the_actions_of_a_page(env):
    app = create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", seed=False)
    app.state.platform.actions = ActionRegistry()  # sample actions only
    register_sample_actions(app.state.platform.actions)
    with TestClient(app) as c:
        response = c.get("/api/v1/actions?page=dashboards", headers=ALICE)
        assert response.status_code == 200
        assert [a["name"] for a in response.json()] == ["dashboard.create", "dashboard.delete"]
        everything = c.get("/api/v1/actions", headers=ALICE).json()
        assert [a["name"] for a in everything if a["page"] != "common"] == [
            "catalog.describe",
            "dashboard.create",
            "dashboard.delete",
        ]
        assert c.get("/api/v1/actions?page=nope", headers=ALICE).json() == []
        assert c.get("/api/v1/actions").status_code == 401


def test_action_errors_leave_the_api_in_the_unified_shape(env):
    app = create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", seed=False)
    app.state.platform.actions = ActionRegistry()  # sample actions only
    register_sample_actions(app.state.platform.actions)

    @app.post("/api/v1/_probe/invoke/{name}")
    def invoke_route(name: str, body: dict, actor: Actor = Depends(current_actor), platform=Depends(get_platform)):
        return platform.actions.invoke(name, body, ActionContext(platform=platform, actor=actor)).data

    with TestClient(app) as c:
        unknown = c.post("/api/v1/_probe/invoke/dashboard.nope", json={}, headers=ALICE)
        assert unknown.status_code == 404
        assert unknown.json()["error"]["code"] == "UNKNOWN_ACTION"
        invalid = c.post("/api/v1/_probe/invoke/dashboard.create", json={}, headers=ALICE)
        assert invalid.status_code == 422
        assert invalid.json()["error"]["code"] == "INVALID_PARAMS"
        assert invalid.json()["error"]["details"][0]["loc"] == ["title"]
        ok = c.post("/api/v1/_probe/invoke/dashboard.create", json={"title": "x"}, headers=ALICE)
        assert ok.status_code == 200
        assert ok.json()["dashboard"]["title"] == "x"


# --- changes and undo -----------------------------------------------------------


def register_rename(platform, handler=None):
    def rename(params: CreateDashboard, ctx: ActionContext) -> ActionResult:
        if handler is not None:
            handler(params, ctx)
        ctx.write("dashboards", "d1", {"title": params.title})
        return ActionResult(affected=[ResourceRef("dashboard", "d1")], summary="改名")

    platform.actions.register(
        Action("dashboard.rename", "dashboards", "改名", CreateDashboard, rename)
    )


def test_writes_through_the_context_record_a_revision(platform):
    register_rename(platform)
    invoke(platform, "dashboard.rename", {"title": "v1"})
    result = invoke(platform, "dashboard.rename", {"title": "v2"})

    assert platform.store.get("dashboards", "d1")["title"] == "v2"
    assert result.changes == [Change(kind="dashboards", id="d1", tag=result.changes[0].tag)]
    # newest first: the version the second rename replaced, then "did not exist" from the first
    replaced, created = platform.revisions.list("dashboards", "d1")
    assert replaced["data"]["title"] == "v1"
    assert replaced["tag"] == result.changes[0].tag
    assert created["data"] is None


def test_revisions_can_be_tagged_by_the_caller(platform):
    register_rename(platform)
    invoke(platform, "dashboard.rename", {"title": "v1"})
    result = invoke(platform, "dashboard.rename", {"title": "v2"}, tag="step-7")
    assert result.changes[0].tag == "step-7"
    assert platform.revisions.list("dashboards", "d1")[0]["tag"] == "step-7"


def test_removal_through_the_context_records_the_deleted_version(platform):
    platform.store.put("dashboards", "d1", {"title": "v1"})

    def remove(params, ctx):
        ctx.remove("dashboards", "d1")
        return ActionResult(affected=[ResourceRef("dashboard", "d1")], summary="删除")

    platform.actions.register(Action("dashboard.delete", "dashboards", "删除", CreateDashboard, remove))
    result = invoke(platform, "dashboard.delete", {"title": "x"})

    assert platform.store.get("dashboards", "d1") is None
    assert platform.revisions.list("dashboards", "d1")[0]["data"]["title"] == "v1"
    assert platform.revisions.restore("dashboards", "d1", result.changes[0].tag, platform.store)
    assert platform.store.get("dashboards", "d1")["title"] == "v1"


def test_removing_something_that_is_not_there_records_no_revision(platform):
    def remove(params, ctx):
        assert ctx.remove("dashboards", "ghost") is False
        return ActionResult()

    platform.actions.register(Action("dashboard.delete", "dashboards", "删除", CreateDashboard, remove))
    result = invoke(platform, "dashboard.delete", {"title": "x"})
    assert result.changes == []
    assert platform.revisions.list("dashboards", "ghost") == []


def test_a_failed_action_rolls_back_what_it_wrote(platform):
    platform.store.put("dashboards", "d1", {"title": "before"})

    def crash(params, ctx):
        ctx.write("dashboards", "d1", {"title": "half done"})
        ctx.write("dashboards", "d2", {"title": "new"})
        raise RuntimeError("boom")

    register_rename(platform, handler=crash)
    with pytest.raises(ActionError):
        invoke(platform, "dashboard.rename", {"title": "v2"})

    assert platform.store.get("dashboards", "d1")["title"] == "before"
    assert platform.store.get("dashboards", "d2") is None
    assert platform.revisions.list("dashboards", "d1") == []
    assert platform.audit.query()[0]["result"] == "failure"


def test_a_read_only_action_cannot_write(platform):
    def sneaky(params, ctx):
        ctx.write("dashboards", "d1", {"title": "x"})
        return ActionResult()

    platform.actions.register(
        Action("catalog.sneaky", "catalog", "x", CreateDashboard, sneaky, mutates=False)
    )
    with pytest.raises(ActionError):
        invoke(platform, "catalog.sneaky", {"title": "x"})
    assert platform.store.get("dashboards", "d1") is None


def test_a_read_only_action_may_read(platform):
    platform.store.put("dashboards", "d1", {"title": "v1"})

    def peek(params, ctx):
        return ActionResult(data={"title": ctx.store.get("dashboards", "d1")["title"]})

    platform.actions.register(
        Action("catalog.peek", "catalog", "x", CreateDashboard, peek, mutates=False)
    )
    assert invoke(platform, "catalog.peek", {"title": "x"}).data == {"title": "v1"}


# --- common read-only actions ----------------------------------------------------

from langchain_core.messages import AIMessage

from genie.actions.common import register_common_actions
from tests.fake_model import ScriptedChatModel
from tests.test_runtime import run_sql_call

BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"


@pytest.fixture
def common(platform):
    register_common_actions(platform.actions)
    return platform.actions


def test_common_actions_are_registered_as_read_only(common):
    assert [a.name for a in common.list("common")] == [
        "agents.list",
        "catalog.describe_table",
        "catalog.search",
        "chat.ask",
    ]
    assert all(not a.mutates and not a.destructive for a in common.list("common"))


def test_the_app_registers_the_common_actions(env):
    app = create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", seed=False)
    with TestClient(app) as c:
        listed = c.get("/api/v1/actions?page=common", headers=ALICE).json()
    assert [a["name"] for a in listed] == [
        "agents.list",
        "catalog.describe_table",
        "catalog.search",
        "chat.ask",
    ]


def test_catalog_search_matches_names_comments_and_columns(platform, common):
    by_column = invoke(platform, "catalog.search", {"query": "phone"}).data["matches"]
    assert [m["table"] for m in by_column] == ["sales.customers"]
    assert by_column[0]["columns"] == ["phone"]

    by_name = invoke(platform, "catalog.search", {"query": "CUSTOMER"}).data["matches"]
    assert {m["table"] for m in by_name} == {"sales.customers", "sales.orders"}
    orders = next(m for m in by_name if m["table"] == "sales.orders")
    assert orders["columns"] == ["customer_id"]

    assert invoke(platform, "catalog.search", {"query": "没有这个"}).data["matches"] == []


def test_catalog_search_only_returns_tables_the_user_can_read(platform, common):
    assert invoke(platform, "catalog.search", {"query": "orders"}, actor=Actor("dave")).data["matches"] == []


def test_describe_table_returns_columns_types_and_comments(platform, common):
    data = invoke(platform, "catalog.describe_table", {"table": "sales.customers"}).data
    assert data["table"] == "sales.customers"
    phone = next(c for c in data["columns"] if c["name"] == "phone")
    assert phone["type"]
    assert set(phone) == {"name", "type", "comment"}


def test_describe_table_is_forbidden_without_access_and_404_when_unknown(platform, common):
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "catalog.describe_table", {"table": "sales.orders"}, actor=Actor("dave"))
    assert excinfo.value.status_code == 403
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "catalog.describe_table", {"table": "sales.ghosts"})
    assert excinfo.value.status_code == 404


def test_agents_list_returns_the_agents_the_user_can_reach(platform, common):
    agents = invoke(platform, "agents.list", {}).data["agents"]
    assert [a["id"] for a in agents] == ["sales"]
    assert agents[0]["name"] == "销售分析"
    assert invoke(platform, "agents.list", {}, actor=Actor("dave")).data["agents"] == []


def test_ask_an_agent_returns_the_answer_sql_and_rows(platform, common):
    platform.make_model = lambda _settings: ScriptedChatModel(
        replies=[run_sql_call(BY_REGION), AIMessage(content="共 52 个")]
    )
    result = invoke(platform, "chat.ask", {"agent_id": "sales", "question": "各地区客户数"}, actor=Actor("bob"))

    assert result.data["answer"] == "共 52 个"
    assert result.data["sql"].startswith("SELECT")
    assert result.data["columns"] == ["region", "n"]
    assert result.data["rows"] == [{"region": "east", "n": 52}]  # bob's row filter applies
    assert result.data["row_count"] == 1
    assert result.data["truncated"] is False
    assert result.summary == "向 销售分析 提问：各地区客户数"
    assert platform.audit.query()[0]["action"] == "chat.ask"


def test_ask_hands_the_model_a_bounded_number_of_rows(platform, common):
    platform.make_model = lambda _settings: ScriptedChatModel(
        replies=[run_sql_call("SELECT id FROM sales.orders"), AIMessage(content="好了")]
    )
    data = invoke(platform, "chat.ask", {"agent_id": "sales", "question": "订单"}).data
    assert data["row_count"] == 800
    assert len(data["rows"]) == 50
    assert data["truncated"] is True


def test_ask_rejects_an_unknown_or_inaccessible_agent(platform, common):
    platform.make_model = lambda _settings: ScriptedChatModel(replies=[AIMessage(content="不该被调用")])
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "chat.ask", {"agent_id": "nope", "question": "q"})
    assert excinfo.value.status_code == 404
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "chat.ask", {"agent_id": "sales", "question": "q"}, actor=Actor("dave"))
    assert excinfo.value.status_code == 403


# --- chat page actions -----------------------------------------------------------

BY_REGION_SQL = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"


@pytest.fixture
def product(env):
    """The real app, with every page action registered and a scripted model queue."""
    models: list[ScriptedChatModel] = []
    app = create_app(
        env.services,
        model_factory=lambda _settings: models.pop(0),
        workspace_dir=env.workspace,
        web_dist=env.workspace / "no-dist",
        seed=False,
    )
    with TestClient(app) as client:
        yield SimpleNamespace(client=client, platform=app.state.platform, models=models)


def new_dashboard(product, title: str = "销售") -> str:
    return product.client.post("/api/v1/dashboards", json={"title": title}, headers=ALICE).json()["id"]


def test_the_chat_page_offers_its_actions(product):
    listed = product.client.get("/api/v1/actions?page=chat", headers=ALICE).json()
    assert [a["name"] for a in listed] == [
        "chat.add_to_dashboard",
        "chat.create_dashboard",
        "chat.suggest_followups",
    ]
    assert [a["mutates"] for a in listed] == [True, True, False]


def test_a_result_can_be_added_to_an_existing_dashboard(product):
    dashboard_id = new_dashboard(product)
    response = product.client.post(
        f"/api/v1/chat/dashboards/{dashboard_id}/widgets",
        json={
            "title": "各地区客户数",
            "type": "bar",
            "sql": BY_REGION_SQL,
            "mapping": {"x": "region", "y": "n"},
        },
        headers=ALICE,
    )
    assert response.status_code == 201
    body = response.json()
    assert body["widget"]["title"] == "各地区客户数"
    assert body["widget"]["type"] == "bar"
    assert body["widget"]["mapping"] == {"x": "region", "y": "n"}
    assert body["dashboard"]["id"] == dashboard_id
    saved = product.client.get(f"/api/v1/dashboards/{dashboard_id}", headers=ALICE).json()
    assert [w["id"] for w in saved["widgets"]] == [body["widget"]["id"]]
    assert product.platform.audit.query()[0]["action"] == "chat.add_to_dashboard"
    assert product.platform.audit.query()[0]["result"] == "success"


def test_a_result_can_start_a_new_dashboard(product):
    response = product.client.post(
        "/api/v1/chat/dashboards",
        json={
            "dashboard_title": "客户洞察",
            "title": "各地区客户数",
            "type": "table",
            "sql": BY_REGION_SQL,
        },
        headers=ALICE,
    )
    assert response.status_code == 201
    body = response.json()
    assert body["dashboard"]["title"] == "客户洞察"
    assert [w["id"] for w in body["dashboard"]["widgets"]] == [body["widget"]["id"]]
    assert body["widget"]["type"] == "table"
    listed = product.client.get("/api/v1/dashboards", headers=ALICE).json()["dashboards"]
    assert [d["title"] for d in listed] == ["客户洞察"]


def test_a_result_that_does_not_fit_its_dashboard_changes_nothing(product):
    dashboard_id = new_dashboard(product)
    rejected = product.client.post(
        f"/api/v1/chat/dashboards/{dashboard_id}/widgets",
        json={"title": "删除", "type": "table", "sql": "DELETE FROM sales.orders"},
        headers=ALICE,
    )
    assert rejected.status_code == 422
    assert rejected.json()["error"]["code"] == "INVALID_QUERY"
    missing = product.client.post(
        "/api/v1/chat/dashboards/ghost/widgets",
        json={"title": "x", "type": "table", "sql": BY_REGION_SQL},
        headers=ALICE,
    )
    assert missing.status_code == 404
    assert product.client.get(f"/api/v1/dashboards/{dashboard_id}", headers=ALICE).json()["widgets"] == []


def test_a_new_dashboard_is_not_left_behind_when_the_result_does_not_fit(product):
    rejected = product.client.post(
        "/api/v1/chat/dashboards",
        json={
            "dashboard_title": "不该留下",
            "title": "x",
            "type": "bar",
            "sql": BY_REGION_SQL,
            "mapping": {"x": "region"},
        },
        headers=ALICE,
    )
    assert rejected.status_code == 422
    assert rejected.json()["error"]["code"] == "INVALID_MAPPING"
    assert product.client.get("/api/v1/dashboards", headers=ALICE).json()["dashboards"] == []


def test_followups_are_generated_from_the_question_and_result(product):
    model = ScriptedChatModel(replies=[AIMessage(content='["按月看趋势", "只看华东", "哪个品类最高？"]')])
    product.models.append(model)
    response = product.client.post(
        "/api/v1/chat/followups",
        json={"question": "各地区客户数", "sql": BY_REGION_SQL, "answer": "共 4 个地区"},
        headers=ALICE,
    )
    assert response.status_code == 200
    assert response.json() == {"questions": ["按月看趋势", "只看华东", "哪个品类最高？"]}
    seen = " ".join(model.seen_contents[0])
    assert "各地区客户数" in seen
    assert BY_REGION_SQL in seen
    assert "共 4 个地区" in seen


def test_followups_survive_a_plain_or_fenced_reply_and_are_capped(product):
    product.models.append(ScriptedChatModel(replies=[AIMessage(content="1. 问题一\n- 问题二\n\n问题三")]))
    plain = product.client.post("/api/v1/chat/followups", json={"question": "q"}, headers=ALICE)
    assert plain.json()["questions"] == ["问题一", "问题二", "问题三"]

    fenced = ScriptedChatModel(replies=[AIMessage(content='```json\n["甲", "乙"]\n```')])
    product.models.append(fenced)
    wrapped = product.client.post("/api/v1/chat/followups", json={"question": "q"}, headers=ALICE)
    assert wrapped.json()["questions"] == ["甲", "乙"]

    product.models.append(
        ScriptedChatModel(replies=[AIMessage(content=json.dumps([f"问题{i}" for i in range(9)]))])
    )
    capped = product.client.post("/api/v1/chat/followups", json={"question": "q"}, headers=ALICE)
    assert len(capped.json()["questions"]) == 5


def test_followups_need_a_question_and_change_nothing(product):
    missing = product.client.post("/api/v1/chat/followups", json={}, headers=ALICE)
    assert missing.status_code == 422
    assert missing.json()["error"]["code"] == "INVALID_PARAMS"

    product.models.append(ScriptedChatModel(replies=[AIMessage(content='["追问"]')]))
    product.client.post("/api/v1/chat/followups", json={"question": "q"}, headers=ALICE)
    assert product.platform.store.list("dashboards") == []
    assert product.platform.store.list("drafts") == []
    # newest first: the attempt that ran, then the one rejected for a missing question
    succeeded, rejected = product.platform.audit.query()
    assert (succeeded["action"], succeeded["result"]) == ("chat.suggest_followups", "success")
    assert (rejected["action"], rejected["result"]) == ("chat.suggest_followups", "failure")


# --- SQL page actions -------------------------------------------------------------

CUSTOMER_COUNT_SQL = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"


def test_the_sql_page_offers_its_actions(product):
    listed = product.client.get("/api/v1/actions?page=sql", headers=ALICE).json()
    assert [a["name"] for a in listed] == [
        "sql.add_to_dashboard",
        "sql.clear_history",
        "sql.create_dashboard",
        "sql.delete",
        "sql.generate",
        "sql.run",
        "sql.save",
    ]
    assert [a["mutates"] for a in listed] == [True, True, True, True, False, True, True]
    assert [a["destructive"] for a in listed] == [False, True, False, True, False, False, False]


def test_a_sql_result_can_be_added_to_an_existing_dashboard(product):
    dashboard_id = new_dashboard(product)
    response = product.client.post(
        f"/api/v1/queries/dashboards/{dashboard_id}/widgets",
        json={
            "title": "各地区客户数",
            "type": "bar",
            "sql": CUSTOMER_COUNT_SQL,
            "mapping": {"x": "region", "y": "n"},
        },
        headers=ALICE,
    )
    assert response.status_code == 201
    body = response.json()
    assert body["widget"]["title"] == "各地区客户数"
    assert body["widget"]["type"] == "bar"
    assert body["widget"]["sql"] == CUSTOMER_COUNT_SQL
    assert body["widget"]["mapping"] == {"x": "region", "y": "n"}
    assert body["dashboard"]["id"] == dashboard_id
    saved = product.client.get(f"/api/v1/dashboards/{dashboard_id}", headers=ALICE).json()
    assert [w["id"] for w in saved["widgets"]] == [body["widget"]["id"]]
    assert product.platform.audit.query()[0]["action"] == "sql.add_to_dashboard"
    assert product.platform.audit.query()[0]["result"] == "success"


def test_a_sql_result_can_start_a_new_dashboard(product):
    response = product.client.post(
        "/api/v1/queries/dashboards",
        json={
            "dashboard_title": "客户洞察",
            "title": "各地区客户数",
            "type": "table",
            "sql": CUSTOMER_COUNT_SQL,
        },
        headers=ALICE,
    )
    assert response.status_code == 201
    body = response.json()
    assert body["dashboard"]["title"] == "客户洞察"
    assert [w["id"] for w in body["dashboard"]["widgets"]] == [body["widget"]["id"]]
    assert body["widget"]["type"] == "table"
    listed = product.client.get("/api/v1/dashboards", headers=ALICE).json()["dashboards"]
    assert [d["title"] for d in listed] == ["客户洞察"]
    assert product.platform.audit.query()[0]["action"] == "sql.create_dashboard"


def test_a_sql_result_that_does_not_fit_its_dashboard_changes_nothing(product):
    dashboard_id = new_dashboard(product)
    rejected = product.client.post(
        f"/api/v1/queries/dashboards/{dashboard_id}/widgets",
        json={"title": "删除", "type": "table", "sql": "DELETE FROM sales.orders"},
        headers=ALICE,
    )
    assert rejected.status_code == 422
    assert rejected.json()["error"]["code"] == "INVALID_QUERY"
    assert product.client.get(f"/api/v1/dashboards/{dashboard_id}", headers=ALICE).json()["widgets"] == []
    assert product.platform.audit.query()[0]["result"] == "failure"


def test_a_saved_query_name_is_not_mistaken_for_a_dashboard_route(product):
    """`/queries/dashboards` is the keep-a-result route, not a saved query called "dashboards"."""
    created = product.client.post(
        "/api/v1/queries", json={"name": "dashboards", "sql": CUSTOMER_COUNT_SQL}, headers=ALICE
    )
    assert created.status_code == 201
    kept = product.client.post(
        "/api/v1/queries/dashboards",
        json={"dashboard_title": "客户洞察", "title": "各地区客户数", "sql": CUSTOMER_COUNT_SQL},
        headers=ALICE,
    )
    assert kept.status_code == 201
    assert kept.json()["dashboard"]["title"] == "客户洞察"
    assert product.client.get("/api/v1/queries", headers=ALICE).json()["queries"][0]["name"] == "dashboards"


def test_running_through_the_action_answers_and_is_recorded(product):
    response = product.client.post("/api/v1/queries/execute", json={"sql": CUSTOMER_COUNT_SQL}, headers=ALICE)
    assert response.status_code == 200
    body = response.json()
    assert body["columns"] == ["region", "n"]
    assert body["row_count"] == len(body["rows"]) == 4
    assert body["truncated"] is False
    assert body["user_id"] == "alice"

    (entry,) = product.client.get("/api/v1/queries/history", headers=ALICE).json()["entries"]
    assert entry["id"] == body["id"]
    assert entry["status"] == "succeeded"
    assert entry["row_count"] == 4
    assert product.platform.audit.query()[0]["action"] == "sql.run"
    assert product.platform.audit.query()[0]["result"] == "success"


def test_running_through_the_action_reports_the_history_entry_it_wrote(product):
    result = invoke(product.platform, "sql.run", {"sql": CUSTOMER_COUNT_SQL})
    assert result.affected == [ResourceRef("history", result.data["id"])]


def test_a_rejected_run_is_recorded_and_audited_as_a_failure(product):
    response = product.client.post(
        "/api/v1/queries/execute", json={"sql": "DELETE FROM sales.orders"}, headers=ALICE
    )
    assert response.status_code == 422
    assert response.json()["error"]["code"] == "QUERY_REJECTED"

    (entry,) = product.client.get("/api/v1/queries/history", headers=ALICE).json()["entries"]
    assert entry["status"] == "rejected"
    assert entry["sql"] == "DELETE FROM sales.orders"
    assert entry["error"] == response.json()["error"]["message"]
    assert product.platform.audit.query()[0]["action"] == "sql.run"
    assert product.platform.audit.query()[0]["result"] == "failure"


def test_the_history_can_be_cleared_through_the_action(product):
    platform = product.platform
    invoke(platform, "sql.run", {"sql": CUSTOMER_COUNT_SQL})
    invoke(platform, "sql.run", {"sql": "SELECT 1 AS one"})
    invoke(platform, "sql.run", {"sql": "SELECT 2 AS two"}, actor=Actor("bob"))
    assert len(platform.store.list("history")) == 3

    cleared = invoke(platform, "sql.clear_history", {})
    assert cleared.data["cleared"] == 2
    assert [entry["user_id"] for entry in platform.store.list("history")] == ["bob"]
    entry = platform.audit.query()[0]
    assert (entry["action"], entry["result"], entry["resource"]) == (
        "sql.clear_history",
        "success",
        {"type": "history", "id": None},
    )

    undo_all(platform, cleared)
    assert len(platform.store.list("history")) == 3


def test_a_saved_query_can_be_overwritten_and_undone(product):
    created = invoke(product.platform, "sql.save", {"name": "地区", "sql": "SELECT 1 AS one"})
    query_id = created.data["query"]["id"]
    assert created.data["created"] is True
    assert created.data["query"]["owner"] == "alice"

    overwritten = invoke(
        product.platform, "sql.save", {"query_id": query_id, "name": "地区", "sql": "SELECT 2 AS two"}
    )
    assert overwritten.data["created"] is False
    assert product.platform.store.get("queries", query_id)["sql"] == "SELECT 2 AS two"

    assert product.platform.revisions.restore(
        "queries", query_id, overwritten.changes[0].tag, product.platform.store
    )
    assert product.platform.store.get("queries", query_id)["sql"] == "SELECT 1 AS one"


def test_the_routes_save_overwrite_and_delete_through_the_actions(product):
    created = product.client.post(
        "/api/v1/queries", json={"name": "地区", "sql": CUSTOMER_COUNT_SQL}, headers=ALICE
    )
    assert created.status_code == 201
    query_id = created.json()["id"]

    overwritten = product.client.put(
        f"/api/v1/queries/{query_id}", json={"name": "地区", "sql": "SELECT 1 AS one"}, headers=ALICE
    )
    assert overwritten.status_code == 200
    assert overwritten.json()["sql"] == "SELECT 1 AS one"

    duplicate = product.client.post(
        "/api/v1/queries", json={"name": "地区", "sql": "SELECT 1"}, headers=ALICE
    )
    assert duplicate.status_code == 409
    assert duplicate.json()["error"]["code"] == "NAME_TAKEN"

    assert product.client.delete(f"/api/v1/queries/{query_id}", headers=ALICE).status_code == 204
    assert product.client.get(f"/api/v1/queries/{query_id}", headers=ALICE).status_code == 404
    assert product.client.delete(f"/api/v1/queries/{query_id}", headers=ALICE).status_code == 404
    # newest first, every attempt audited: the delete that found nothing, the
    # delete, the save refused for a duplicate name, the overwrite, the create
    assert [(e["action"], e["result"]) for e in product.platform.audit.query()] == [
        ("sql.delete", "failure"),
        ("sql.delete", "success"),
        ("sql.save", "failure"),
        ("sql.save", "success"),
        ("sql.save", "success"),
    ]


def test_sql_is_generated_from_the_schema_the_user_can_read(product):
    model = ScriptedChatModel(
        replies=[
            AIMessage(content=f"```sql\n{CUSTOMER_COUNT_SQL}\n```\n按地区统计客户数。"),
        ]
    )
    product.models.append(model)
    response = product.client.post(
        "/api/v1/queries/generate",
        json={"instruction": "按地区统计客户数", "sql": "SELECT * FROM sales.customers"},
        headers=ALICE,
    )
    assert response.status_code == 200
    assert response.json() == {"sql": CUSTOMER_COUNT_SQL, "explanation": "按地区统计客户数。"}
    seen = " ".join(model.seen_contents[0])
    assert "按地区统计客户数" in seen
    assert "SELECT * FROM sales.customers" in seen
    assert "sales.customers" in seen and "region" in seen
    assert product.platform.store.list("queries") == []
    assert product.platform.store.list("history") == []


def test_generated_sql_must_be_a_query_the_user_may_run(product):
    product.models.append(ScriptedChatModel(replies=[AIMessage(content="DELETE FROM sales.orders")]))
    write = product.client.post(
        "/api/v1/queries/generate", json={"instruction": "删掉订单"}, headers=ALICE
    )
    assert write.status_code == 422
    assert write.json()["error"]["code"] == "INVALID_QUERY"

    product.models.append(
        ScriptedChatModel(replies=[AIMessage(content="SELECT * FROM finance.ledger")])
    )
    unknown = product.client.post(
        "/api/v1/queries/generate", json={"instruction": "看账本"}, headers=ALICE
    )
    assert unknown.status_code == 422
    assert unknown.json()["error"]["code"] == "UNKNOWN_TABLE"


# --- catalog page actions ---------------------------------------------------------


def test_the_catalog_page_offers_its_actions(product):
    listed = product.client.get("/api/v1/actions?page=catalog", headers=ALICE).json()
    assert [a["name"] for a in listed] == ["catalog.open_in_chat", "catalog.suggest_questions"]
    assert [a["mutates"] for a in listed] == [True, False]


def test_questions_are_suggested_for_a_table(product):
    model = ScriptedChatModel(replies=[AIMessage(content='["各地区客户数？", "最近下单的客户？"]')])
    product.models.append(model)
    response = product.client.post(
        "/api/v1/catalog/tables/sales.customers/questions", headers=ALICE
    )
    assert response.status_code == 200
    assert response.json() == {
        "table": "sales.customers",
        "questions": ["各地区客户数？", "最近下单的客户？"],
    }
    seen = " ".join(model.seen_contents[0])
    assert "sales.customers" in seen and "region" in seen


def test_questions_are_refused_for_a_table_the_user_cannot_read(product):
    forbidden = product.client.post(
        "/api/v1/catalog/tables/sales.customers/questions", headers={"X-User-Id": "dave"}
    )
    assert forbidden.status_code == 403
    missing = product.client.post("/api/v1/catalog/tables/sales.ghosts/questions", headers=ALICE)
    assert missing.status_code == 404


def test_opening_a_table_in_chat_without_an_agent_creates_a_genie_one_session(product):
    response = product.client.post(
        "/api/v1/catalog/tables/sales.customers/ask",
        json={"question": "各地区客户数？"},
        headers=ALICE,
    )
    assert response.status_code == 201
    body = response.json()
    assert body["question"] == "各地区客户数？"
    assert body["session"]["entry"] == "one"
    assert body["session"]["agent_id"] is None
    assert body["session"]["mode"] == "chat"
    assert body["session"]["message_count"] == 0

    sessions = product.client.get("/api/v1/chat/sessions", headers=ALICE).json()
    assert [s["id"] for s in sessions] == [body["session"]["id"]]


def test_opening_a_table_in_chat_with_an_agent_creates_that_agents_session(product):
    response = product.client.post(
        "/api/v1/catalog/tables/sales.customers/ask",
        json={"question": "各地区客户数？", "agent_id": "sales"},
        headers=ALICE,
    )
    assert response.status_code == 201
    body = response.json()
    assert body["session"]["entry"] == "agent"
    assert body["session"]["agent_id"] == "sales"


def test_a_chat_session_opened_from_the_catalog_can_be_undone(product):
    result = invoke(
        product.platform,
        "catalog.open_in_chat",
        {"table": "sales.customers", "question": "各地区客户数？"},
    )
    session_id = result.data["session"]["id"]
    assert product.platform.store.get("chats", session_id) is not None

    assert product.platform.revisions.restore(
        "chats", session_id, result.changes[0].tag, product.platform.store
    )
    assert product.platform.store.get("chats", session_id) is None


def test_opening_in_chat_checks_the_agent_and_the_user(product):
    unknown_agent = product.client.post(
        "/api/v1/catalog/tables/sales.customers/ask",
        json={"question": "q", "agent_id": "nope"},
        headers=ALICE,
    )
    assert unknown_agent.status_code == 404
    forbidden_agent = product.client.post(
        "/api/v1/catalog/tables/sales.orders/ask",
        json={"question": "q", "agent_id": "sales"},
        headers={"X-User-Id": "dave"},
    )
    assert forbidden_agent.status_code == 403
    no_agent = product.client.post(
        "/api/v1/catalog/tables/sales.customers/ask",
        json={"question": "q"},
        headers={"X-User-Id": "dave"},
    )
    assert no_agent.status_code == 403
    assert product.platform.store.list("chats") == []


# --- agent builder and governance page actions --------------------------------------

SKELETON = {
    "id": "support",
    "name": "",
    "description": "",
    "tables": [],
    "instructions": "",
    "knowledge_store": {"synonyms": {}, "joins": [], "sql_expressions": {}, "column_values": {}},
    "example_sql": [],
    "trusted_assets": [],
    "benchmarks": [],
}
COUNT = "SELECT COUNT(*) FROM sales.customers"
TRUSTED_ASSET = {
    "name": "top_n",
    "description": "前 n 个客户",
    "parameters": [{"name": "n", "type": "integer"}],
    "sql": "SELECT name FROM sales.customers ORDER BY id LIMIT :n",
}


@pytest.fixture
def workbench(env, tmp_path):
    """The real app over private copies of the agents directory and the policy file."""
    agents_dir = agents_dir_with_sales_only(tmp_path / "agents")
    users_file = tmp_path / "users.yaml"
    shutil.copy("config/users.yaml", users_file)
    services = replace(
        env.services, settings=replace(env.settings, agents_dir=agents_dir, users_file=users_file)
    )
    models: list[Any] = []
    app = create_app(
        services,
        model_factory=lambda _settings: models.pop(0),
        workspace_dir=env.workspace,
        web_dist=env.workspace / "no-dist",
        seed=False,
    )
    with TestClient(app) as client:
        yield SimpleNamespace(
            client=client,
            platform=app.state.platform,
            models=models,
            agents_dir=agents_dir,
            users_file=users_file,
        )


def undo_all(platform, result) -> None:
    """What Genie Code does when a step is undone."""
    for change in reversed(result.changes):
        assert platform.revisions.restore(
            change.kind, change.id, change.tag, platform.restorers.get(change.kind, platform.store)
        )


def filled_draft(platform) -> None:
    invoke(
        platform,
        "agent.update_definition",
        {
            "agent_id": "support",
            "changes": {"name": "客服分析", "description": "客户与工单", "tables": ["sales.customers"]},
        },
    )


def test_the_agent_builder_page_offers_its_actions(workbench):
    listed = workbench.client.get("/api/v1/actions?page=agents", headers=ALICE).json()
    assert [a["name"] for a in listed] == [
        "agent.add_benchmark",
        "agent.add_example",
        "agent.add_trusted_asset",
        "agent.delete",
        "agent.discard_draft",
        "agent.get_definition",
        "agent.remove_benchmark",
        "agent.remove_example",
        "agent.remove_trusted_asset",
        "agent.run_evaluation",
        "agent.save",
        "agent.set_knowledge",
        "agent.update_definition",
        "agent.validate",
    ]
    assert [a["name"] for a in listed if a["destructive"]] == [
        "agent.delete",
        "agent.discard_draft",
        "agent.remove_benchmark",
        "agent.remove_example",
        "agent.remove_trusted_asset",
    ]
    assert [a["name"] for a in listed if not a["mutates"]] == [
        "agent.get_definition",
        "agent.run_evaluation",
        "agent.validate",
    ]


def test_genie_code_fills_and_edits_the_definition_draft(workbench):
    platform = workbench.platform
    empty = invoke(platform, "agent.get_definition", {"agent_id": "support"}).data
    assert empty == {"agent_id": "support", "source": "new", "definition": SKELETON}

    filled = invoke(
        platform,
        "agent.update_definition",
        {
            "agent_id": "support",
            "changes": {
                "name": "客服分析",
                "description": "客户与工单",
                "tables": ["sales.customers"],
                "instructions": "按地区统计",
            },
        },
    )
    assert filled.data["definition"]["name"] == "客服分析"
    assert filled.data["definition"]["instructions"] == "按地区统计"
    assert filled.changes[0].kind == "drafts"

    # the page's own draft endpoint sees what Genie Code wrote
    draft = workbench.client.get("/api/v1/agent-definitions/support/draft", headers=ALICE).json()["draft"]
    assert draft["definition"] == filled.data["definition"]
    assert draft["owner"] == "alice"
    current = invoke(platform, "agent.get_definition", {"agent_id": "support"}).data
    assert current["source"] == "draft"
    assert current["definition"]["tables"] == ["sales.customers"]

    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "agent.update_definition", {"agent_id": "support", "changes": {"bogus": 1}})
    assert excinfo.value.status_code == 422
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "agent.update_definition", {"agent_id": "support", "changes": {}})
    assert excinfo.value.status_code == 422


def test_examples_assets_benchmarks_and_knowledge_are_added_and_removed(workbench):
    platform = workbench.platform
    filled_draft(platform)
    invoke(platform, "agent.add_example", {"agent_id": "support", "question": "客户数", "sql": COUNT})
    invoke(platform, "agent.add_trusted_asset", {"agent_id": "support", **TRUSTED_ASSET})
    invoke(
        platform, "agent.add_benchmark", {"agent_id": "support", "question": "客户总数", "expected_sql": COUNT}
    )
    invoke(
        platform,
        "agent.set_knowledge",
        {"agent_id": "support", "synonyms": {"华东": "sales.customers.region = 'east'"}, "joins": []},
    )
    # adding one that is already there replaces it
    invoke(
        platform, "agent.add_example", {"agent_id": "support", "question": "客户数", "sql": "SELECT COUNT(*) AS n FROM sales.customers"}
    )

    definition = invoke(platform, "agent.get_definition", {"agent_id": "support"}).data["definition"]
    assert definition["example_sql"] == [
        {"question": "客户数", "sql": "SELECT COUNT(*) AS n FROM sales.customers"}
    ]
    assert definition["trusted_assets"] == [{**TRUSTED_ASSET, "parameters": [{"name": "n", "type": "integer", "required": True}]}]
    assert definition["benchmarks"] == [{"question": "客户总数", "expected_sql": COUNT}]
    assert definition["knowledge_store"] == {
        "synonyms": {"华东": "sales.customers.region = 'east'"},
        "joins": [],
        "sql_expressions": {},
        "column_values": {},
    }

    invoke(platform, "agent.remove_example", {"agent_id": "support", "question": "客户数"})
    invoke(platform, "agent.remove_trusted_asset", {"agent_id": "support", "name": "top_n"})
    invoke(platform, "agent.remove_benchmark", {"agent_id": "support", "question": "客户总数"})
    definition = invoke(platform, "agent.get_definition", {"agent_id": "support"}).data["definition"]
    assert (definition["example_sql"], definition["trusted_assets"], definition["benchmarks"]) == ([], [], [])

    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "agent.remove_example", {"agent_id": "support", "question": "客户数"})
    assert excinfo.value.status_code == 404


def test_the_draft_is_validated_and_saved_as_the_definition(workbench):
    platform = workbench.platform
    unchecked = invoke(platform, "agent.validate", {"agent_id": "support"}).data
    assert unchecked["valid"] is False
    assert [e["loc"] for e in unchecked["errors"]] == [["name"], ["description"], ["tables"]]

    filled_draft(platform)
    checked = invoke(platform, "agent.validate", {"agent_id": "support"}).data
    assert checked == {"valid": True, "errors": []}

    saved = invoke(platform, "agent.save", {"agent_id": "support"})
    assert saved.data["created"] is True
    assert saved.data["agent"]["name"] == "客服分析"
    assert (workbench.agents_dir / "support" / "agent.yaml").exists()
    assert platform.registry.get("support").description == "客户与工单"
    assert workbench.client.get("/api/v1/agent-definitions/support/draft", headers=ALICE).json()["draft"] is None
    assert invoke(platform, "agent.get_definition", {"agent_id": "support"}).data["source"] == "saved"

    invoke(platform, "agent.update_definition", {"agent_id": "support", "changes": {"tables": ["sales.ghosts"]}})
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "agent.save", {"agent_id": "support"})
    assert excinfo.value.status_code == 422
    assert excinfo.value.code == "VALIDATION_ERROR"
    assert excinfo.value.details[0]["loc"] == ["tables", 0]
    assert platform.registry.get("support").tables == ["sales.customers"]
    assert workbench.client.get("/api/v1/agent-definitions/support/draft", headers=ALICE).json()["draft"]


def test_saving_a_definition_can_be_undone(workbench):
    platform = workbench.platform
    filled_draft(platform)
    created = invoke(platform, "agent.save", {"agent_id": "support"})
    assert [c.kind for c in created.changes] == ["agents", "drafts"]

    undo_all(platform, created)
    assert not (workbench.agents_dir / "support" / "agent.yaml").exists()
    assert [a.id for a in platform.registry.list()] == ["sales"]
    assert workbench.client.get("/api/v1/agent-definitions/support/draft", headers=ALICE).json()["draft"]

    invoke(platform, "agent.save", {"agent_id": "support"})
    invoke(platform, "agent.update_definition", {"agent_id": "support", "changes": {"description": "改过的描述"}})
    overwritten = invoke(platform, "agent.save", {"agent_id": "support"})
    assert overwritten.data["created"] is False
    assert platform.registry.get("support").description == "改过的描述"

    undo_all(platform, overwritten)
    assert platform.registry.get("support").description == "客户与工单"
    assert "改过的描述" not in (workbench.agents_dir / "support" / "agent.yaml").read_text(encoding="utf-8")


SUPPORT = {
    "id": "support",
    "name": "客服分析",
    "description": "客户与工单分析",
    "tables": ["sales.customers"],
    "instructions": "按地区统计",
}


def test_a_full_definition_can_be_saved_without_a_draft(workbench):
    platform = workbench.platform
    created = invoke(platform, "agent.save", {"agent_id": "support", "definition": SUPPORT})
    assert created.data["created"] is True
    assert created.data["agent"]["name"] == "客服分析"
    assert (workbench.agents_dir / "support" / "agent.yaml").exists()
    assert platform.registry.get("support").tables == ["sales.customers"]
    assert workbench.client.get("/api/v1/agent-definitions/support/draft", headers=ALICE).json()["draft"] is None
    entry = platform.audit.query()[0]
    assert (entry["action"], entry["result"], entry["resource"]) == (
        "agent.save",
        "success",
        {"type": "agent", "id": "support"},
    )

    overwritten = invoke(
        platform, "agent.save", {"agent_id": "support", "definition": {**SUPPORT, "description": "改过的描述"}}
    )
    assert overwritten.data["created"] is False
    assert platform.registry.get("support").description == "改过的描述"


def test_saving_a_full_definition_only_creates_or_only_updates_when_asked(workbench):
    platform = workbench.platform
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "agent.save", {"agent_id": "support", "definition": SUPPORT, "only": "update"})
    assert excinfo.value.status_code == 404
    assert platform.audit.query()[0]["resource"] == {"type": "agent", "id": "support"}

    invoke(platform, "agent.save", {"agent_id": "support", "definition": SUPPORT, "only": "create"})
    before = (workbench.agents_dir / "support" / "agent.yaml").read_text(encoding="utf-8")
    with pytest.raises(ApiError) as excinfo:
        invoke(
            platform,
            "agent.save",
            {"agent_id": "support", "definition": {**SUPPORT, "name": "另一个"}, "only": "create"},
        )
    assert excinfo.value.status_code == 409
    assert excinfo.value.code == "ID_TAKEN"
    assert (workbench.agents_dir / "support" / "agent.yaml").read_text(encoding="utf-8") == before
    assert platform.registry.get("support").name == "客服分析"


def test_an_invalid_full_definition_is_refused_and_nothing_is_written(workbench):
    platform = workbench.platform
    for definition, loc in (
        ({**SUPPORT, "tables": ["sales.ghosts"]}, ["tables", 0]),
        ({**SUPPORT, "id": "other"}, ["id"]),
        ({k: v for k, v in SUPPORT.items() if k != "name"}, ["name"]),
    ):
        with pytest.raises(ApiError) as excinfo:
            invoke(platform, "agent.save", {"agent_id": "support", "definition": definition})
        assert excinfo.value.status_code == 422, definition
        assert loc in [d["loc"] for d in excinfo.value.details], definition
    assert not (workbench.agents_dir / "support").exists()
    assert [a.id for a in platform.registry.list()] == ["sales"]


def test_an_agent_can_be_deleted_through_the_action(workbench):
    platform = workbench.platform
    invoke(platform, "agent.save", {"agent_id": "support", "definition": SUPPORT})
    deleted = invoke(platform, "agent.delete", {"agent_id": "support"})
    assert deleted.affected == [ResourceRef("agent", "support")]
    assert not (workbench.agents_dir / "support" / "agent.yaml").exists()
    assert [a.id for a in platform.registry.list()] == ["sales"]
    entry = platform.audit.query()[0]
    assert (entry["action"], entry["result"], entry["resource"]) == (
        "agent.delete",
        "success",
        {"type": "agent", "id": "support"},
    )

    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "agent.delete", {"agent_id": "support"})
    assert excinfo.value.status_code == 404
    assert platform.audit.query()[0]["resource"] == {"type": "agent", "id": "support"}


def test_deleting_an_agent_can_be_undone(workbench):
    platform = workbench.platform
    invoke(platform, "agent.save", {"agent_id": "support", "definition": SUPPORT})
    deleted = invoke(platform, "agent.delete", {"agent_id": "support"})
    undo_all(platform, deleted)
    assert (workbench.agents_dir / "support" / "agent.yaml").exists()
    assert platform.registry.get("support").name == "客服分析"


def test_a_draft_can_be_discarded_and_the_discard_undone(workbench):
    platform = workbench.platform
    filled_draft(platform)
    discarded = invoke(platform, "agent.discard_draft", {"agent_id": "support"})
    assert invoke(platform, "agent.get_definition", {"agent_id": "support"}).data["source"] == "new"
    assert discarded.data["definition"]["name"] == "客服分析"

    undo_all(platform, discarded)
    assert invoke(platform, "agent.get_definition", {"agent_id": "support"}).data["source"] == "draft"


def test_an_evaluation_can_be_started_from_the_builder_page(workbench):
    platform = workbench.platform
    filled_draft(platform)
    invoke(platform, "agent.add_benchmark", {"agent_id": "support", "question": "客户总数", "expected_sql": COUNT})
    invoke(platform, "agent.save", {"agent_id": "support"})
    workbench.models.append(ScriptedChatModel(replies=[run_sql_call(COUNT), AIMessage(content="完成")]))

    started = invoke(platform, "agent.run_evaluation", {"agent_id": "support"})
    assert started.data["evaluation"]["status"] == "running"
    assert started.changes == []

    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        listed = workbench.client.get("/api/v1/agent-definitions/support/evaluations", headers=ALICE).json()
        if listed["evaluations"] and listed["evaluations"][0]["status"] != "running":
            break
        time.sleep(0.05)
    assert listed["evaluations"][0]["accuracy"] == 1.0


def test_builder_actions_refuse_an_unsafe_id(workbench):
    for name, params in (
        ("agent.get_definition", {"agent_id": "../evil"}),
        ("agent.update_definition", {"agent_id": "../evil", "changes": {"name": "x"}}),
        ("agent.save", {"agent_id": "../evil"}),
    ):
        with pytest.raises(ApiError) as excinfo:
            invoke(workbench.platform, name, params)
        assert excinfo.value.status_code == 422
    assert not (workbench.agents_dir.parent / "evil").exists()


def test_the_governance_page_offers_its_actions(workbench):
    listed = workbench.client.get("/api/v1/actions?page=governance", headers=ALICE).json()
    assert [a["name"] for a in listed] == [
        "policy.add_column_mask",
        "policy.add_group",
        "policy.add_row_filter",
        "policy.add_user",
        "policy.grant_table",
        "policy.preview_effect",
        "policy.remove_column_mask",
        "policy.remove_group",
        "policy.remove_row_filter",
        "policy.remove_user",
        "policy.revoke_table",
        "policy.save",
        "policy.set_user_groups",
    ]
    assert [a["name"] for a in listed if a["destructive"]] == [
        "policy.remove_column_mask",
        "policy.remove_group",
        "policy.remove_row_filter",
        "policy.remove_user",
        "policy.revoke_table",
        "policy.save",
    ]
    assert [a["name"] for a in listed if not a["mutates"]] == ["policy.preview_effect"]


def test_a_users_groups_can_be_changed_and_the_change_undone(workbench):
    platform = workbench.platform
    sample = lambda headers: {
        row["region"]
        for row in workbench.client.get(
            "/api/v1/catalog/tables/sales.customers/sample", headers=headers
        ).json()["rows"]
    }
    assert sample({"X-User-Id": "bob"}) == {"east"}

    changed = invoke(platform, "policy.set_user_groups", {"user_id": "bob", "groups": ["sales_all"]})
    assert changed.data["policy"]["users"]["bob"] == {"groups": ["sales_all"]}
    assert sample({"X-User-Id": "bob"}) == {"east", "west", "north", "south"}
    assert [c.kind for c in changed.changes] == ["policy"]

    undo_all(platform, changed)
    assert sample({"X-User-Id": "bob"}) == {"east"}

    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "policy.set_user_groups", {"user_id": "bob", "groups": ["nope"]})
    assert excinfo.value.status_code == 422
    assert excinfo.value.details[0]["loc"] == ["users", "bob", "groups", 0]
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "policy.set_user_groups", {"user_id": "eve", "groups": []})
    assert excinfo.value.status_code == 404


def test_users_groups_tables_filters_and_masks_are_added_and_removed(workbench):
    platform = workbench.platform
    invoke(platform, "policy.add_group", {"group": "west_only"})
    invoke(platform, "policy.grant_table", {"group": "west_only", "table": "sales.customers"})
    invoke(platform, "policy.add_row_filter", {"group": "west_only", "table": "sales.customers", "sql": "region = 'west'"})
    invoke(
        platform,
        "policy.add_column_mask",
        {"group": "west_only", "table": "sales.customers", "column": "phone", "sql": "'***'"},
    )
    added = invoke(platform, "policy.add_user", {"user_id": "eve", "groups": ["west_only"]})
    assert added.data["policy"]["groups"]["west_only"] == {
        "tables": ["sales.customers"],
        "row_filters": [{"table": "sales.customers", "sql": "region = 'west'"}],
        "column_masks": [{"table": "sales.customers", "column": "phone", "sql": "'***'"}],
    }
    sample = workbench.client.get(
        "/api/v1/catalog/tables/sales.customers/sample", headers={"X-User-Id": "eve"}
    ).json()["rows"]
    assert {row["region"] for row in sample} == {"west"}
    assert {row["phone"] for row in sample} == {"***"}

    invoke(platform, "policy.revoke_table", {"group": "west_only", "table": "sales.customers"})
    assert workbench.client.get(
        "/api/v1/catalog/tables", headers={"X-User-Id": "eve"}
    ).json()["tables"] == []
    invoke(platform, "policy.grant_table", {"group": "west_only", "table": "sales.customers"})
    invoke(platform, "policy.remove_row_filter", {"group": "west_only", "table": "sales.customers", "sql": "region = 'west'"})
    invoke(platform, "policy.remove_column_mask", {"group": "west_only", "table": "sales.customers", "column": "phone"})
    invoke(platform, "policy.remove_user", {"user_id": "eve"})
    removed = invoke(platform, "policy.remove_group", {"group": "west_only"})
    assert "west_only" not in removed.data["policy"]["groups"]
    assert "eve" not in removed.data["policy"]["users"]


def test_deleting_a_group_removes_it_from_its_members(workbench):
    platform = workbench.platform
    before = invoke(platform, "policy.preview_effect", {"user_id": "carol", "table": "sales.customers"}).data
    assert before["row_filter"] == "(region = 'east') OR (tier = 'A')"

    removed = invoke(platform, "policy.remove_group", {"group": "sales_east"})
    policy = removed.data["policy"]
    assert "sales_east" not in policy["groups"]
    assert policy["users"]["bob"]["groups"] == []
    assert policy["users"]["carol"]["groups"] == ["vip"]
    assert policy["users"]["alice"]["groups"] == ["sales_all"]

    # permissions are worked out from the groups that are left
    carol = invoke(platform, "policy.preview_effect", {"user_id": "carol", "table": "sales.customers"}).data
    assert carol["row_filter"] == "(tier = 'A')"
    assert workbench.client.get("/api/v1/catalog/tables", headers={"X-User-Id": "bob"}).json()["tables"] == []

    # the document as it now stands passes a whole-document save, which still refuses an unknown group
    saved = invoke(platform, "policy.save", {"policy": policy})
    assert saved.data["policy"]["users"]["carol"]["groups"] == ["vip"]
    with pytest.raises(ApiError) as excinfo:
        invoke(platform, "policy.save", {"policy": {**policy, "users": {"eve": {"groups": ["sales_east"]}}}})
    assert excinfo.value.status_code == 422
    assert excinfo.value.details[0]["loc"] == ["users", "eve", "groups", 0]


def test_a_rejected_policy_change_leaves_the_policy_alone(workbench):
    platform = workbench.platform
    before = workbench.users_file.read_text(encoding="utf-8")
    for name, params, loc in (
        # vip already has a table and a row filter, so a rejected addition is the second
        ("policy.add_row_filter", {"group": "vip", "table": "sales.customers", "sql": "tier ="}, ["groups", "vip", "row_filters", 1, "sql"]),
        ("policy.add_row_filter", {"group": "vip", "table": "sales.ghosts", "sql": "1 = 1"}, ["groups", "vip", "row_filters", 1, "table"]),
        ("policy.grant_table", {"group": "vip", "table": "sales.ghosts"}, ["groups", "vip", "tables", 1]),
        ("policy.add_column_mask", {"group": "vip", "table": "sales.customers", "column": "email", "sql": "'x'"}, ["groups", "vip", "column_masks", 0, "column"]),
        ("policy.add_user", {"user_id": "eve", "groups": ["nope"]}, ["users", "eve", "groups", 0]),
        ("policy.add_group", {"group": "Bad Name"}, ["groups", "Bad Name"]),
    ):
        with pytest.raises(ApiError) as excinfo:
            invoke(platform, name, params)
        assert excinfo.value.status_code == 422, (name, params)
        assert excinfo.value.code == "VALIDATION_ERROR"
        assert loc in [d["loc"] for d in excinfo.value.details], (name, params)
        assert workbench.users_file.read_text(encoding="utf-8") == before

    for name, params in (
        ("policy.remove_group", {"group": "nope"}),
        ("policy.remove_user", {"user_id": "eve"}),
        ("policy.grant_table", {"group": "nope", "table": "sales.customers"}),
        ("policy.remove_row_filter", {"group": "vip", "table": "sales.customers", "sql": "tier = 'B'"}),
        ("policy.remove_column_mask", {"group": "vip", "table": "sales.customers", "column": "phone"}),
    ):
        with pytest.raises(ApiError) as excinfo:
            invoke(platform, name, params)
        assert excinfo.value.status_code == 404, (name, params)
    assert workbench.users_file.read_text(encoding="utf-8") == before


def test_the_whole_policy_can_be_saved_through_the_action(workbench):
    platform = workbench.platform
    before = workbench.users_file.read_text(encoding="utf-8")
    policy = workbench.client.get("/api/v1/policy", headers=ALICE).json()["policy"]
    policy["groups"]["x"] = {"tables": ["sales.ghosts"]}
    for params in ({"policy": policy}, {"policy": policy, "x": 1}, {"policy": []}):
        with pytest.raises(ApiError) as excinfo:
            invoke(platform, "policy.save", params)
        assert excinfo.value.status_code == 422, params
        assert excinfo.value.code == "VALIDATION_ERROR", params
        refused = platform.audit.query()[0]
        assert (refused["action"], refused["result"], refused["resource"]) == (
            "policy.save",
            "failure",
            {"type": "policy", "id": None},
        )
    assert workbench.users_file.read_text(encoding="utf-8") == before

    policy["groups"]["x"] = {"tables": ["sales.customers"], "row_filters": [], "column_masks": []}
    saved = invoke(platform, "policy.save", {"policy": policy, "demo": True, "notice": "演示"})
    assert saved.data["policy"]["groups"]["x"]["tables"] == ["sales.customers"]
    assert "x:" in workbench.users_file.read_text(encoding="utf-8")
    entry = platform.audit.query()[0]
    assert (entry["action"], entry["result"], entry["resource"]) == (
        "policy.save",
        "success",
        {"type": "policy", "id": None},
    )

    undo_all(platform, saved)
    assert "x:" not in workbench.users_file.read_text(encoding="utf-8")


def test_the_effect_of_the_policy_can_be_previewed(workbench):
    preview = invoke(
        workbench.platform, "policy.preview_effect", {"user_id": "bob", "table": "sales.customers"}
    ).data
    assert preview["allowed"] is True
    assert preview["row_filter"] == "(region = 'east')"
    assert preview["masked_columns"] == {"phone": "'***'"}
    assert "changes" not in preview  # previewing reads the policy, it does not change it

    dave = invoke(workbench.platform, "policy.preview_effect", {"user_id": "dave", "table": "sales.customers"}).data
    assert dave["allowed"] is False
    for params in ({"user_id": "eve", "table": "sales.customers"}, {"user_id": "bob", "table": "sales.ghosts"}):
        with pytest.raises(ApiError) as excinfo:
            invoke(workbench.platform, "policy.preview_effect", params)
        assert excinfo.value.status_code == 404
