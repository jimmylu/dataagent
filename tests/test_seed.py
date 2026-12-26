from __future__ import annotations

from datetime import date
from types import SimpleNamespace

import duckdb
import pytest
from fastapi.testclient import TestClient

from genie import cli
from genie.api.app import create_app
from genie.api.queries import check_query
from genie.backends.seed import AS_OF_ENV, DEMO_AS_OF, seed_demo_db
from genie.dashboards.model import REQUIRED_MAPPING, parameter_names
from genie.policy.identity import Actor
from genie.workspace.seed import SAMPLE_DASHBOARD_ID, SAMPLE_QUERIES, seed_workspace

ALICE = {"X-User-Id": "alice"}
BOB = {"X-User-Id": "bob"}
DAVE = {"X-User-Id": "dave"}
DASHBOARDS = "/api/v1/dashboards"
QUERIES = "/api/v1/queries"


def start(env, seed=True):
    return create_app(
        env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", seed=seed
    )


@pytest.fixture
def started(env):
    app = start(env)
    with TestClient(app) as c:
        yield SimpleNamespace(c=c, platform=app.state.platform, env=env)


def sample(started):
    response = started.c.get(f"{DASHBOARDS}/{SAMPLE_DASHBOARD_ID}", headers=ALICE)
    assert response.status_code == 200
    return response.json()


# --- first start -------------------------------------------------------------------


def test_first_start_offers_a_sample_dashboard_and_sample_queries(started):
    listed = started.c.get(DASHBOARDS, headers=ALICE).json()["dashboards"]
    assert [item["id"] for item in listed] == [SAMPLE_DASHBOARD_ID]
    assert listed[0]["title"] == "销售总览"
    assert listed[0]["widget_count"] >= 4

    queries = started.c.get(QUERIES, headers=ALICE).json()["queries"]
    assert len(queries) >= 2
    assert all(query["sql"] for query in queries)
    assert len({query["name"] for query in queries}) == len(queries)


def test_sample_queries_are_read_only_for_everyone(started):
    queries = started.c.get(QUERIES, headers=ALICE).json()["queries"]
    sample = queries[0]
    assert sample["owner"] == "system"

    for headers in (ALICE, BOB):
        assert started.c.get(f"{QUERIES}/{sample['id']}", headers=headers).status_code == 200
        overwritten = started.c.put(
            f"{QUERIES}/{sample['id']}", json={"name": sample["name"], "sql": "SELECT 1"}, headers=headers
        )
        assert overwritten.status_code == 403
        assert overwritten.json()["error"]["code"] == "FORBIDDEN"
        assert started.c.delete(f"{QUERIES}/{sample['id']}", headers=headers).status_code == 403

    assert started.c.get(f"{QUERIES}/{sample['id']}", headers=ALICE).json()["sql"] == sample["sql"]


def test_the_sample_dashboard_shows_data_to_a_viewer(started):
    body = started.c.post(f"{DASHBOARDS}/{SAMPLE_DASHBOARD_ID}/data", json={}, headers=ALICE).json()
    assert body["widgets"]
    assert all(widget["status"] == "ok" for widget in body["widgets"]), body["widgets"]
    assert all(widget["rows"] for widget in body["widgets"])


def test_the_sample_dashboard_shows_each_viewer_their_own_rows(started):
    alice = started.c.post(f"{DASHBOARDS}/{SAMPLE_DASHBOARD_ID}/data", json={}, headers=ALICE).json()
    bob = started.c.post(f"{DASHBOARDS}/{SAMPLE_DASHBOARD_ID}/data", json={}, headers=BOB).json()
    dave = started.c.post(f"{DASHBOARDS}/{SAMPLE_DASHBOARD_ID}/data", json={}, headers=DAVE).json()

    assert all(widget["status"] == "ok" for widget in bob["widgets"])
    by_title = {widget["id"]: widget for widget in alice["widgets"]}
    bob_by_title = {widget["id"]: widget for widget in bob["widgets"]}
    assert bob_by_title["customers"]["rows"][0]["n"] < by_title["customers"]["rows"][0]["n"]
    assert all(widget["status"] == "error" for widget in dave["widgets"])
    assert {widget["error"]["code"] for widget in dave["widgets"]} == {"FORBIDDEN"}


def test_the_sample_dashboard_can_be_filtered(started):
    unfiltered = started.c.post(f"{DASHBOARDS}/{SAMPLE_DASHBOARD_ID}/data", json={}, headers=ALICE).json()
    east = started.c.post(
        f"{DASHBOARDS}/{SAMPLE_DASHBOARD_ID}/data", json={"filters": {"region": "east"}}, headers=ALICE
    ).json()
    assert east["filters"] == {"region": "east"}
    assert all(widget["status"] == "ok" for widget in east["widgets"])
    by_id = {widget["id"]: widget for widget in unfiltered["widgets"]}
    east_by_id = {widget["id"]: widget for widget in east["widgets"]}
    assert east_by_id["orders"]["rows"][0]["n"] < by_id["orders"]["rows"][0]["n"]
    assert east_by_id["customers"]["rows"][0]["n"] < by_id["customers"]["rows"][0]["n"]
    # The breakdown by region and the monthly trend do not use the filter.
    assert east_by_id["by-region"]["rows"] == by_id["by-region"]["rows"]
    assert east_by_id["monthly"]["rows"] == by_id["monthly"]["rows"]


def test_the_sample_queries_run(started):
    queries = started.c.get(QUERIES, headers=ALICE).json()["queries"]
    for query in queries:
        response = started.c.post(f"{QUERIES}/execute", json={"sql": query["sql"]}, headers=ALICE)
        assert response.status_code == 200, (query["name"], response.text)
        assert response.json()["row_count"] > 0


@pytest.mark.parametrize(
    "anchor",
    [DEMO_AS_OF, date(2020, 1, 1), None],
    ids=["pinned", "past-anchor", "unpinned"],
)
def test_the_recent_orders_sample_is_relative_to_the_data_end(tmp_path, monkeypatch, anchor):
    if anchor is None:
        monkeypatch.delenv(AS_OF_ENV, raising=False)
    db_path = tmp_path / "demo.duckdb"
    seed_demo_db(db_path, today=anchor)
    sql = next(sql for query_id, _, sql in SAMPLE_QUERIES if query_id == "sample-recent-orders")
    con = duckdb.connect(str(db_path), read_only=True)
    try:
        rows = con.execute(sql).fetchall()
    finally:
        con.close()
    assert rows


def test_the_samples_pass_the_rules_the_editor_enforces(started):
    platform = started.platform
    actor = Actor("alice")
    dashboard = sample(started)
    filters = {definition["name"] for definition in dashboard["filters"]}
    for widget in dashboard["widgets"]:
        check_query(platform, actor, widget["sql"], 1000)
        assert parameter_names(widget["sql"]) <= filters, widget["title"]
        for field in REQUIRED_MAPPING[widget["type"]]:
            assert widget["mapping"].get(field), widget["title"]


# --- not first start ---------------------------------------------------------------


def test_seeding_again_changes_nothing(started):
    before = started.c.get(DASHBOARDS, headers=ALICE).json()
    queries_before = started.c.get(QUERIES, headers=ALICE).json()
    assert seed_workspace(started.platform) is False
    assert started.c.get(DASHBOARDS, headers=ALICE).json() == before
    assert started.c.get(QUERIES, headers=ALICE).json() == queries_before


def test_a_workspace_already_in_use_is_not_seeded(env):
    app = start(env, seed=False)
    with TestClient(app) as c:
        created = c.post(DASHBOARDS, json={"title": "我自己的"}, headers=ALICE)
        assert created.status_code == 201
        assert seed_workspace(app.state.platform) is False
        listed = c.get(DASHBOARDS, headers=ALICE).json()["dashboards"]
        assert [item["title"] for item in listed] == ["我自己的"]
        assert c.get(QUERIES, headers=ALICE).json()["queries"] == []
    assert (env.workspace / ".seeded").exists()


def test_a_deleted_sample_does_not_come_back(started):
    deleted = started.c.delete(f"{DASHBOARDS}/{SAMPLE_DASHBOARD_ID}", headers=ALICE)
    assert deleted.status_code == 204
    assert seed_workspace(started.platform) is False
    assert started.c.get(DASHBOARDS, headers=ALICE).json()["dashboards"] == []


def test_seeding_reports_that_it_wrote_the_samples(env):
    app = start(env, seed=False)
    assert not (env.workspace / ".seeded").exists()
    assert seed_workspace(app.state.platform) is True
    assert (env.workspace / ".seeded").exists()


# --- creating the app is what seeds ------------------------------------------------


def test_creating_the_app_writes_the_samples_on_first_start(env):
    with TestClient(start(env)) as c:
        listed = c.get(DASHBOARDS, headers=ALICE).json()["dashboards"]
        assert [item["id"] for item in listed] == [SAMPLE_DASHBOARD_ID]
        assert c.get(QUERIES, headers=ALICE).json()["queries"]
    assert (env.workspace / ".seeded").exists()


def test_creating_the_app_again_does_not_bring_back_a_deleted_sample(env):
    with TestClient(start(env)) as c:
        deleted = c.delete(f"{DASHBOARDS}/{SAMPLE_DASHBOARD_ID}", headers=ALICE)
        assert deleted.status_code == 204
    with TestClient(start(env)) as c:
        assert c.get(DASHBOARDS, headers=ALICE).json()["dashboards"] == []


def test_creating_the_app_with_seeding_off_writes_nothing(env):
    with TestClient(start(env, seed=False)) as c:
        assert c.get(DASHBOARDS, headers=ALICE).json()["dashboards"] == []
        assert c.get(QUERIES, headers=ALICE).json()["queries"] == []
    assert not (env.workspace / ".seeded").exists()


def test_serve_hands_over_an_app_without_seeding_the_workspace_itself(env, monkeypatch):
    app = start(env, seed=False)
    monkeypatch.setattr("genie.api.app.create_app", lambda services: app)
    monkeypatch.setattr("genie.cli._services", lambda: env.services)
    served = []
    monkeypatch.setattr(cli.uvicorn, "run", lambda application, **kwargs: served.append(application))

    cli.serve()

    assert served == [app]
    with TestClient(app) as c:
        assert c.get(DASHBOARDS, headers=ALICE).json()["dashboards"] == []
    assert not (env.workspace / ".seeded").exists()
