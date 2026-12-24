import shutil
from pathlib import Path

import pytest
from langchain_core.messages import AIMessage
from typer.testing import CliRunner

from genie import cli
from genie.cli import app
from tests.fake_model import ScriptedChatModel
from tests.test_runtime import run_sql_call

runner = CliRunner()
ROOT = Path(__file__).resolve().parents[1]
BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"


@pytest.fixture
def project(tmp_path, monkeypatch):
    """An isolated project directory with the real agent and policy files."""
    monkeypatch.chdir(tmp_path)
    monkeypatch.setenv("MINIMAX_API_KEY", "k")
    shutil.copytree(ROOT / "agents", tmp_path / "agents")
    shutil.copytree(ROOT / "config", tmp_path / "config")
    return tmp_path


def test_seed_then_agents(project):
    result = runner.invoke(app, ["seed"])
    assert result.exit_code == 0
    assert (project / "data" / "demo.duckdb").exists()

    result = runner.invoke(app, ["agents"])
    assert result.exit_code == 0
    assert "sales" in result.stdout


def test_commands_fail_clearly_without_a_database(project):
    result = runner.invoke(app, ["agents"])
    assert result.exit_code == 1
    assert "genie seed" in result.output


def test_missing_api_key_is_reported_without_a_traceback(project, monkeypatch):
    monkeypatch.delenv("MINIMAX_API_KEY")
    result = runner.invoke(app, ["agents"])
    assert result.exit_code == 1
    assert "MINIMAX_API_KEY" in result.output
    assert "Traceback" not in result.output


def test_ask_prints_answer_sql_and_rows(project, monkeypatch):
    runner.invoke(app, ["seed"])
    model = ScriptedChatModel(
        replies=[run_sql_call(BY_REGION), AIMessage(content="共 200 个客户")]
    )
    monkeypatch.setattr(cli, "build_model", lambda settings: model)
    result = runner.invoke(app, ["ask", "sales", "各地区客户数", "--user", "bob"])
    assert result.exit_code == 0
    assert "共 200 个客户" in result.stdout
    assert "SELECT" in result.stdout
    assert "east" in result.stdout and "west" not in result.stdout


def test_ask_reports_an_unknown_agent(project, monkeypatch):
    runner.invoke(app, ["seed"])
    monkeypatch.setattr(cli, "build_model", lambda settings: ScriptedChatModel())
    result = runner.invoke(app, ["ask", "nope", "问题"])
    assert result.exit_code == 1
    assert "nope" in result.output


def test_evaluate_exits_non_zero_below_the_threshold(project, monkeypatch):
    runner.invoke(app, ["seed"])
    wrong = "SELECT COUNT(*) AS n FROM sales.orders"
    replies = []
    for _ in range(8):
        replies += [run_sql_call(wrong), AIMessage(content="done")]
    monkeypatch.setattr(cli, "build_model", lambda settings: ScriptedChatModel(replies=replies))

    result = runner.invoke(app, ["evaluate", "sales", "--min-accuracy", "1.0"])
    assert result.exit_code == 1
    assert "accuracy: 0% (0/8)" in result.stdout
