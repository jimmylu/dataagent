from __future__ import annotations

import json
from datetime import UTC, datetime
from types import SimpleNamespace

import pytest

from genie.actions import ActionContext
from genie.policy.identity import GENIE_CODE, USER, Actor
from genie.workspace import AuditLog, ResourceRef

ALICE = Actor("alice")
GENIE = Actor("alice", GENIE_CODE)


def clock():
    start = datetime(2026, 1, 15, 10, 0, tzinfo=UTC)
    step = iter(range(1000))
    return lambda: start.replace(second=next(step))


def test_record_returns_the_entry_and_appends_it_to_a_month_file(tmp_path):
    log = AuditLog(tmp_path, now=clock())
    entry = log.record(
        ALICE, "dashboard.create", ResourceRef("dashboard", "d1"), "success", "新建仪表盘"
    )
    assert entry == {
        "id": entry["id"],
        "ts": "2026-01-15T10:00:00.000000Z",
        "actor": {"kind": "user", "user_id": "alice"},
        "action": "dashboard.create",
        "resource": {"type": "dashboard", "id": "d1"},
        "result": "success",
        "summary": "新建仪表盘",
    }
    lines = (tmp_path / "audit" / "2026-01.jsonl").read_text(encoding="utf-8").splitlines()
    assert [json.loads(line) for line in lines] == [entry]


def test_query_returns_entries_newest_first(tmp_path):
    log = AuditLog(tmp_path, now=clock())
    for i in range(3):
        log.record(ALICE, f"a{i}", None, "success")
    assert [e["action"] for e in log.query()] == ["a2", "a1", "a0"]


def test_query_filters_by_actor_kind_and_user(tmp_path):
    log = AuditLog(tmp_path, now=clock())
    log.record(ALICE, "by-alice", None, "success")
    log.record(GENIE, "by-genie", None, "success")
    log.record(Actor("bob"), "by-bob", None, "success")
    assert [e["action"] for e in log.query(actor_kind=USER)] == ["by-bob", "by-alice"]
    assert [e["action"] for e in log.query(actor_kind=GENIE_CODE)] == ["by-genie"]
    assert [e["action"] for e in log.query(user_id="alice")] == ["by-genie", "by-alice"]


def test_query_filters_by_resource_type_and_result(tmp_path):
    log = AuditLog(tmp_path, now=clock())
    log.record(ALICE, "dash", ResourceRef("dashboard", "d1"), "success")
    log.record(ALICE, "dash-fail", ResourceRef("dashboard", "d2"), "failure")
    log.record(ALICE, "query", ResourceRef("query", "q1"), "success")
    assert [e["action"] for e in log.query(resource_type="dashboard")] == ["dash-fail", "dash"]
    assert [e["action"] for e in log.query(result="failure")] == ["dash-fail"]
    assert [e["action"] for e in log.query(resource_type="dashboard", result="success")] == ["dash"]
    assert log.query(resource_type="agent") == []


def test_query_applies_the_limit_after_filtering(tmp_path):
    log = AuditLog(tmp_path, now=clock())
    for i in range(5):
        log.record(ALICE, f"a{i}", ResourceRef("dashboard", "d1"), "success")
        log.record(ALICE, f"b{i}", ResourceRef("query", "q1"), "success")
    assert [e["action"] for e in log.query(resource_type="query", limit=2)] == ["b4", "b3"]
    assert len(log.query(limit=0)) == 0


def test_entries_survive_a_new_instance(tmp_path):
    AuditLog(tmp_path).record(ALICE, "a", None, "success")
    assert [e["action"] for e in AuditLog(tmp_path).query()] == ["a"]


def test_unknown_result_is_rejected_and_nothing_is_written(tmp_path):
    log = AuditLog(tmp_path)
    with pytest.raises(ValueError):
        log.record(ALICE, "a", None, "ok")
    assert log.query() == []


def test_unknown_actor_kind_is_rejected(tmp_path):
    log = AuditLog(tmp_path)
    with pytest.raises(ValueError):
        log.record(Actor("alice", "robot"), "a", None, "success")
    assert log.query() == []


def test_an_entry_is_stored_in_the_month_it_happened(tmp_path):
    log = AuditLog(tmp_path, now=clock())
    log.record(ALICE, "old", None, "success", ts=datetime(2025, 12, 31, 23, 59, tzinfo=UTC))
    log.record(ALICE, "new", None, "success")
    assert (tmp_path / "audit" / "2025-12.jsonl").exists()
    assert [e["action"] for e in log.query()] == ["new", "old"]
    assert [e["action"] for e in log.query(until=datetime(2026, 1, 1, tzinfo=UTC))] == ["old"]


def test_a_truncated_line_does_not_break_the_query(tmp_path):
    log = AuditLog(tmp_path, now=clock())
    log.record(ALICE, "good", None, "success")
    with (tmp_path / "audit" / "2026-01.jsonl").open("a", encoding="utf-8") as handle:
        handle.write('{"id": "x", "ts": "2026-01-15T10:0')
    assert [e["action"] for e in log.query()] == ["good"]


def test_ids_are_unique(tmp_path):
    log = AuditLog(tmp_path, now=clock())
    ids = {log.record(ALICE, "a", None, "success")["id"] for _ in range(50)}
    assert len(ids) == 50


def test_action_and_summary_are_required_to_be_strings(tmp_path):
    log = AuditLog(tmp_path)
    with pytest.raises(ValueError):
        log.record(ALICE, "", None, "success")
    with pytest.raises(TypeError):
        log.record(ALICE, "a", None, "success", summary=object())  # type: ignore[arg-type]
    assert log.query() == []


# --- the audit API ---------------------------------------------------------------

from fastapi.testclient import TestClient

from genie.api.app import create_app

HEADERS = {"X-User-Id": "alice"}


@pytest.fixture
def api(env):
    app = create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", seed=False)
    with TestClient(app) as client:
        yield SimpleNamespace(client=client, platform=app.state.platform, build=lambda: create_app(
            env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist",
            seed=False,
        ))


def audit(api, **params):
    response = api.client.get("/api/v1/audit", params=params, headers=HEADERS)
    assert response.status_code == 200, response.text
    return response.json()["entries"]


def test_the_audit_api_lists_entries_newest_first(api):
    first = api.client.post("/api/v1/dashboards", json={"title": "一"}, headers=HEADERS)
    second = api.client.post("/api/v1/dashboards", json={"title": "二"}, headers={"X-User-Id": "bob"})
    rejected = api.client.post("/api/v1/dashboards", json={"title": ""}, headers=HEADERS)
    assert rejected.status_code == 422

    entries = audit(api)
    assert [e["action"] for e in entries] == ["dashboard.create", "dashboard.create", "dashboard.create"]
    assert [e["result"] for e in entries] == ["failure", "success", "success"]
    assert [e["actor"]["user_id"] for e in entries] == ["alice", "bob", "alice"]
    assert entries[1]["resource"] == {"type": "dashboard", "id": second.json()["id"]}
    assert entries[2]["resource"] == {"type": "dashboard", "id": first.json()["id"]}
    assert set(entries[0]) == {"id", "ts", "actor", "action", "resource", "result", "summary"}
    assert api.client.get("/api/v1/audit").status_code == 401


def test_the_audit_api_filters_by_actor_resource_and_result(api):
    api.platform.actions.invoke(
        "dashboard.create",
        {"title": "由 Genie Code 新建"},
        ActionContext(platform=api.platform, actor=Actor("alice", GENIE_CODE)),
    )
    api.client.post("/api/v1/dashboards", json={"title": "人工"}, headers=HEADERS)
    api.client.post("/api/v1/dashboards", json={"title": ""}, headers={"X-User-Id": "bob"})
    api.client.post("/api/v1/queries", json={"name": "q", "sql": "SELECT 1"}, headers=HEADERS)

    assert [e["summary"] for e in audit(api, actor_kind=GENIE_CODE)] == ["新建仪表盘 由 Genie Code 新建"]
    assert [e["summary"] for e in audit(api, actor_kind=USER)] == [
        "保存查询 q",
        "invalid parameters for dashboard.create",
        "新建仪表盘 人工",
    ]
    assert [e["summary"] for e in audit(api, user_id="bob")] == ["invalid parameters for dashboard.create"]
    assert [e["summary"] for e in audit(api, resource_type="query")] == ["保存查询 q"]
    assert [e["summary"] for e in audit(api, result="failure")] == ["invalid parameters for dashboard.create"]
    # a refused action names no resource, so it is not a dashboard entry
    assert [e["summary"] for e in audit(api, actor_kind=USER, resource_type="dashboard")] == [
        "新建仪表盘 人工"
    ]
    assert audit(api, resource_type="agent") == []


def test_the_audit_api_applies_the_limit_and_validates_its_filters(api):
    for i in range(3):
        api.client.post("/api/v1/dashboards", json={"title": f"看板{i}"}, headers=HEADERS)
    assert [e["summary"] for e in audit(api, limit=2)] == ["新建仪表盘 看板2", "新建仪表盘 看板1"]

    for params in ({"actor_kind": "robot"}, {"result": "maybe"}, {"limit": 0}, {"limit": 501}):
        response = api.client.get("/api/v1/audit", params=params, headers=HEADERS)
        assert response.status_code == 422, params
        assert response.json()["error"]["code"] == "VALIDATION_ERROR"


def test_audit_entries_survive_a_restart(api):
    api.client.post("/api/v1/dashboards", json={"title": "重启前"}, headers=HEADERS)
    with TestClient(api.build()) as restarted:
        entries = restarted.get("/api/v1/audit", headers=HEADERS).json()["entries"]
    assert [e["summary"] for e in entries] == ["新建仪表盘 重启前"]
