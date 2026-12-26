import io
import shutil
from pathlib import Path

import pytest
from langchain_core.messages import AIMessage
from rich.console import Console

from genie.agents.definition import load_agent
from genie.backends.seed import DEMO_AS_OF, seed_demo_db
from genie.session.loop import Session, run_turn
from genie.session.render import Renderer
from genie.session.startup import DEFAULT_USER, StartupError, prepare_services
from tests.agents_dir import agents_dir_with_sales_only
from tests.fake_model import ScriptedChatModel
from tests.test_runtime import run_sql_call

ROOT = Path(__file__).resolve().parents[1]
CONTACTS = "SELECT region, COUNT(*) AS n, MIN(phone) AS phone FROM sales.customers GROUP BY region"


@pytest.fixture
def project(tmp_path, monkeypatch):
    """An isolated project directory: real agent and policy files, a key in .env."""
    monkeypatch.delenv("MINIMAX_API_KEY", raising=False)
    agents_dir_with_sales_only(tmp_path / "agents")
    shutil.copytree(ROOT / "config", tmp_path / "config")
    (tmp_path / ".env").write_text("MINIMAX_API_KEY=test-key\n", encoding="utf-8")
    return tmp_path


def seeded(project: Path) -> Path:
    path = project / "data" / "demo.duckdb"
    seed_demo_db(path, today=DEMO_AS_OF)
    return path


def ask(project: Path, user_id: str) -> str:
    """Run one turn as user_id through a session built from startup services."""
    services, user_id = prepare_services(project, user_id=user_id)
    agent = load_agent(project / "agents" / "sales" / "agent.yaml", services.catalog)
    model = ScriptedChatModel(replies=[run_sql_call(CONTACTS), AIMessage(content="ok")])
    session = Session(
        entry="agent", services=services, model=model, user_id=user_id, agent=agent
    )
    buf = io.StringIO()
    renderer = Renderer(
        console=Console(file=buf, width=120, force_terminal=False, no_color=True)
    )
    run_turn(session, "各地区联系电话", renderer)
    return buf.getvalue()


# --- 启动检查 ---


def test_missing_api_key_explains_how_to_configure(project):
    (project / ".env").write_text("", encoding="utf-8")
    with pytest.raises(StartupError) as excinfo:
        prepare_services(project)
    message = str(excinfo.value)
    assert "MINIMAX_API_KEY" in message and ".env.example" in message


def test_missing_database_suggests_seed(project):
    with pytest.raises(StartupError) as excinfo:
        prepare_services(project)
    assert "genie seed" in str(excinfo.value)


def test_unknown_user_lists_the_known_users(project):
    seeded(project)
    with pytest.raises(StartupError) as excinfo:
        prepare_services(project, user_id="mallory")
    message = str(excinfo.value)
    assert "mallory" in message and "alice" in message and "bob" in message


# --- 身份 ---


def test_default_user_is_alice(project):
    seeded(project)
    _, user_id = prepare_services(project)
    assert user_id == DEFAULT_USER == "alice"


def test_bob_sees_only_east_with_masked_phone(project):
    seeded(project)
    out = ask(project, "bob")
    assert "east" in out and "west" not in out
    assert "***" in out


def test_alice_sees_every_region_unmasked(project):
    seeded(project)
    out = ask(project, DEFAULT_USER)
    assert "east" in out and "west" in out
    assert "***" not in out
