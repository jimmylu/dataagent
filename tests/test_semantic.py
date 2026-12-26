import pytest

from genie.agents.definition import load_agent
from genie.agents.registry import AgentRegistry
from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import DEMO_AS_OF, seed_demo_db
from genie.semantic.context import select_context
from tests.agents_dir import agents_dir_with_sales_only


@pytest.fixture
def catalog(tmp_path):
    path = tmp_path / "demo.duckdb"
    seed_demo_db(path, today=DEMO_AS_OF)
    return DuckDbBackend(path).tables()


def test_load_agent_validates_tables(tmp_path, catalog):
    (tmp_path / "agent.yaml").write_text(
        """
id: sales
name: 销售
description: 销售域
tables: [sales.orders, sales.nope]
""",
        encoding="utf-8",
    )
    with pytest.raises(ValueError, match="sales.nope"):
        load_agent(tmp_path / "agent.yaml", catalog)


def test_load_agent_rejects_undeclared_trusted_asset_parameter(tmp_path, catalog):
    (tmp_path / "agent.yaml").write_text(
        """
id: sales
name: 销售
description: 销售域
tables: [sales.orders]
trusted_assets:
  - name: top_n
    description: 前 n 笔订单
    parameters: []
    sql: SELECT id FROM sales.orders ORDER BY id LIMIT :n
""",
        encoding="utf-8",
    )
    with pytest.raises(ValueError, match="top_n"):
        load_agent(tmp_path / "agent.yaml", catalog)


def test_load_agent_rejects_example_sql_outside_agent_tables(tmp_path, catalog):
    (tmp_path / "agent.yaml").write_text(
        """
id: sales
name: 销售
description: 销售域
tables: [sales.orders]
example_sql:
  - question: 员工数
    sql: SELECT COUNT(*) FROM hr.employees
""",
        encoding="utf-8",
    )
    with pytest.raises(ValueError):
        load_agent(tmp_path / "agent.yaml", catalog)


def test_context_selects_relevant_tables_and_examples(catalog):
    agent = load_agent("agents/sales/agent.yaml", catalog)
    block = select_context(agent, catalog, "最近 30 天各品类的销售额")
    assert "sales.products" in block
    assert "sales.orders" in block
    assert "category" in block


def test_context_drops_unrelated_tables_when_over_the_cap(catalog):
    agent = load_agent("agents/sales/agent.yaml", catalog)
    block = select_context(agent, catalog, "最近 30 天各品类的销售额", max_tables=1)
    tables_section = block.split("## ")[1]
    assert "sales.products" in tables_section
    assert "sales.customers" not in tables_section
    assert "## 表间关系" not in block


def test_registry_lists_agents(tmp_path):
    registry = AgentRegistry.load(agents_dir_with_sales_only(tmp_path / "agents"))
    assert [a.id for a in registry.list()] == ["sales"]


def test_registry_rejects_unknown_agent():
    with pytest.raises(KeyError):
        AgentRegistry.load("agents").get("nope")
