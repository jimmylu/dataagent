from __future__ import annotations

import threading
import time
from dataclasses import replace
from types import SimpleNamespace

import pytest
from fastapi.testclient import TestClient

from genie.api.app import create_app
from genie.policy.store import PolicyStore

ALICE = {"X-User-Id": "alice"}
BOB = {"X-User-Id": "bob"}
DAVE = {"X-User-Id": "dave"}
ERIN = {"X-User-Id": "erin"}
DASHBOARDS = "/api/v1/dashboards"
BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1 ORDER BY 1"
COUNT_CUSTOMERS = "SELECT COUNT(*) AS n FROM sales.customers"
BY_REGION_FILTERED = (
    "SELECT region, COUNT(*) AS n FROM sales.customers WHERE region = $region GROUP BY 1 ORDER BY 1"
)


@pytest.fixture
def dash(env):
    app = create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", seed=False)
    with TestClient(app) as c:
        yield SimpleNamespace(c=c, platform=app.state.platform, env=env)


class SlowBackend:
    """The real backend with a pause in every statement, to see whether work overlaps."""

    def __init__(self, backend, delay: float = 0.2) -> None:
        self.backend = backend
        self.delay = delay
        self.guard = threading.Lock()
        self.active = 0
        self.peak = 0

    def execute(self, sql):
        with self.guard:
            self.active += 1
            self.peak = max(self.peak, self.active)
        try:
            time.sleep(self.delay)
            return self.backend.execute(sql)
        finally:
            with self.guard:
                self.active -= 1


class PickyBackend:
    """The real backend, except for statements that mention a marker."""

    def __init__(self, backend, marker: str, error: BaseException) -> None:
        self.backend = backend
        self.marker = marker
        self.error = error

    def execute(self, sql):
        if self.marker in sql:
            raise self.error
        return self.backend.execute(sql)


class RecordingBackend:
    """The real backend, keeping the statements that reach it."""

    def __init__(self, backend) -> None:
        self.backend = backend
        self.statements: list[str] = []

    def execute(self, sql):
        self.statements.append(sql)
        return self.backend.execute(sql)


def create(c, title="销售总览", headers=ALICE):
    response = c.post(DASHBOARDS, json={"title": title}, headers=headers)
    assert response.status_code == 201, response.text
    return response.json()


def add(c, dashboard_id, headers=ALICE, **widget):
    response = c.post(f"{DASHBOARDS}/{dashboard_id}/widgets", json=widget, headers=headers)
    assert response.status_code == 201, response.text
    return response.json()["widget"]


def bar(title="各区客户数", sql=BY_REGION, **overrides):
    return {"title": title, "type": "bar", "sql": sql, "mapping": {"x": "region", "y": "n"}, **overrides}


def data(c, dashboard_id, headers=ALICE, filters=None):
    response = c.post(f"{DASHBOARDS}/{dashboard_id}/data", json={"filters": filters or {}}, headers=headers)
    assert response.status_code == 200, response.text
    return response.json()


def widget_data(c, dashboard_id, widget_id, headers=ALICE, filters=None):
    return c.post(
        f"{DASHBOARDS}/{dashboard_id}/widgets/{widget_id}/data",
        json={"filters": filters or {}},
        headers=headers,
    )


def error_of(response):
    return response.json()["error"]


# --- dashboards --------------------------------------------------------------------


def test_a_new_dashboard_starts_empty_and_opens(dash):
    created = create(dash.c, "销售总览")
    assert created["title"] == "销售总览"
    assert created["owner"] == "alice"
    assert created["widgets"] == []
    assert created["filters"] == []
    assert created["id"] and created["created_at"] and created["updated_at"]
    opened = dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE)
    assert opened.status_code == 200
    assert opened.json() == created


def test_dashboards_are_listed_with_name_widget_count_and_update_time(dash):
    first = create(dash.c, "第一个")
    second = create(dash.c, "第二个")
    add(dash.c, second["id"], **bar())

    listed = dash.c.get(DASHBOARDS, headers=BOB).json()["dashboards"]
    assert [item["id"] for item in listed] == [second["id"], first["id"]]
    assert listed[0]["title"] == "第二个"
    assert listed[0]["widget_count"] == 1
    assert listed[0]["updated_at"]
    assert listed[1]["widget_count"] == 0


def test_a_dashboard_can_be_renamed(dash):
    created = create(dash.c, "旧名字")
    renamed = dash.c.patch(f"{DASHBOARDS}/{created['id']}", json={"title": "新名字"}, headers=ALICE)
    assert renamed.status_code == 200
    assert renamed.json()["title"] == "新名字"
    assert dash.c.get(DASHBOARDS, headers=ALICE).json()["dashboards"][0]["title"] == "新名字"

    empty = dash.c.patch(f"{DASHBOARDS}/{created['id']}", json={"title": ""}, headers=ALICE)
    assert empty.status_code == 422
    assert error_of(empty)["code"] == "INVALID_PARAMS"


def test_a_dashboard_can_be_deleted(dash):
    created = create(dash.c)
    assert dash.c.delete(f"{DASHBOARDS}/{created['id']}", headers=ALICE).status_code == 204
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).status_code == 404
    assert dash.c.delete(f"{DASHBOARDS}/{created['id']}", headers=ALICE).status_code == 404
    assert dash.c.get(DASHBOARDS, headers=ALICE).json()["dashboards"] == []


def test_unknown_dashboards_are_not_found(dash):
    paths = [
        ("get", ""),
        ("patch", ""),
        ("delete", ""),
        ("post", "/widgets"),
        ("put", "/layout"),
        ("put", "/filters"),
        ("post", "/undo"),
        ("get", "/revisions"),
        ("post", "/data"),
        ("post", "/widgets/w1/data"),
    ]
    for method, suffix in paths:
        url = f"{DASHBOARDS}/nope{suffix}"
        body = {"json": {}} if method in ("post", "put", "patch") else {}
        response = getattr(dash.c, method)(url, headers=ALICE, **body)
        assert response.status_code == 404, (method, suffix)
        assert error_of(response)["code"] == "NOT_FOUND"
    assert dash.c.delete(f"{DASHBOARDS}/nope/widgets/w1", headers=ALICE).status_code == 404
    assert dash.c.put(f"{DASHBOARDS}/nope/widgets/w1", json={"title": "x"}, headers=ALICE).status_code == 404


def test_dashboards_need_a_known_identity(dash):
    created = create(dash.c)
    missing = dash.c.get(DASHBOARDS)
    assert missing.status_code == 401
    assert error_of(missing)["code"] == "MISSING_IDENTITY"
    unknown = dash.c.post(f"{DASHBOARDS}/{created['id']}/data", json={}, headers={"X-User-Id": "mallory"})
    assert unknown.status_code == 401
    assert error_of(unknown)["code"] == "UNKNOWN_USER"


# --- widgets -----------------------------------------------------------------------


def test_a_widget_is_added_with_title_query_type_mapping_and_layout(dash):
    created = create(dash.c)
    widget = add(dash.c, created["id"], **bar())
    assert widget["id"]
    assert widget["title"] == "各区客户数"
    assert widget["type"] == "bar"
    assert widget["sql"] == BY_REGION
    assert widget["mapping"] == {"x": "region", "y": "n"}
    assert widget["layout"] == {"x": 0, "y": 0, "w": 6, "h": 4}

    second = add(dash.c, created["id"], **bar(title="第二个"))
    assert second["layout"] == {"x": 0, "y": 4, "w": 6, "h": 4}
    opened = dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json()
    assert [w["id"] for w in opened["widgets"]] == [widget["id"], second["id"]]


def test_a_widget_keeps_the_layout_it_was_given(dash):
    created = create(dash.c)
    widget = add(dash.c, created["id"], **bar(layout={"x": 6, "y": 2, "w": 6, "h": 3}))
    assert widget["layout"] == {"x": 6, "y": 2, "w": 6, "h": 3}


def test_a_widget_can_be_modified_and_removed(dash):
    created = create(dash.c)
    widget = add(dash.c, created["id"], **bar())
    path = f"{DASHBOARDS}/{created['id']}/widgets/{widget['id']}"

    renamed = dash.c.put(path, json={"title": "新标题"}, headers=ALICE)
    assert renamed.status_code == 200
    assert renamed.json()["widget"]["title"] == "新标题"
    assert renamed.json()["widget"]["sql"] == BY_REGION
    assert len(renamed.json()["dashboard"]["widgets"]) == 1

    retyped = dash.c.put(
        path, json={"type": "line", "mapping": {"x": "region", "y": ["n"]}}, headers=ALICE
    )
    assert retyped.status_code == 200
    assert retyped.json()["widget"]["type"] == "line"
    assert retyped.json()["widget"]["mapping"] == {"x": "region", "y": ["n"]}

    assert dash.c.put(path, json={}, headers=ALICE).status_code == 422
    assert dash.c.put(f"{DASHBOARDS}/{created['id']}/widgets/nope", json={"title": "x"}, headers=ALICE).status_code == 404

    assert dash.c.delete(path, headers=ALICE).status_code == 204
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json()["widgets"] == []
    assert dash.c.delete(path, headers=ALICE).status_code == 404


def test_a_widget_needs_a_title_a_known_type_and_sql(dash):
    created = create(dash.c)
    for widget in ({"type": "bar", "sql": BY_REGION}, {"title": "x", "sql": BY_REGION}, {"title": "x", "type": "bar"}):
        response = dash.c.post(f"{DASHBOARDS}/{created['id']}/widgets", json=widget, headers=ALICE)
        assert response.status_code == 422, widget
        assert error_of(response)["code"] == "INVALID_PARAMS"
    unknown_type = dash.c.post(
        f"{DASHBOARDS}/{created['id']}/widgets", json=bar(type="donut"), headers=ALICE
    )
    assert unknown_type.status_code == 422
    assert error_of(unknown_type)["code"] == "INVALID_PARAMS"
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json()["widgets"] == []


def test_a_chart_widget_without_its_required_mapping_is_rejected(dash):
    created = create(dash.c)
    cases = [
        ("bar", {"x": "region"}, ["y"]),
        ("bar", {}, ["x", "y"]),
        ("line", {"y": "n"}, ["x"]),
        ("area", {"x": "region"}, ["y"]),
        ("pie", {"value": "n"}, ["category"]),
        ("metric", {}, ["value"]),
    ]
    for kind, mapping, missing in cases:
        response = dash.c.post(
            f"{DASHBOARDS}/{created['id']}/widgets",
            json={"title": "x", "type": kind, "sql": BY_REGION, "mapping": mapping},
            headers=ALICE,
        )
        assert response.status_code == 422, (kind, mapping)
        assert error_of(response)["code"] == "INVALID_MAPPING"
        assert error_of(response)["details"] == {"missing": missing}
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json()["widgets"] == []

    # A table needs no mapping, and a metric may map more than the one field it requires.
    add(dash.c, created["id"], title="表格", type="table", sql=BY_REGION)
    add(dash.c, created["id"], title="指标", type="metric", sql=COUNT_CUSTOMERS, mapping={"value": "n"})


def test_a_widget_query_must_be_a_single_read_only_query(dash):
    created = create(dash.c)
    for sql in ("DELETE FROM sales.customers", "SELECT 1; SELECT 2", "this is not sql"):
        response = dash.c.post(
            f"{DASHBOARDS}/{created['id']}/widgets", json=bar(sql=sql), headers=ALICE
        )
        assert response.status_code == 422, sql
        assert error_of(response)["code"] == "INVALID_QUERY"
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json()["widgets"] == []


def test_a_widget_query_on_an_unknown_or_forbidden_table_is_rejected(dash):
    created = create(dash.c)
    unknown = dash.c.post(
        f"{DASHBOARDS}/{created['id']}/widgets", json=bar(sql="SELECT * FROM sales.nope"), headers=ALICE
    )
    assert unknown.status_code == 422
    assert error_of(unknown)["code"] == "UNKNOWN_TABLE"
    assert "sales.nope" in error_of(unknown)["message"]

    forbidden = dash.c.post(
        f"{DASHBOARDS}/{created['id']}/widgets", json=bar(sql=COUNT_CUSTOMERS), headers=DAVE
    )
    assert forbidden.status_code == 403
    assert error_of(forbidden)["code"] == "FORBIDDEN"
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json()["widgets"] == []


def test_a_widget_query_must_only_use_defined_filters(dash):
    created = create(dash.c)
    undefined = dash.c.post(
        f"{DASHBOARDS}/{created['id']}/widgets", json=bar(sql=BY_REGION_FILTERED), headers=ALICE
    )
    assert undefined.status_code == 422
    assert error_of(undefined)["code"] == "UNKNOWN_FILTER"
    assert "region" in error_of(undefined)["message"]

    defined = dash.c.put(
        f"{DASHBOARDS}/{created['id']}/filters",
        json={"filters": [{"name": "region", "label": "大区", "type": "text"}]},
        headers=ALICE,
    )
    assert defined.status_code == 200
    add(dash.c, created["id"], **bar(sql=BY_REGION_FILTERED))


def test_a_widget_query_is_checked_again_when_it_is_modified(dash):
    created = create(dash.c)
    widget = add(dash.c, created["id"], **bar())
    path = f"{DASHBOARDS}/{created['id']}/widgets/{widget['id']}"
    bad = dash.c.put(path, json={"sql": "DROP TABLE sales.customers"}, headers=ALICE)
    assert bad.status_code == 422
    assert error_of(bad)["code"] == "INVALID_QUERY"
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json()["widgets"][0]["sql"] == BY_REGION


# --- layout and filters ------------------------------------------------------------


def test_the_layout_can_be_changed(dash):
    created = create(dash.c)
    first = add(dash.c, created["id"], **bar(title="一"))
    second = add(dash.c, created["id"], **bar(title="二"))
    path = f"{DASHBOARDS}/{created['id']}/layout"

    moved = dash.c.put(
        path,
        json={
            "layout": [
                {"id": first["id"], "x": 6, "y": 0, "w": 6, "h": 3},
                {"id": second["id"], "x": 0, "y": 3, "w": 12, "h": 5},
            ]
        },
        headers=ALICE,
    )
    assert moved.status_code == 200
    assert moved.json()["widgets"][0]["layout"] == {"x": 6, "y": 0, "w": 6, "h": 3}
    assert moved.json()["widgets"][1]["layout"] == {"x": 0, "y": 3, "w": 12, "h": 5}

    partial = dash.c.put(path, json={"layout": [{"id": first["id"], "x": 0, "y": 0, "w": 6, "h": 4}]}, headers=ALICE)
    assert partial.status_code == 422
    assert error_of(partial)["code"] == "INVALID_LAYOUT"
    unknown = dash.c.put(
        path,
        json={
            "layout": [
                {"id": first["id"], "x": 0, "y": 0, "w": 6, "h": 4},
                {"id": "nope", "x": 0, "y": 4, "w": 6, "h": 4},
            ]
        },
        headers=ALICE,
    )
    assert unknown.status_code == 404
    for box in ({"x": 8, "y": 0, "w": 6, "h": 4}, {"x": -1, "y": 0, "w": 6, "h": 4}, {"x": 0, "y": 0, "w": 0, "h": 4}, {"x": 0, "y": 0, "w": 6, "h": 0}):
        off_grid = dash.c.put(path, json={"layout": [{"id": first["id"], **box}, {"id": second["id"], "x": 0, "y": 4, "w": 6, "h": 4}]}, headers=ALICE)
        assert off_grid.status_code == 422, box
        assert error_of(off_grid)["code"] == "INVALID_LAYOUT"
    kept = dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json()
    assert kept["widgets"][0]["layout"] == {"x": 6, "y": 0, "w": 6, "h": 3}


def test_filters_are_saved_with_name_label_type_and_options(dash):
    created = create(dash.c)
    saved = dash.c.put(
        f"{DASHBOARDS}/{created['id']}/filters",
        json={
            "filters": [
                {"name": "region", "label": "大区", "type": "text", "options": ["east", "west"]},
                {"name": "since", "label": "起始日期", "type": "date"},
            ]
        },
        headers=ALICE,
    )
    assert saved.status_code == 200
    assert saved.json()["filters"] == [
        {"name": "region", "label": "大区", "type": "text", "options": ["east", "west"], "default": None},
        {"name": "since", "label": "起始日期", "type": "date", "options": None, "default": None},
    ]
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=BOB).json()["filters"] == saved.json()["filters"]


def test_a_filter_needs_a_usable_name_a_label_and_a_known_type(dash):
    created = create(dash.c)
    path = f"{DASHBOARDS}/{created['id']}/filters"
    for definition in (
        {"name": "Region", "label": "大区", "type": "text"},
        {"name": "1region", "label": "大区", "type": "text"},
        {"name": "", "label": "大区", "type": "text"},
        {"name": "region", "label": "", "type": "text"},
        {"name": "region", "label": "大区", "type": "select"},
    ):
        response = dash.c.put(path, json={"filters": [definition]}, headers=ALICE)
        assert response.status_code == 422, definition
        assert error_of(response)["code"] == "INVALID_FILTER"
    duplicate = dash.c.put(
        path,
        json={
            "filters": [
                {"name": "region", "label": "大区", "type": "text"},
                {"name": "region", "label": "另一个", "type": "text"},
            ]
        },
        headers=ALICE,
    )
    assert duplicate.status_code == 422
    assert error_of(duplicate)["code"] == "INVALID_FILTER"
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json()["filters"] == []


# --- data --------------------------------------------------------------------------


def test_widget_data_comes_back_per_widget(dash):
    created = create(dash.c)
    add(dash.c, created["id"], **bar())
    add(dash.c, created["id"], title="客户总数", type="metric", sql=COUNT_CUSTOMERS, mapping={"value": "n"})
    add(dash.c, created["id"], title="明细", type="table", sql="SELECT id, name FROM sales.products ORDER BY id LIMIT 3")

    body = data(dash.c, created["id"])
    assert body["dashboard_id"] == created["id"]
    assert body["user_id"] == "alice"
    assert body["filters"] == {}
    assert [widget["status"] for widget in body["widgets"]] == ["ok", "ok", "ok"]

    chart, metric, table = body["widgets"]
    assert chart["columns"] == ["region", "n"]
    assert [row["region"] for row in chart["rows"]] == ["east", "north", "south", "west"]
    assert chart["row_count"] == 4
    assert chart["truncated"] is False
    assert isinstance(chart["elapsed_ms"], int)
    assert metric["rows"] == [{"n": 200}]
    assert table["rows"][0] == {"id": 1, "name": "商品01"}


def test_an_empty_dashboard_returns_no_widget_data(dash):
    created = create(dash.c)
    assert data(dash.c, created["id"])["widgets"] == []


def test_widget_data_follows_the_viewer_identity(dash):
    created = create(dash.c)
    add(dash.c, created["id"], title="客户数", type="metric", sql=COUNT_CUSTOMERS, mapping={"value": "n"})
    add(dash.c, created["id"], title="电话", type="table", sql="SELECT phone FROM sales.customers LIMIT 5")
    east = dash.c.post(
        f"{DASHBOARDS}/{created['id']}/data", json={}, headers=ALICE
    ).json()["widgets"][0]["rows"][0]["n"]

    bob = data(dash.c, created["id"], headers=BOB)
    assert bob["user_id"] == "bob"
    assert bob["widgets"][0]["rows"][0]["n"] < east
    assert {row["phone"] for row in bob["widgets"][1]["rows"]} == {"***"}
    assert data(dash.c, created["id"], headers=ALICE)["widgets"][0]["rows"][0]["n"] == east


def test_a_widget_the_viewer_may_not_read_shows_the_reason_and_the_others_load(dash):
    dash.env.services.policy = PolicyStore(
        {
            "users": {"alice": {"groups": ["sales_all"]}, "erin": {"groups": ["orders_only"]}},
            "groups": {
                "sales_all": {"tables": ["sales.*"]},
                "orders_only": {"tables": ["sales.orders"]},
            },
        }
    )
    created = create(dash.c)
    add(dash.c, created["id"], title="客户", type="metric", sql=COUNT_CUSTOMERS, mapping={"value": "n"})
    add(dash.c, created["id"], title="订单", type="metric", sql="SELECT COUNT(*) AS n FROM sales.orders", mapping={"value": "n"})

    body = data(dash.c, created["id"], headers=ERIN)
    denied, allowed = body["widgets"]
    assert denied["status"] == "error"
    assert denied["error"]["code"] == "FORBIDDEN"
    assert "sales.customers" in denied["error"]["message"]
    assert "rows" not in denied
    assert allowed["status"] == "ok"
    assert allowed["rows"] == [{"n": 800}]


def test_a_failing_widget_does_not_affect_the_others(dash):
    created = create(dash.c)
    add(dash.c, created["id"], title="坏的", type="table", sql="SELECT CAST('abc' AS INTEGER) AS x")
    add(dash.c, created["id"], title="好的", type="metric", sql=COUNT_CUSTOMERS, mapping={"value": "n"})

    failed, fine = data(dash.c, created["id"])["widgets"]
    assert failed["status"] == "error"
    assert failed["error"]["code"] == "QUERY_FAILED"
    assert "abc" in failed["error"]["message"]
    assert fine["status"] == "ok"


def test_a_widget_that_times_out_does_not_affect_the_others(dash):
    dash.env.services.backend = PickyBackend(
        dash.env.backend, "sales.products", TimeoutError("query exceeded 10.0s")
    )
    created = create(dash.c)
    add(dash.c, created["id"], title="慢的", type="table", sql="SELECT id FROM sales.products")
    add(dash.c, created["id"], title="快的", type="metric", sql=COUNT_CUSTOMERS, mapping={"value": "n"})

    slow, fast = data(dash.c, created["id"])["widgets"]
    assert slow["status"] == "error"
    assert slow["error"]["code"] == "QUERY_TIMEOUT"
    assert fast["status"] == "ok"


def test_widget_queries_run_concurrently(dash):
    backend = SlowBackend(dash.env.backend)
    dash.env.services.backend = backend
    created = create(dash.c)
    for title in ("一", "二", "三"):
        add(dash.c, created["id"], title=title, type="metric", sql=COUNT_CUSTOMERS, mapping={"value": "n"})

    started = time.perf_counter()
    body = data(dash.c, created["id"])
    took = time.perf_counter() - started
    assert [widget["status"] for widget in body["widgets"]] == ["ok", "ok", "ok"]
    assert backend.peak >= 2
    assert took < 0.6  # three 0.2s statements in sequence would take longer


def test_widget_results_are_capped_and_flagged(dash):
    dash.env.services.settings = replace(dash.env.settings, max_rows=2)
    created = create(dash.c)
    add(dash.c, created["id"], **bar())

    capped = data(dash.c, created["id"])["widgets"][0]
    assert capped["row_count"] == 2
    assert len(capped["rows"]) == 2
    assert capped["truncated"] is True


# --- one widget at a time ----------------------------------------------------------


def test_one_widget_can_be_fetched_on_its_own(dash):
    backend = RecordingBackend(dash.env.backend)
    dash.env.services.backend = backend
    created = create(dash.c)
    chart = add(dash.c, created["id"], **bar())
    add(dash.c, created["id"], title="客户总数", type="metric", sql=COUNT_CUSTOMERS, mapping={"value": "n"})
    backend.statements.clear()

    response = widget_data(dash.c, created["id"], chart["id"])

    assert response.status_code == 200, response.text
    body = response.json()
    assert body["id"] == chart["id"]
    assert body["status"] == "ok"
    assert body["columns"] == ["region", "n"]
    assert [row["region"] for row in body["rows"]] == ["east", "north", "south", "west"]
    assert body["row_count"] == 4
    # Only this widget's query ran.
    assert len(backend.statements) == 1
    assert "sales.customers" in backend.statements[0]


def test_one_widget_follows_the_viewer_identity(dash):
    created = create(dash.c)
    widget = add(dash.c, created["id"], title="客户数", type="metric", sql=COUNT_CUSTOMERS, mapping={"value": "n"})
    alice = widget_data(dash.c, created["id"], widget["id"], headers=ALICE).json()

    bob = widget_data(dash.c, created["id"], widget["id"], headers=BOB).json()
    assert bob["status"] == "ok"
    assert bob["rows"][0]["n"] < alice["rows"][0]["n"]

    dave = widget_data(dash.c, created["id"], widget["id"], headers=DAVE).json()
    assert dave["status"] == "error"
    assert dave["error"]["code"] == "FORBIDDEN"
    assert "rows" not in dave


def test_one_widget_is_fetched_with_the_applied_filters(dash):
    created = create(dash.c)
    define_region_filter(dash.c, created["id"])
    widget = add(dash.c, created["id"], **bar(sql=BY_REGION_FILTERED))

    east = widget_data(dash.c, created["id"], widget["id"], filters={"region": "east"}).json()
    assert [row["region"] for row in east["rows"]] == ["east"]

    everything = widget_data(dash.c, created["id"], widget["id"]).json()
    assert [row["region"] for row in everything["rows"]] == ["east", "north", "south", "west"]

    wrong_type = widget_data(dash.c, created["id"], widget["id"], filters={"region": 7})
    assert wrong_type.status_code == 422
    assert error_of(wrong_type)["code"] == "VALIDATION_ERROR"


def test_a_failing_widget_fetched_on_its_own_reports_the_error(dash):
    created = create(dash.c)
    widget = add(dash.c, created["id"], title="坏的", type="table", sql="SELECT CAST('abc' AS INTEGER) AS x")

    body = widget_data(dash.c, created["id"], widget["id"]).json()
    assert body["id"] == widget["id"]
    assert body["status"] == "error"
    assert body["error"]["code"] == "QUERY_FAILED"
    assert "abc" in body["error"]["message"]


def test_an_unknown_widget_is_not_found(dash):
    created = create(dash.c)
    widget = add(dash.c, created["id"], **bar())
    assert widget_data(dash.c, created["id"], widget["id"]).status_code == 200

    missing = widget_data(dash.c, created["id"], "nope")
    assert missing.status_code == 404
    assert error_of(missing)["code"] == "NOT_FOUND"


def test_one_widget_needs_a_known_identity(dash):
    created = create(dash.c)
    widget = add(dash.c, created["id"], **bar())
    missing = widget_data(dash.c, created["id"], widget["id"], headers={})
    assert missing.status_code == 401
    assert error_of(missing)["code"] == "MISSING_IDENTITY"
    unknown = widget_data(dash.c, created["id"], widget["id"], headers={"X-User-Id": "mallory"})
    assert unknown.status_code == 401
    assert error_of(unknown)["code"] == "UNKNOWN_USER"


# --- dashboard filters -------------------------------------------------------------


def define_region_filter(c, dashboard_id):
    response = c.put(
        f"{DASHBOARDS}/{dashboard_id}/filters",
        json={"filters": [{"name": "region", "label": "大区", "type": "text", "options": ["east", "west"]}]},
        headers=ALICE,
    )
    assert response.status_code == 200


def test_a_filter_is_injected_into_every_widget_that_uses_it(dash):
    created = create(dash.c)
    define_region_filter(dash.c, created["id"])
    add(dash.c, created["id"], **bar(title="按大区", sql=BY_REGION_FILTERED))
    add(dash.c, created["id"], title="总数", type="metric", sql=COUNT_CUSTOMERS, mapping={"value": "n"})

    filtered = data(dash.c, created["id"], filters={"region": "east"})
    assert filtered["filters"] == {"region": "east"}
    assert filtered["widgets"][0]["rows"] == [{"region": "east", "n": filtered["widgets"][0]["rows"][0]["n"]}]
    assert filtered["widgets"][1]["rows"] == [{"n": 200}]  # does not use the filter: unchanged

    for cleared in ({}, {"region": None}, {"region": ""}):
        unfiltered = data(dash.c, created["id"], filters=cleared)
        assert unfiltered["filters"] == {}
        assert [row["region"] for row in unfiltered["widgets"][0]["rows"]] == ["east", "north", "south", "west"]
        assert unfiltered["widgets"][1]["rows"] == [{"n": 200}]


def test_a_filter_falls_back_to_its_default(dash):
    created = create(dash.c)
    dash.c.put(
        f"{DASHBOARDS}/{created['id']}/filters",
        json={"filters": [{"name": "region", "label": "大区", "type": "text", "default": "west"}]},
        headers=ALICE,
    )
    add(dash.c, created["id"], **bar(sql=BY_REGION_FILTERED))

    default = data(dash.c, created["id"])
    assert default["filters"] == {"region": "west"}
    assert [row["region"] for row in default["widgets"][0]["rows"]] == ["west"]
    assert data(dash.c, created["id"], filters={"region": "east"})["filters"] == {"region": "east"}


def test_a_filter_applies_to_joins_subqueries_and_repeated_uses(dash):
    created = create(dash.c)
    define_region_filter(dash.c, created["id"])
    add(
        dash.c,
        created["id"],
        title="订单",
        type="table",
        sql=(
            "SELECT o.id FROM sales.orders o JOIN sales.customers c ON c.id = o.customer_id "
            "WHERE c.region = $region AND EXISTS ("
            "SELECT 1 FROM sales.customers c2 WHERE c2.region = $region AND c2.id = o.customer_id) "
            "ORDER BY o.id"
        ),
    )
    add(dash.c, created["id"], title="常量", type="table", sql="SELECT $region AS region")

    filtered = data(dash.c, created["id"], filters={"region": "east"})
    assert filtered["widgets"][0]["status"] == "ok"
    assert filtered["widgets"][0]["row_count"] > 0
    assert filtered["widgets"][1]["rows"] == [{"region": "east"}]

    cleared = data(dash.c, created["id"])
    assert cleared["widgets"][0]["row_count"] == 800
    assert cleared["widgets"][1]["rows"] == [{"region": None}]


def test_filter_values_are_checked_against_the_filter_type(dash):
    created = create(dash.c)
    dash.c.put(
        f"{DASHBOARDS}/{created['id']}/filters",
        json={
            "filters": [
                {"name": "region", "label": "大区", "type": "text"},
                {"name": "min_amount", "label": "最小金额", "type": "number"},
                {"name": "since", "label": "起始日期", "type": "date"},
            ]
        },
        headers=ALICE,
    )
    add(dash.c, created["id"], **bar())

    assert data(dash.c, created["id"], filters={"min_amount": 100})["filters"] == {"min_amount": 100}
    assert data(dash.c, created["id"], filters={"since": "2026-01-01"})["filters"] == {"since": "2026-01-01"}
    for bad in ({"min_amount": "abc"}, {"since": "not-a-date"}, {"min_amount": True}):
        response = dash.c.post(f"{DASHBOARDS}/{created['id']}/data", json={"filters": bad}, headers=ALICE)
        assert response.status_code == 422, bad
        assert error_of(response)["code"] == "VALIDATION_ERROR"
    # A filter the dashboard no longer defines is ignored rather than failing the page.
    assert data(dash.c, created["id"], filters={"gone": "x"})["filters"] == {}


def test_a_filter_value_cannot_change_the_query(dash):
    created = create(dash.c)
    define_region_filter(dash.c, created["id"])
    add(dash.c, created["id"], **bar(sql=BY_REGION_FILTERED))

    injected = data(dash.c, created["id"], filters={"region": "east' OR '1'='1"})["widgets"][0]
    assert injected["status"] == "ok"
    assert injected["rows"] == []


# --- revisions and undo ------------------------------------------------------------


def revisions(c, dashboard_id):
    response = c.get(f"{DASHBOARDS}/{dashboard_id}/revisions", headers=ALICE)
    assert response.status_code == 200
    return response.json()["revisions"]


def undo(c, dashboard_id):
    return c.post(f"{DASHBOARDS}/{dashboard_id}/undo", headers=ALICE)


def test_undo_restores_the_previous_version(dash):
    created = create(dash.c, "旧名字")
    dash.c.patch(f"{DASHBOARDS}/{created['id']}", json={"title": "新名字"}, headers=ALICE)
    assert len(revisions(dash.c, created["id"])) == 1

    undone = undo(dash.c, created["id"])
    assert undone.status_code == 200
    assert undone.json()["title"] == "旧名字"
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json()["title"] == "旧名字"
    assert revisions(dash.c, created["id"]) == []


def test_undo_walks_back_through_several_changes(dash):
    created = create(dash.c, "第一版")
    dash.c.patch(f"{DASHBOARDS}/{created['id']}", json={"title": "第二版"}, headers=ALICE)
    add(dash.c, created["id"], **bar())
    dash.c.patch(f"{DASHBOARDS}/{created['id']}", json={"title": "第三版"}, headers=ALICE)
    assert len(revisions(dash.c, created["id"])) == 3

    assert undo(dash.c, created["id"]).json()["title"] == "第二版"
    back = undo(dash.c, created["id"]).json()
    assert back["title"] == "第二版"
    assert back["widgets"] == []
    assert undo(dash.c, created["id"]).json()["title"] == "第一版"
    assert undo(dash.c, created["id"]).status_code == 409


def test_undo_with_nothing_to_undo_is_rejected(dash):
    created = create(dash.c)
    response = undo(dash.c, created["id"])
    assert response.status_code == 409
    assert error_of(response)["code"] == "NOTHING_TO_UNDO"
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json() == created


def test_a_rejected_change_leaves_no_revision(dash):
    created = create(dash.c)
    dash.c.post(f"{DASHBOARDS}/{created['id']}/widgets", json=bar(sql="DROP TABLE sales.customers"), headers=ALICE)
    dash.c.post(f"{DASHBOARDS}/{created['id']}/widgets", json=bar(type="donut"), headers=ALICE)
    assert revisions(dash.c, created["id"]) == []
    assert undo(dash.c, created["id"]).status_code == 409
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).json() == created


def test_undo_brings_back_a_deleted_dashboard(dash):
    created = create(dash.c, "被删的")
    dash.c.delete(f"{DASHBOARDS}/{created['id']}", headers=ALICE)
    restored = undo(dash.c, created["id"])
    assert restored.status_code == 200
    assert restored.json()["title"] == "被删的"
    assert dash.c.get(f"{DASHBOARDS}/{created['id']}", headers=ALICE).status_code == 200


def test_every_change_is_audited(dash):
    created = create(dash.c, "审计")
    dash.c.patch(f"{DASHBOARDS}/{created['id']}", json={"title": "改名"}, headers=BOB)
    widget = add(dash.c, created["id"], **bar())
    dash.c.delete(f"{DASHBOARDS}/{created['id']}/widgets/{widget['id']}", headers=ALICE)

    entries = dash.platform.audit.query()
    assert [entry["action"] for entry in entries] == [
        "dashboard.remove_widget",
        "dashboard.add_widget",
        "dashboard.rename",
        "dashboard.create",
    ]
    assert all(entry["result"] == "success" for entry in entries)
    assert all(entry["resource"] == {"type": "dashboard", "id": created["id"]} for entry in entries)
    assert entries[1]["actor"] == {"kind": "user", "user_id": "alice"}
    assert entries[2]["actor"] == {"kind": "user", "user_id": "bob"}


# --- refresh and restart -------------------------------------------------------------

REGION_FILTER = {"name": "region", "label": "大区", "type": "text", "options": ["east", "west"], "default": "east"}
MOVED_LAYOUT = [{"x": 6, "y": 0, "w": 6, "h": 3}, {"x": 0, "y": 3, "w": 12, "h": 5}]


def edit_everything(c):
    """A dashboard with every kind of edit on it: a title, two widgets, a moved layout and a filter."""
    dashboard_id = create(c, "销售总览")["id"]
    renamed = c.patch(f"{DASHBOARDS}/{dashboard_id}", json={"title": "华东销售总览"}, headers=ALICE)
    assert renamed.status_code == 200
    # the filter comes first: a widget may only refer to a filter that is already defined
    filtered = c.put(f"{DASHBOARDS}/{dashboard_id}/filters", json={"filters": [REGION_FILTER]}, headers=ALICE)
    assert filtered.status_code == 200
    first = add(c, dashboard_id, **bar(title="各区客户数", sql=BY_REGION_FILTERED))
    second = add(c, dashboard_id, title="客户总数", type="metric", sql=COUNT_CUSTOMERS, mapping={"value": "n"})
    moved = c.put(
        f"{DASHBOARDS}/{dashboard_id}/layout",
        json={
            "layout": [
                {"id": first["id"], **MOVED_LAYOUT[0]},
                {"id": second["id"], **MOVED_LAYOUT[1]},
            ]
        },
        headers=ALICE,
    )
    assert moved.status_code == 200
    return dashboard_id


def without_timing(body):
    """Widget results as they are compared: how long a query took is not part of the content."""
    return [{key: value for key, value in widget.items() if key != "elapsed_ms"} for widget in body["widgets"]]


def assert_edited_dashboard(c, dashboard_id, before, before_data):
    listed = c.get(DASHBOARDS, headers=ALICE).json()["dashboards"]
    after = c.get(f"{DASHBOARDS}/{dashboard_id}", headers=ALICE).json()
    after_data = data(c, dashboard_id, filters={"region": "west"})

    assert [(item["id"], item["title"], item["widget_count"]) for item in listed] == [
        (dashboard_id, "华东销售总览", 2)
    ]
    # widgets, layout and filters are what they were
    assert [widget["title"] for widget in after["widgets"]] == ["各区客户数", "客户总数"]
    assert [widget["layout"] for widget in after["widgets"]] == MOVED_LAYOUT
    assert [filter["name"] for filter in after["filters"]] == ["region"]
    assert after["filters"][0]["default"] == "east"
    assert after == before
    # and the data is fetched with the same filter value
    assert after_data["filters"] == {"region": "west"}
    assert without_timing(after_data) == without_timing(before_data)


def test_an_edited_dashboard_is_the_same_after_a_page_refresh(dash):
    dashboard_id = edit_everything(dash.c)
    before = dash.c.get(f"{DASHBOARDS}/{dashboard_id}", headers=ALICE).json()
    before_data = data(dash.c, dashboard_id, filters={"region": "west"})
    assert [row["region"] for row in before_data["widgets"][0]["rows"]] == ["west"]

    # the page is refreshed: list, detail and data are asked for again
    assert_edited_dashboard(dash.c, dashboard_id, before, before_data)


def test_an_edited_dashboard_is_the_same_after_the_service_restarts(dash, env):
    dashboard_id = edit_everything(dash.c)
    before = dash.c.get(f"{DASHBOARDS}/{dashboard_id}", headers=ALICE).json()
    before_data = data(dash.c, dashboard_id, filters={"region": "west"})

    # a new process: fresh app, same workspace directory
    restarted = create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", seed=False)
    with TestClient(restarted) as c:
        assert_edited_dashboard(c, dashboard_id, before, before_data)
