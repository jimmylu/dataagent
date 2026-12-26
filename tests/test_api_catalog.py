from __future__ import annotations

from types import SimpleNamespace

import pytest
from fastapi.testclient import TestClient

from genie.api.app import create_app

ALICE = {"X-User-Id": "alice"}
BOB = {"X-User-Id": "bob"}
CAROL = {"X-User-Id": "carol"}
DAVE = {"X-User-Id": "dave"}
TABLES = "/api/v1/catalog/tables"


@pytest.fixture
def catalog(env):
    app = create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", seed=False)
    with TestClient(app) as c:
        yield SimpleNamespace(c=c, platform=app.state.platform, env=env)


def tables(c, query="", headers=ALICE):
    response = c.get(f"{TABLES}{query}", headers=headers)
    assert response.status_code == 200, response.text
    return response.json()["tables"]


def names(c, query="", headers=ALICE):
    return [table["name"] for table in tables(c, query, headers)]


def detail(c, table, headers=ALICE):
    return c.get(f"{TABLES}/{table}", headers=headers)


def sample(c, table, headers=ALICE, **params):
    return c.get(f"{TABLES}/{table}/sample", headers=headers, params=params)


class FailingBackend:
    """Stands in for the database when a query must fail."""

    def __init__(self, error: BaseException) -> None:
        self.error = error

    def execute(self, sql):
        raise self.error


# --- browsing ----------------------------------------------------------------------


def test_the_catalog_lists_the_tables_the_identity_may_read(catalog):
    assert names(catalog.c) == ["sales.customers", "sales.orders", "sales.products"]
    customers = tables(catalog.c)[0]
    assert customers == {
        "name": "sales.customers",
        "schema": "sales",
        "table": "customers",
        "comment": "客户主数据，一行一个客户",
        "column_count": 5,
    }


def test_the_catalog_hides_tables_the_identity_may_not_read(catalog):
    assert names(catalog.c, headers=DAVE) == []
    assert names(catalog.c, headers=BOB) == ["sales.customers", "sales.orders", "sales.products"]


def test_the_catalog_needs_a_known_identity(catalog):
    missing = catalog.c.get(TABLES)
    assert missing.status_code == 401
    assert missing.json()["error"]["code"] == "MISSING_IDENTITY"
    unknown = catalog.c.get(TABLES, headers={"X-User-Id": "mallory"})
    assert unknown.status_code == 401
    assert unknown.json()["error"]["code"] == "UNKNOWN_USER"


# --- search ------------------------------------------------------------------------


def test_search_matches_table_names(catalog):
    # sales.orders comes along because its customer_id column mentions the word too.
    assert names(catalog.c, "?q=custom") == ["sales.customers", "sales.orders"]
    assert names(catalog.c, "?q=products") == ["sales.products"]
    assert names(catalog.c, "?q=sales.") == [
        "sales.customers",
        "sales.orders",
        "sales.products",
    ]


def test_search_matches_column_names(catalog):
    assert names(catalog.c, "?q=phone") == ["sales.customers"]
    assert names(catalog.c, "?q=unit_price") == ["sales.products"]


def test_search_matches_table_and_column_comments(catalog):
    assert names(catalog.c, "?q=订单明细") == ["sales.orders"]
    assert names(catalog.c, "?q=大区") == ["sales.customers"]
    assert names(catalog.c, "?q=折扣金额") == ["sales.orders"]


def test_search_ignores_case(catalog):
    assert names(catalog.c, "?q=PHONE") == ["sales.customers"]
    assert names(catalog.c, "?q=Custom") == ["sales.customers", "sales.orders"]


def test_search_without_matches_returns_nothing(catalog):
    assert names(catalog.c, "?q=zzz-nothing") == []


def test_search_never_reveals_tables_the_identity_may_not_read(catalog):
    assert names(catalog.c, "?q=custom", headers=DAVE) == []
    assert names(catalog.c, "?q=phone", headers=DAVE) == []


# --- table detail ------------------------------------------------------------------


def test_table_detail_lists_columns_with_types_and_comments(catalog):
    response = detail(catalog.c, "sales.customers")
    assert response.status_code == 200
    body = response.json()
    assert body["name"] == "sales.customers"
    assert body["schema"] == "sales"
    assert body["table"] == "customers"
    assert body["comment"] == "客户主数据，一行一个客户"
    assert [column["name"] for column in body["columns"]] == ["id", "name", "region", "phone", "tier"]
    assert body["columns"][2] == {
        "name": "region",
        "type": "VARCHAR",
        "comment": "所属大区：east/west/north/south",
    }
    assert body["columns"][0]["comment"] is None


def test_table_detail_of_an_unknown_table_is_not_found(catalog):
    response = detail(catalog.c, "sales.nope")
    assert response.status_code == 404
    assert response.json()["error"]["code"] == "NOT_FOUND"


def test_table_detail_of_a_forbidden_table_is_forbidden(catalog):
    response = detail(catalog.c, "sales.customers", headers=DAVE)
    assert response.status_code == 403
    assert response.json()["error"]["code"] == "FORBIDDEN"


# --- sample rows -------------------------------------------------------------------


def test_sample_rows_come_from_the_table(catalog):
    response = sample(catalog.c, "sales.products", limit=5)
    assert response.status_code == 200
    body = response.json()
    assert body["table"] == "sales.products"
    assert body["limit"] == 5
    assert body["columns"] == ["id", "name", "category", "unit_price"]
    assert body["row_count"] == 5
    assert len(body["rows"]) == 5
    assert all(sorted(row) == sorted(body["columns"]) for row in body["rows"])


def test_sample_reports_how_many_rows_the_table_has(catalog):
    """The page says how much of the table the sample covers, so it needs the row count."""
    body = sample(catalog.c, "sales.products", limit=5).json()
    assert body["row_count"] == 5
    assert body["total_rows"] == 20

    # Rows the identity may not see are not part of its table: Bob sees the
    # east region only, which is fewer rows than the table holds.
    east = sample(catalog.c, "sales.customers", headers=BOB, limit=5).json()
    everything = sample(catalog.c, "sales.customers", headers=BOB, limit=100).json()
    assert east["row_count"] == 5
    assert east["total_rows"] == everything["total_rows"] == everything["row_count"]
    assert everything["row_count"] < 200


def test_sample_rows_obey_row_filters(catalog):
    east = sample(catalog.c, "sales.customers", headers=BOB, limit=50).json()
    assert east["row_count"] == 50
    assert {row["region"] for row in east["rows"]} == {"east"}

    vip = sample(catalog.c, "sales.customers", headers=CAROL, limit=100).json()
    assert all(row["region"] == "east" or row["tier"] == "A" for row in vip["rows"])
    assert {row["region"] for row in vip["rows"]} == {"east", "west", "north", "south"}


def test_sample_rows_obey_column_masks(catalog):
    masked = sample(catalog.c, "sales.customers", headers=BOB, limit=20).json()
    assert {row["phone"] for row in masked["rows"]} == {"***"}
    plain = sample(catalog.c, "sales.customers", headers=ALICE, limit=20).json()
    assert all(row["phone"].startswith("13") for row in plain["rows"])


def test_sample_returns_twenty_rows_by_default(catalog):
    body = sample(catalog.c, "sales.orders").json()
    assert body["limit"] == 20
    assert body["row_count"] == 20


def test_sample_limit_must_be_between_one_and_a_hundred(catalog):
    for limit in (0, -1, 101):
        response = sample(catalog.c, "sales.products", limit=limit)
        assert response.status_code == 422, limit
        assert response.json()["error"]["code"] == "VALIDATION_ERROR"


def test_sample_of_an_unknown_or_forbidden_table(catalog):
    unknown = sample(catalog.c, "sales.nope")
    assert unknown.status_code == 404
    assert unknown.json()["error"]["code"] == "NOT_FOUND"
    forbidden = sample(catalog.c, "sales.customers", headers=DAVE)
    assert forbidden.status_code == 403
    assert forbidden.json()["error"]["code"] == "FORBIDDEN"


def test_a_failing_sample_reports_the_database_error(catalog):
    catalog.env.services.backend = FailingBackend(RuntimeError("disk I/O error"))
    failed = sample(catalog.c, "sales.customers")
    assert failed.status_code == 500
    assert failed.json()["error"]["code"] == "QUERY_FAILED"
    assert "disk I/O error" in failed.json()["error"]["message"]
    assert detail(catalog.c, "sales.customers").status_code == 200


def test_a_sample_that_times_out_is_reported(catalog):
    catalog.env.services.backend = FailingBackend(TimeoutError("query exceeded 10.0s"))
    timed_out = sample(catalog.c, "sales.customers")
    assert timed_out.status_code == 504
    assert timed_out.json()["error"]["code"] == "QUERY_TIMEOUT"


# --- completion ---------------------------------------------------------------------


def test_completion_lists_every_readable_table_with_its_columns(catalog):
    response = catalog.c.get("/api/v1/catalog/completion", headers=ALICE)
    assert response.status_code == 200, response.text
    body = response.json()
    assert [table["name"] for table in body["tables"]] == [
        "sales.customers",
        "sales.orders",
        "sales.products",
    ]
    assert body["tables"][0] == {
        "name": "sales.customers",
        "schema": "sales",
        "table": "customers",
        "columns": ["id", "name", "region", "phone", "tier"],
    }
    for table in body["tables"]:
        columns = detail(catalog.c, table["name"]).json()["columns"]
        assert table["columns"] == [column["name"] for column in columns]


def test_completion_hides_tables_the_identity_may_not_read(catalog):
    hidden = catalog.c.get("/api/v1/catalog/completion", headers=DAVE)
    assert hidden.status_code == 200
    assert hidden.json() == {"tables": []}


def test_completion_needs_a_known_identity(catalog):
    missing = catalog.c.get("/api/v1/catalog/completion")
    assert missing.status_code == 401
    assert missing.json()["error"]["code"] == "MISSING_IDENTITY"
    unknown = catalog.c.get("/api/v1/catalog/completion", headers={"X-User-Id": "mallory"})
    assert unknown.status_code == 401
    assert unknown.json()["error"]["code"] == "UNKNOWN_USER"
