from pathlib import Path
from types import SimpleNamespace

import pytest

from genie.agents.definition import load_agent
from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import DEMO_AS_OF, seed_demo_db
from genie.config.settings import Settings
from genie.policy.store import PolicyStore
from genie.runtime.services import Services
from tests.agents_dir import agents_dir_with_sales_only


@pytest.fixture
def env(tmp_path):
    """A seeded demo database plus the sales agent, the shipped policy and services."""
    path = tmp_path / "demo.duckdb"
    # A pinned anchor: the fixture's data must not move with the day a run happens on.
    seed_demo_db(path, today=DEMO_AS_OF)
    backend = DuckDbBackend(path)
    catalog = backend.tables()
    agents_dir = agents_dir_with_sales_only(tmp_path / "agents")
    agent = load_agent(agents_dir / "sales" / "agent.yaml", catalog)
    policy = PolicyStore.from_file("config/users.yaml")
    settings = Settings(
        minimax_api_key="test-key",
        minimax_base_url="https://example.test/v1",
        model="fake-model",
        db_path=path,
        agents_dir=agents_dir,
        users_file=Path("config/users.yaml"),
    )
    services = Services(
        settings=settings, backend=backend, catalog=catalog, policy=policy
    )
    return SimpleNamespace(
        path=path,
        workspace=tmp_path / "workspace",
        backend=backend,
        catalog=catalog,
        agent=agent,
        policy=policy,
        settings=settings,
        services=services,
    )
