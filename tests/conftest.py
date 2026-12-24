from pathlib import Path
from types import SimpleNamespace

import pytest

from genie.agents.definition import load_agent
from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import seed_demo_db
from genie.config.settings import Settings
from genie.policy.store import PolicyStore
from genie.runtime.services import Services


@pytest.fixture
def env(tmp_path):
    """A seeded demo database plus the sales agent, the shipped policy and services."""
    path = tmp_path / "demo.duckdb"
    seed_demo_db(path)
    backend = DuckDbBackend(path)
    catalog = backend.tables()
    agent = load_agent("agents/sales/agent.yaml", catalog)
    policy = PolicyStore.from_file("config/users.yaml")
    settings = Settings(
        minimax_api_key="test-key",
        minimax_base_url="https://example.test/v1",
        model="fake-model",
        db_path=path,
        agents_dir=Path("agents"),
        users_file=Path("config/users.yaml"),
    )
    services = Services(
        settings=settings, backend=backend, catalog=catalog, policy=policy
    )
    return SimpleNamespace(
        path=path,
        backend=backend,
        catalog=catalog,
        agent=agent,
        policy=policy,
        settings=settings,
        services=services,
    )
