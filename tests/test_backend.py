import duckdb
import pytest

from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import DEMO_AS_OF, seed_demo_db


@pytest.fixture
def backend(tmp_path):
    path = tmp_path / "demo.duckdb"
    seed_demo_db(path, today=DEMO_AS_OF)
    return DuckDbBackend(path, timeout_s=5.0)


def test_seed_creates_three_tables(backend):
    tables = backend.tables()
    assert set(tables) == {"sales.customers", "sales.orders", "sales.products"}
    assert [c.name for c in tables["sales.customers"].columns] == [
        "id",
        "name",
        "region",
        "phone",
        "tier",
    ]
    assert tables["sales.customers"].comment
    assert tables["sales.customers"].columns[2].comment


def test_execute_returns_rows(backend):
    rs = backend.execute(
        "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1 ORDER BY 1"
    )
    assert rs.columns == ["region", "n"]
    assert sum(r[1] for r in rs.rows) == 200


def test_read_only_connection_blocks_writes(backend):
    with pytest.raises(duckdb.Error):
        backend.execute("DELETE FROM sales.orders")


def test_timeout_interrupts(backend):
    slow = DuckDbBackend(backend.path, timeout_s=0.2)
    with pytest.raises(TimeoutError):
        slow.execute("SELECT COUNT(*) FROM range(100000000000)")
