import shutil
from datetime import date
from pathlib import Path

import duckdb
import pytest
from langchain_core.messages import AIMessage
from typer.testing import CliRunner

from genie import cli
from genie.backends.seed import AS_OF_ENV, DEMO_AS_OF
from genie.cli import app
from tests.agents_dir import agents_dir_with_sales_only
from tests.fake_model import ScriptedChatModel
from tests.test_one import task_call
from tests.test_runtime import run_sql_call
from tests.test_session_stream import asset_call

runner = CliRunner()
ROOT = Path(__file__).resolve().parents[1]
BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"
CONTACTS = "SELECT region, COUNT(*) AS n, MIN(phone) AS phone FROM sales.customers GROUP BY region"
ONE_REPLIES = [
    task_call(),
    run_sql_call(BY_REGION),
    AIMessage(content="子答案"),
    AIMessage(content="汇总"),
]


@pytest.fixture
def project(tmp_path, monkeypatch):
    """An isolated project directory with the real agent and policy files."""
    monkeypatch.chdir(tmp_path)
    monkeypatch.setenv("MINIMAX_API_KEY", "k")
    # Pin the data anchor so a CLI test never sees a different day's orders.
    monkeypatch.setenv(AS_OF_ENV, DEMO_AS_OF.isoformat())
    agents_dir_with_sales_only(tmp_path / "agents")
    shutil.copytree(ROOT / "config", tmp_path / "config")
    return tmp_path


def test_seed_then_agents(project):
    result = runner.invoke(app, ["seed"])
    assert result.exit_code == 0
    assert (project / "data" / "demo.duckdb").exists()

    result = runner.invoke(app, ["agents"])
    assert result.exit_code == 0
    assert "sales" in result.stdout


def test_seed_takes_an_explicit_anchor(project):
    result = runner.invoke(app, ["seed", "--as-of", "2026-12-24"])
    assert result.exit_code == 0
    assert "as of 2026-12-24" in result.stdout

    con = duckdb.connect(str(project / "data" / "demo.duckdb"), read_only=True)
    try:
        row = con.execute("SELECT MAX(order_date) FROM sales.orders").fetchone()
        assert row[0] == date(2026, 12, 24)
    finally:
        con.close()


def test_seed_reads_the_anchor_from_the_environment(project, monkeypatch):
    monkeypatch.setenv(AS_OF_ENV, "2026-12-25")
    result = runner.invoke(app, ["seed"])
    assert result.exit_code == 0
    assert "as of 2026-12-25" in result.stdout

    con = duckdb.connect(str(project / "data" / "demo.duckdb"), read_only=True)
    try:
        row = con.execute("SELECT MAX(order_date) FROM sales.orders").fetchone()
        assert row[0] == date(2026, 12, 25)
    finally:
        con.close()


def test_seed_rejects_a_malformed_anchor(project):
    result = runner.invoke(app, ["seed", "--as-of", "24/12/2026"])
    assert result.exit_code == 1
    assert "Traceback" not in result.output
    assert not (project / "data" / "demo.duckdb").exists()


@pytest.mark.parametrize("raw", ["20261224", "2026-W52-4"])
def test_seed_rejects_iso_forms_that_are_not_yyyy_mm_dd(project, raw):
    result = runner.invoke(app, ["seed", "--as-of", raw])
    assert result.exit_code == 1
    assert "YYYY-MM-DD" in result.output
    assert "Traceback" not in result.output
    assert not (project / "data" / "demo.duckdb").exists()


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
    monkeypatch.setattr(
        cli, "build_model", lambda settings: ScriptedChatModel(replies=replies)
    )

    result = runner.invoke(app, ["evaluate", "sales", "--min-accuracy", "1.0"])
    assert result.exit_code == 1
    assert "accuracy: 0% (0/8)" in result.stdout


# --- 4.1 交互入口 ---


def seeded(project) -> None:
    assert runner.invoke(app, ["seed"]).exit_code == 0


def use_model(monkeypatch, replies):
    model = ScriptedChatModel(replies=replies)
    monkeypatch.setattr(cli, "build_model", lambda settings: model)
    return model


def add_ops_agent(project) -> None:
    """A second agent, so that a user has more than one to choose from."""
    path = project / "agents" / "ops" / "agent.yaml"
    path.parent.mkdir()
    path.write_text(
        "id: ops\nname: 运营分析\ndescription: 订单履约与运营指标\ntables:\n  - sales.orders\n",
        encoding="utf-8",
    )


def test_home_lists_one_and_the_accessible_agents(project, monkeypatch):
    seeded(project)
    use_model(monkeypatch, [])
    result = runner.invoke(app, [], input="q\n")
    assert result.exit_code == 0
    assert "Genie One" in result.output
    assert "sales" in result.output and "销售分析" in result.output


def test_home_choice_enters_a_one_session(project, monkeypatch):
    seeded(project)
    model = use_model(monkeypatch, ONE_REPLIES)
    result = runner.invoke(app, [], input="1\n各地区客户数\n/exit\n")
    assert result.exit_code == 0
    assert "命中 agent" in result.output and "销售分析" in result.output
    assert "汇总" in result.output
    assert model.call_count == 4


def test_a_trusted_asset_call_shows_its_name_params_and_sql(project, monkeypatch):
    seeded(project)
    use_model(
        monkeypatch,
        [task_call(), asset_call(), AIMessage(content="子答案"), AIMessage(content="汇总")],
    )
    result = runner.invoke(app, [], input="1\n前 3 个客户\n/exit\n")
    assert result.exit_code == 0
    assert "运行可信资产：top_customers" in result.output
    assert "n=3" in result.output
    assert "SELECT c.name, SUM(o.amount - o.discount) AS net_sales" in result.output


def test_home_quit_exits_successfully(project, monkeypatch):
    seeded(project)
    model = use_model(monkeypatch, [])
    result = runner.invoke(app, [], input="q\n")
    assert result.exit_code == 0
    assert model.call_count == 0


def test_home_ctrl_d_exits_successfully(project, monkeypatch):
    seeded(project)
    use_model(monkeypatch, [])
    result = runner.invoke(app, [], input="")
    assert result.exit_code == 0
    assert "Traceback" not in result.output


def test_home_rejects_an_invalid_choice_then_accepts(project, monkeypatch):
    seeded(project)
    use_model(monkeypatch, [])
    result = runner.invoke(app, [], input="9\nq\n")
    assert result.exit_code == 0
    assert "无效" in result.output


def test_one_subcommand_skips_the_home(project, monkeypatch):
    seeded(project)
    use_model(monkeypatch, ONE_REPLIES)
    result = runner.invoke(app, ["one"], input="各地区客户数\n/exit\n")
    assert result.exit_code == 0
    assert "请选择" not in result.output
    assert "命中 agent" in result.output and "汇总" in result.output


def test_agent_subcommand_enters_the_only_agent(project, monkeypatch):
    seeded(project)
    use_model(monkeypatch, [AIMessage(content="ok")])
    result = runner.invoke(app, ["agent"], input="问题\n/exit\n")
    assert result.exit_code == 0
    assert "请选择" not in result.output
    assert "sales/chat" in result.output and "ok" in result.output


def test_agent_subcommand_asks_which_agent_when_several(project, monkeypatch):
    seeded(project)
    add_ops_agent(project)
    use_model(monkeypatch, [AIMessage(content="ok")])
    result = runner.invoke(app, ["agent"], input="1\n问题\n/exit\n")
    assert result.exit_code == 0
    assert "请选择" in result.output
    assert "ops/chat" in result.output


def test_agent_subcommand_can_quit_the_choice(project, monkeypatch):
    seeded(project)
    add_ops_agent(project)
    model = use_model(monkeypatch, [])
    result = runner.invoke(app, ["agent"], input="q\n")
    assert result.exit_code == 0
    assert model.call_count == 0


def test_agent_subcommand_reports_no_accessible_agent(project, monkeypatch):
    seeded(project)
    model = use_model(monkeypatch, [])
    result = runner.invoke(app, ["agent", "--user", "dave"])
    assert result.exit_code == 1
    assert "dave" in result.output
    assert model.call_count == 0


def test_one_subcommand_reports_no_accessible_agent(project, monkeypatch):
    seeded(project)
    model = use_model(monkeypatch, [])
    result = runner.invoke(app, ["one", "--user", "dave"])
    assert result.exit_code == 1
    assert "dave" in result.output
    assert model.call_count == 0


def test_user_option_applies_to_the_session(project, monkeypatch):
    seeded(project)
    use_model(monkeypatch, [run_sql_call(CONTACTS), AIMessage(content="ok")])
    result = runner.invoke(
        app, ["agent", "--user", "bob"], input="各地区联系电话\n/exit\n"
    )
    assert result.exit_code == 0
    assert "bob" in result.output
    assert (
        "east" in result.output
        and "west" not in result.output
        and "***" in result.output
    )


def test_user_option_before_the_subcommand(project, monkeypatch):
    seeded(project)
    use_model(monkeypatch, [run_sql_call(CONTACTS), AIMessage(content="ok")])
    result = runner.invoke(
        app, ["--user", "bob", "agent"], input="各地区联系电话\n/exit\n"
    )
    assert result.exit_code == 0
    assert "east" in result.output and "west" not in result.output


def test_session_defaults_to_alice(project, monkeypatch):
    seeded(project)
    use_model(monkeypatch, [run_sql_call(CONTACTS), AIMessage(content="ok")])
    result = runner.invoke(app, ["agent"], input="各地区联系电话\n/exit\n")
    assert result.exit_code == 0
    assert "alice" in result.output
    assert (
        "east" in result.output
        and "west" in result.output
        and "***" not in result.output
    )


def test_session_entry_fails_without_a_database(project, monkeypatch):
    use_model(monkeypatch, [])
    result = runner.invoke(app, ["one"])
    assert result.exit_code == 1
    assert "genie seed" in result.output
    assert "Traceback" not in result.output


def test_session_entry_reports_an_unknown_user(project, monkeypatch):
    seeded(project)
    use_model(monkeypatch, [])
    result = runner.invoke(app, ["one", "--user", "mallory"])
    assert result.exit_code == 1
    assert "mallory" in result.output


def test_session_entry_reports_a_missing_api_key(project, monkeypatch):
    seeded(project)
    use_model(monkeypatch, [])
    monkeypatch.delenv("MINIMAX_API_KEY")
    result = runner.invoke(app, ["one"])
    assert result.exit_code == 1
    assert "MINIMAX_API_KEY" in result.output


def test_evaluate_takes_an_as_of_anchor(project, monkeypatch):
    seeded(project)
    wrong = "SELECT COUNT(*) AS n FROM sales.orders"
    replies = []
    for _ in range(8):
        replies += [run_sql_call(wrong), AIMessage(content="done")]
    model = use_model(monkeypatch, replies)
    result = runner.invoke(app, ["evaluate", "sales", "--as-of", "2026-12-24"])
    assert result.exit_code == 0
    assert "accuracy:" in result.stdout
    assert model.seen_system_prompts
    assert all(
        "当前日期：2026-12-24。数据截至该日，相对时间以它为准。" in prompt
        for prompt in model.seen_system_prompts
    )


def test_evaluate_refuses_when_the_data_anchor_differs(project, monkeypatch):
    seeded(project)

    def must_not_build(settings):
        raise AssertionError("the model must not be built before the anchor check")

    monkeypatch.setattr(cli, "build_model", must_not_build)
    result = runner.invoke(app, ["evaluate", "sales", "--as-of", "2026-12-25"])
    assert result.exit_code == 1
    assert "2026-12-24" in result.output
    assert "genie seed --as-of 2026-12-25" in result.output
    assert "Traceback" not in result.output


def test_evaluate_rejects_a_malformed_as_of(project):
    seeded(project)
    result = runner.invoke(app, ["evaluate", "sales", "--as-of", "24/12/2026"])
    assert result.exit_code == 1
    assert "YYYY-MM-DD" in result.output
    assert "Traceback" not in result.output
