"""The demo snapshot: a pinned date anchor and a logical identity.

The sha256 of a ``.duckdb`` file changes on every run (the header carries a
random library identifier and checksums), so it cannot identify a snapshot; the
logical digest can. These tests pin that down.
"""

from __future__ import annotations

import hashlib
from datetime import date, timedelta
from pathlib import Path

import duckdb
import pytest

from genie.backends.digest import export_digest, logical_digest
from genie.backends.seed import AS_OF_ENV, DEMO_AS_OF, resolve_as_of, seed_demo_db
from tests.e2e import serve

OTHER_AS_OF = date(2026, 12, 25)


def seeded(tmp_path: Path, name: str, today: date | None = None) -> Path:
    path = tmp_path / name
    seed_demo_db(path, today=today)
    return path


def last_order_date(db_path: Path) -> date:
    con = duckdb.connect(str(db_path), read_only=True)
    try:
        return con.execute("SELECT MAX(order_date) FROM sales.orders").fetchone()[0]
    finally:
        con.close()


def file_sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


# --- the same anchor gives the same snapshot ---------------------------------------


def test_the_same_anchor_gives_the_same_logical_digest(tmp_path):
    first = seeded(tmp_path, "first.duckdb", DEMO_AS_OF)
    second = seeded(tmp_path, "second.duckdb", DEMO_AS_OF)

    assert logical_digest(first) == logical_digest(second)


def test_the_same_anchor_gives_the_same_export_digest(tmp_path):
    first = seeded(tmp_path, "first.duckdb", DEMO_AS_OF)
    second = seeded(tmp_path, "second.duckdb", DEMO_AS_OF)

    assert export_digest(first) == export_digest(second)
    assert export_digest(first, into=tmp_path / "export") == export_digest(first)
    assert (tmp_path / "export" / "schema.sql").is_file()


def test_a_regenerated_snapshot_matches_the_shipped_demo_data(tmp_path):
    """The pinned anchor is the one the shipped demo data was generated with."""
    db_path = seeded(tmp_path, "demo.duckdb", DEMO_AS_OF)
    con = duckdb.connect(str(db_path), read_only=True)
    try:
        assert con.execute("SELECT COUNT(*) FROM sales.customers").fetchone()[0] == 200
        assert con.execute("SELECT COUNT(*) FROM sales.products").fetchone()[0] == 20
        rows = con.execute(
            "SELECT COUNT(*), MIN(order_date), MAX(order_date), "
            "COUNT(*) FILTER (WHERE order_date IS NULL) FROM sales.orders"
        ).fetchone()
    finally:
        con.close()

    assert rows[0] == 800
    assert rows[1] == DEMO_AS_OF - timedelta(days=179)
    assert rows[2] == DEMO_AS_OF
    assert rows[3] == 0


# --- a different anchor gives a different snapshot ----------------------------------


def test_a_different_anchor_gives_a_different_logical_digest(tmp_path):
    pinned = seeded(tmp_path, "pinned.duckdb", DEMO_AS_OF)
    moved = seeded(tmp_path, "moved.duckdb", OTHER_AS_OF)

    assert logical_digest(pinned) != logical_digest(moved)
    assert export_digest(pinned) != export_digest(moved)
    assert last_order_date(pinned) == DEMO_AS_OF
    assert last_order_date(moved) == OTHER_AS_OF


def test_only_the_orders_move_with_the_anchor(tmp_path):
    pinned = seeded(tmp_path, "pinned.duckdb", DEMO_AS_OF)
    moved = seeded(tmp_path, "moved.duckdb", OTHER_AS_OF)

    def table_digest(db_path: Path, table: str) -> str:
        con = duckdb.connect(str(db_path), read_only=True)
        try:
            rows = con.execute(f"SELECT * FROM sales.{table} ORDER BY ALL").fetchall()
        finally:
            con.close()
        return hashlib.sha256(repr(rows).encode()).hexdigest()

    assert table_digest(pinned, "customers") == table_digest(moved, "customers")
    assert table_digest(pinned, "products") == table_digest(moved, "products")
    assert table_digest(pinned, "orders") != table_digest(moved, "orders")


# --- without an anchor the behaviour is unchanged -----------------------------------


def test_without_an_anchor_the_data_ends_today(tmp_path, monkeypatch):
    monkeypatch.delenv(AS_OF_ENV, raising=False)
    before = date.today()
    db_path = seeded(tmp_path, "today.duckdb")
    after = date.today()

    assert resolve_as_of() in {before, after}
    assert last_order_date(db_path) in {before, after}


def test_the_environment_variable_pins_the_anchor(tmp_path, monkeypatch):
    monkeypatch.setenv(AS_OF_ENV, OTHER_AS_OF.isoformat())
    db_path = seeded(tmp_path, "env.duckdb")

    assert resolve_as_of() == OTHER_AS_OF
    assert last_order_date(db_path) == OTHER_AS_OF
    assert logical_digest(db_path) == logical_digest(seeded(tmp_path, "explicit.duckdb", OTHER_AS_OF))


def test_an_explicit_anchor_beats_the_environment_variable(tmp_path, monkeypatch):
    monkeypatch.setenv(AS_OF_ENV, OTHER_AS_OF.isoformat())
    db_path = seeded(tmp_path, "explicit.duckdb", DEMO_AS_OF)

    assert resolve_as_of(DEMO_AS_OF) == DEMO_AS_OF
    assert last_order_date(db_path) == DEMO_AS_OF


def test_a_malformed_environment_variable_is_rejected(monkeypatch):
    monkeypatch.setenv(AS_OF_ENV, "24/12/2026")

    with pytest.raises(ValueError, match=AS_OF_ENV):
        resolve_as_of()


# --- the digest covers views, and export paths are safe ---------------------------


def test_logical_digest_includes_views(tmp_path):
    first = seeded(tmp_path, "first.duckdb", DEMO_AS_OF)
    second = seeded(tmp_path, "second.duckdb", DEMO_AS_OF)
    assert logical_digest(first) == logical_digest(second)

    con = duckdb.connect(str(second))
    try:
        con.execute(
            "CREATE VIEW sales.recent_orders AS "
            "SELECT id, order_date FROM sales.orders WHERE order_date >= DATE '2026-12-01'"
        )
    finally:
        con.close()
    assert logical_digest(first) != logical_digest(second)


def test_export_digest_handles_a_single_quote_in_the_target_path(tmp_path):
    db_path = seeded(tmp_path, "demo.duckdb", DEMO_AS_OF)
    assert export_digest(db_path, into=tmp_path / "it's here") == export_digest(db_path)


def test_export_digest_rejects_a_non_empty_target_directory(tmp_path):
    db_path = seeded(tmp_path, "demo.duckdb", DEMO_AS_OF)
    target = tmp_path / "export"
    target.mkdir()
    (target / "stale.txt").write_text("old", encoding="utf-8")

    with pytest.raises(ValueError, match="empty"):
        export_digest(db_path, into=target)


@pytest.mark.parametrize("raw", ["20261224", "2026-W52-4"])
def test_an_iso_shortcut_is_not_a_yyyy_mm_dd_anchor(monkeypatch, raw):
    monkeypatch.setenv(AS_OF_ENV, raw)

    with pytest.raises(ValueError, match="YYYY-MM-DD"):
        resolve_as_of()


# --- what must not be used as the identity -----------------------------------------


def test_the_file_sha256_differs_for_the_same_logical_content(tmp_path):
    """Why the file hash is banned as a snapshot identity."""
    first = seeded(tmp_path, "first.duckdb", DEMO_AS_OF)
    second = seeded(tmp_path, "second.duckdb", DEMO_AS_OF)

    assert file_sha256(first) != file_sha256(second)
    assert logical_digest(first) == logical_digest(second)


# --- every automated entry point pins the anchor -----------------------------------


def test_the_shared_fixture_pins_the_anchor(env):
    assert last_order_date(env.path) == DEMO_AS_OF


def test_the_end_to_end_server_pins_the_anchor(tmp_path):
    repo = tmp_path / "repo"
    (repo / "web" / "dist").mkdir(parents=True)
    (repo / "web" / "dist" / "index.html").write_text("<html></html>", encoding="utf-8")
    (repo / "agents" / "sales").mkdir(parents=True)
    (repo / "agents" / "sales" / "agent.yaml").write_bytes(
        (serve.REPO / "agents" / "sales" / "agent.yaml").read_bytes()
    )
    (repo / "config").mkdir()
    (repo / "config" / "users.yaml").write_bytes((serve.REPO / "config" / "users.yaml").read_bytes())

    root = tmp_path / "root"
    serve.build_app(root, repo=repo)

    assert last_order_date(root / "demo.duckdb") == DEMO_AS_OF
