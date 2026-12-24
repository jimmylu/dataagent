from types import SimpleNamespace

import pytest

from genie.agents.definition import load_agent
from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import seed_demo_db
from genie.policy.store import PolicyStore


@pytest.fixture
def env(tmp_path):
    """A seeded demo database plus the sales agent and the shipped policy."""
    path = tmp_path / "demo.duckdb"
    seed_demo_db(path)
    backend = DuckDbBackend(path)
    catalog = backend.tables()
    return SimpleNamespace(
        path=path,
        backend=backend,
        catalog=catalog,
        agent=load_agent("agents/sales/agent.yaml", catalog),
        policy=PolicyStore.from_file("config/users.yaml"),
    )
