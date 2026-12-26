from __future__ import annotations

from dataclasses import replace
from types import SimpleNamespace

import pytest
from fastapi.testclient import TestClient

from genie.api.app import create_app

ALICE = {"X-User-Id": "alice"}
BOB = {"X-User-Id": "bob"}
DAVE = {"X-User-Id": "dave"}
QUERIES = "/api/v1/queries"
BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1 ORDER BY 1"


@pytest.fixture
def sql(env):
    app = create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", seed=False)
    with TestClient(app) as c:
        yield SimpleNamespace(c=c, platform=app.state.platform, env=env)


class RecordingBackend:
    """The real backend, keeping the statements that reach it."""

    def __init__(self, backend) -> None:
        self.backend = backend
        self.statements: list[str] = []

    def execute(self, sql):
        self.statements.append(sql)
        return self.backend.execute(sql)


class FailingBackend:
    def __init__(self, error: BaseException) -> None:
        self.error = error

    def execute(self, sql):
        raise self.error


def run(c, statement, headers=ALICE):
    return c.post(f"{QUERIES}/execute", json={"sql": statement}, headers=headers)


def history(c, headers=ALICE, **params):
    response = c.get(f"{QUERIES}/history", headers=headers, params=params)
    assert response.status_code == 200, response.text
    return response.json()["entries"]


def save(c, name, statement, headers=ALICE):
    response = c.post(QUERIES, json={"name": name, "sql": statement}, headers=headers)
    assert response.status_code == 201, response.text
    return response.json()


def draft(c, statement, headers=ALICE):
    response = c.put(f"{QUERIES}/draft", json={"sql": statement}, headers=headers)
    assert response.status_code == 200, response.text
    return response.json()["draft"]


# --- running -----------------------------------------------------------------------


def test_running_a_query_returns_columns_rows_and_elapsed_time(sql):
    response = run(sql.c, BY_REGION)
    assert response.status_code == 200
    body = response.json()
    assert body["columns"] == ["region", "n"]
    assert [row["region"] for row in body["rows"]] == ["east", "north", "south", "west"]
    assert sum(row["n"] for row in body["rows"]) == 200
    assert body["row_count"] == 4
    assert body["truncated"] is False
    assert body["user_id"] == "alice"
    assert isinstance(body["elapsed_ms"], int) and body["elapsed_ms"] >= 0
    assert "sales.customers" in body["sql"]


def test_dates_and_numbers_come_back_as_json_values(sql):
    body = run(sql.c, "SELECT id, amount, order_date FROM sales.orders ORDER BY id LIMIT 1").json()
    row = body["rows"][0]
    assert row["id"] == 1
    assert isinstance(row["amount"], float)
    assert len(row["order_date"]) == 10 and row["order_date"][4] == "-"


def test_a_write_or_multi_statement_query_is_rejected_without_running_anything(sql):
    backend = RecordingBackend(sql.env.backend)
    sql.env.services.backend = backend

    write = run(sql.c, "DELETE FROM sales.customers")
    assert write.status_code == 422
    assert write.json()["error"]["code"] == "QUERY_REJECTED"
    assert "SELECT" in write.json()["error"]["message"]

    multi = run(sql.c, "SELECT 1; SELECT 2")
    assert multi.status_code == 422
    assert multi.json()["error"]["code"] == "QUERY_REJECTED"
    assert "single statement" in multi.json()["error"]["message"]

    assert backend.statements == []


def test_a_query_on_a_table_the_identity_may_not_read_is_rejected(sql):
    response = run(sql.c, "SELECT * FROM sales.customers", headers=DAVE)
    assert response.status_code == 403
    assert response.json()["error"]["code"] == "FORBIDDEN"
    assert "sales.customers" in response.json()["error"]["message"]


def test_a_query_on_a_table_that_does_not_exist_is_rejected(sql):
    response = run(sql.c, "SELECT * FROM sales.nope")
    assert response.status_code == 422
    assert response.json()["error"]["code"] == "UNKNOWN_TABLE"
    assert "sales.nope" in response.json()["error"]["message"]


def test_row_filters_and_column_masks_apply_to_the_workspace(sql):
    everyone = run(sql.c, "SELECT COUNT(*) AS n FROM sales.customers").json()
    east = run(sql.c, "SELECT COUNT(*) AS n FROM sales.customers WHERE region = 'east'").json()
    bob = run(sql.c, "SELECT COUNT(*) AS n FROM sales.customers", headers=BOB).json()
    assert everyone["rows"][0]["n"] == 200
    assert bob["rows"][0]["n"] == east["rows"][0]["n"] < 200

    phones = run(sql.c, "SELECT phone FROM sales.customers LIMIT 5", headers=BOB).json()
    assert {row["phone"] for row in phones["rows"]} == {"***"}


def test_a_query_the_database_rejects_reports_its_error(sql):
    response = run(sql.c, "SELECT CAST('abc' AS INTEGER) AS x")
    assert response.status_code == 500
    assert response.json()["error"]["code"] == "QUERY_FAILED"
    assert "abc" in response.json()["error"]["message"]


def test_a_query_that_times_out_is_reported(sql):
    sql.env.services.backend = FailingBackend(TimeoutError("query exceeded 10.0s"))
    response = run(sql.c, BY_REGION)
    assert response.status_code == 504
    assert response.json()["error"]["code"] == "QUERY_TIMEOUT"


def test_results_are_capped_at_the_row_limit_and_say_so(sql):
    sql.env.services.settings = replace(sql.env.settings, max_rows=3)

    capped = run(sql.c, "SELECT id FROM sales.orders ORDER BY id").json()
    assert [row["id"] for row in capped["rows"]] == [1, 2, 3]
    assert capped["row_count"] == 3
    assert capped["truncated"] is True

    short = run(sql.c, "SELECT id FROM sales.orders WHERE id <= 2 ORDER BY id").json()
    assert short["row_count"] == 2
    assert short["truncated"] is False

    own_limit = run(sql.c, "SELECT id FROM sales.orders ORDER BY id LIMIT 2").json()
    assert own_limit["row_count"] == 2
    assert own_limit["truncated"] is False

    above = run(sql.c, "SELECT id FROM sales.orders ORDER BY id LIMIT 5").json()
    assert above["row_count"] == 3
    assert above["truncated"] is True


def test_running_needs_a_known_identity(sql):
    missing = sql.c.post(f"{QUERIES}/execute", json={"sql": "SELECT 1"})
    assert missing.status_code == 401
    assert missing.json()["error"]["code"] == "MISSING_IDENTITY"
    unknown = run(sql.c, "SELECT 1", headers={"X-User-Id": "mallory"})
    assert unknown.status_code == 401
    assert unknown.json()["error"]["code"] == "UNKNOWN_USER"


def test_empty_sql_is_rejected(sql):
    response = run(sql.c, "")
    assert response.status_code == 422
    assert response.json()["error"]["code"] == "VALIDATION_ERROR"


# --- history -----------------------------------------------------------------------


def test_every_run_is_recorded_in_the_history(sql):
    run(sql.c, BY_REGION)
    run(sql.c, "DELETE FROM sales.customers")
    run(sql.c, "SELECT CAST('abc' AS INTEGER) AS x")
    run(sql.c, "SELECT 1", headers=BOB)

    entries = history(sql.c)
    assert [entry["status"] for entry in entries] == ["failed", "rejected", "succeeded"]
    assert [entry["user_id"] for entry in entries] == ["alice", "alice", "alice"]
    assert [entry["sql"] for entry in entries] == [
        "SELECT CAST('abc' AS INTEGER) AS x",
        "DELETE FROM sales.customers",
        BY_REGION,
    ]
    assert [entry["row_count"] for entry in entries] == [0, 0, 4]
    assert "abc" in entries[0]["error"]
    assert "SELECT" in entries[1]["error"]
    assert entries[2]["error"] is None
    assert all(isinstance(e["elapsed_ms"], int) and e["executed_at"] for e in entries)

    # each identity sees its own history only
    assert [entry["sql"] for entry in history(sql.c, headers=BOB)] == ["SELECT 1"]


def test_the_history_can_be_limited_and_cleared(sql):
    for n in range(3):
        run(sql.c, f"SELECT {n} AS n")
    run(sql.c, "SELECT 9 AS n", headers=BOB)
    assert [e["sql"] for e in history(sql.c, limit=2)] == ["SELECT 2 AS n", "SELECT 1 AS n"]

    cleared = sql.c.delete(f"{QUERIES}/history", headers=ALICE)
    assert cleared.status_code == 204
    assert history(sql.c) == []
    # clearing one identity's history leaves the others alone
    assert [e["sql"] for e in history(sql.c, headers=BOB)] == ["SELECT 9 AS n"]


def test_clearing_the_history_is_audited(sql):
    run(sql.c, "SELECT 1 AS n")
    cleared = sql.c.delete(f"{QUERIES}/history", headers=ALICE)
    assert cleared.status_code == 204
    entry = sql.platform.audit.query()[0]
    assert entry["actor"] == {"kind": "user", "user_id": "alice"}
    assert (entry["action"], entry["result"], entry["resource"]) == (
        "sql.clear_history",
        "success",
        {"type": "history", "id": None},
    )


# --- saved queries -----------------------------------------------------------------


def test_saving_a_query_adds_it_to_the_list(sql):
    saved = save(sql.c, "华东客户", BY_REGION)
    assert saved["name"] == "华东客户"
    assert saved["sql"] == BY_REGION
    assert saved["owner"] == "alice"
    assert saved["id"] and saved["created_at"] and saved["updated_at"]

    listed = sql.c.get(QUERIES, headers=BOB).json()["queries"]
    assert [query["id"] for query in listed] == [saved["id"]]


def test_a_saved_query_can_be_opened_overwritten_and_deleted(sql):
    saved = save(sql.c, "订单", "SELECT 1")
    opened = sql.c.get(f"{QUERIES}/{saved['id']}", headers=ALICE)
    assert opened.status_code == 200
    assert opened.json()["sql"] == "SELECT 1"

    overwritten = sql.c.put(
        f"{QUERIES}/{saved['id']}", json={"name": "订单", "sql": "SELECT 2"}, headers=ALICE
    )
    assert overwritten.status_code == 200
    assert overwritten.json()["sql"] == "SELECT 2"
    assert overwritten.json()["owner"] == "alice"

    deleted = sql.c.delete(f"{QUERIES}/{saved['id']}", headers=ALICE)
    assert deleted.status_code == 204
    assert sql.c.get(f"{QUERIES}/{saved['id']}", headers=ALICE).status_code == 404
    assert sql.c.delete(f"{QUERIES}/{saved['id']}", headers=ALICE).status_code == 404


def test_a_query_saved_by_another_identity_can_be_opened_but_not_changed(sql):
    saved = save(sql.c, "订单", "SELECT 1")
    opened = sql.c.get(f"{QUERIES}/{saved['id']}", headers=BOB)
    assert opened.status_code == 200
    assert opened.json()["sql"] == "SELECT 1"
    assert [q["id"] for q in sql.c.get(QUERIES, headers=BOB).json()["queries"]] == [saved["id"]]

    overwritten = sql.c.put(
        f"{QUERIES}/{saved['id']}", json={"name": "订单", "sql": "SELECT 2"}, headers=BOB
    )
    assert overwritten.status_code == 403
    assert overwritten.json()["error"]["code"] == "FORBIDDEN"
    deleted = sql.c.delete(f"{QUERIES}/{saved['id']}", headers=BOB)
    assert deleted.status_code == 403
    assert sql.c.get(f"{QUERIES}/{saved['id']}", headers=ALICE).json()["sql"] == "SELECT 1"

    # names stay unique across identities
    clash = sql.c.post(QUERIES, json={"name": "订单", "sql": "SELECT 3"}, headers=BOB)
    assert clash.status_code == 409
    assert clash.json()["error"]["code"] == "NAME_TAKEN"

    refused = [e for e in sql.platform.audit.query(limit=10) if e["result"] == "failure"]
    assert [(e["action"], e["resource"]) for e in refused] == [
        ("sql.save", {"type": "query", "id": None}),
        ("sql.delete", {"type": "query", "id": saved["id"]}),
        ("sql.save", {"type": "query", "id": saved["id"]}),
    ]


def test_a_duplicate_name_is_rejected(sql):
    first = save(sql.c, "订单", "SELECT 1")
    again = sql.c.post(QUERIES, json={"name": "订单", "sql": "SELECT 2"}, headers=ALICE)
    assert again.status_code == 409
    assert again.json()["error"]["code"] == "NAME_TAKEN"
    assert len(sql.c.get(QUERIES, headers=ALICE).json()["queries"]) == 1

    second = save(sql.c, "客户", "SELECT 3")
    clash = sql.c.put(
        f"{QUERIES}/{second['id']}", json={"name": "订单", "sql": "SELECT 3"}, headers=ALICE
    )
    assert clash.status_code == 409
    assert clash.json()["error"]["code"] == "NAME_TAKEN"

    same = sql.c.put(
        f"{QUERIES}/{first['id']}", json={"name": "订单", "sql": "SELECT 9"}, headers=ALICE
    )
    assert same.status_code == 200


def test_saved_queries_need_a_name_and_sql(sql):
    for body in ({"name": "", "sql": "SELECT 1"}, {"name": "x", "sql": ""}, {"name": "x"}):
        response = sql.c.post(QUERIES, json=body, headers=ALICE)
        assert response.status_code == 422, body
        assert response.json()["error"]["code"] == "VALIDATION_ERROR"


def test_an_unknown_saved_query_is_not_found(sql):
    assert sql.c.get(f"{QUERIES}/nope", headers=ALICE).status_code == 404
    assert (
        sql.c.put(f"{QUERIES}/nope", json={"name": "x", "sql": "SELECT 1"}, headers=ALICE).status_code
        == 404
    )
    assert sql.c.delete(f"{QUERIES}/nope", headers=ALICE).status_code == 404


def test_saved_queries_and_history_need_a_known_identity(sql):
    for method, path in (("get", QUERIES), ("get", f"{QUERIES}/history"), ("get", f"{QUERIES}/draft")):
        response = getattr(sql.c, method)(path)
        assert response.status_code == 401, path
        assert response.json()["error"]["code"] == "MISSING_IDENTITY"


# --- draft -------------------------------------------------------------------------


def test_the_draft_is_restored_after_a_reload(sql):
    assert sql.c.get(f"{QUERIES}/draft", headers=ALICE).json() == {"draft": None}
    saved = draft(sql.c, "SELECT 1")
    assert saved["sql"] == "SELECT 1"
    restored = sql.c.get(f"{QUERIES}/draft", headers=ALICE).json()["draft"]
    assert restored["id"] == saved["id"]
    assert restored["sql"] == "SELECT 1"
    assert restored["updated_at"]


def test_each_identity_has_its_own_draft(sql):
    draft(sql.c, "SELECT 1")
    draft(sql.c, "SELECT 2", headers=BOB)
    draft(sql.c, "SELECT 3")
    assert sql.c.get(f"{QUERIES}/draft", headers=ALICE).json()["draft"]["sql"] == "SELECT 3"
    assert sql.c.get(f"{QUERIES}/draft", headers=BOB).json()["draft"]["sql"] == "SELECT 2"


def test_the_draft_can_be_emptied(sql):
    draft(sql.c, "SELECT 1")
    assert draft(sql.c, "")["sql"] == ""
    assert sql.c.get(f"{QUERIES}/draft", headers=ALICE).json()["draft"]["sql"] == ""
