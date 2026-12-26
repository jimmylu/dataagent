import json

import pytest

from genie.agents.definition import AgentInvalid, load_agent, validate_agent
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


def _definition_with_joins(joins: str, tables: str = "[sales.orders, sales.customers]") -> str:
    return f"""
id: sales
name: 销售
description: 销售域
tables: {tables}
knowledge_store:
  joins:
{joins}
"""


@pytest.mark.parametrize(
    "joins",
    [
        "  - {left: sales.orders.customer_id, right: sales.customers.id}",
        "  - {left: sales.orders, right: sales.customers}",
    ],
    ids=["table.column", "table-only"],
)
def test_load_agent_accepts_joins_over_the_agents_tables(tmp_path, catalog, joins):
    (tmp_path / "agent.yaml").write_text(_definition_with_joins(joins), encoding="utf-8")
    agent = load_agent(tmp_path / "agent.yaml", catalog)
    assert len(agent.knowledge_store.joins) == 1


def test_load_agent_rejects_join_table_outside_agent_tables(tmp_path, catalog):
    (tmp_path / "agent.yaml").write_text(
        _definition_with_joins(
            "  - {left: sales.orders.customer_id, right: sales.customers.id}",
            tables="[sales.orders]",
        ),
        encoding="utf-8",
    )
    with pytest.raises(AgentInvalid) as excinfo:
        load_agent(tmp_path / "agent.yaml", catalog)
    assert excinfo.value.errors == [
        {
            "loc": ["knowledge_store", "joins", 0, "right"],
            "message": "关联关系引用了 agent 之外的表：sales.customers",
            "type": "value_error",
        }
    ]


def test_load_agent_rejects_join_column_missing_from_catalog(tmp_path, catalog):
    (tmp_path / "agent.yaml").write_text(
        _definition_with_joins("  - {left: sales.orders.nope, right: sales.customers.id}"),
        encoding="utf-8",
    )
    with pytest.raises(AgentInvalid) as excinfo:
        load_agent(tmp_path / "agent.yaml", catalog)
    assert excinfo.value.errors == [
        {
            "loc": ["knowledge_store", "joins", 0, "left"],
            "message": "列不存在：sales.orders.nope",
            "type": "value_error",
        }
    ]


@pytest.mark.parametrize(
    "side",
    ["", "sales..id", "sales.orders.id.extra", "sales.orders .id", "sales orders.id"],
)
def test_load_agent_rejects_malformed_join_side(tmp_path, catalog, side):
    (tmp_path / "agent.yaml").write_text(
        _definition_with_joins(f"  - {{left: {json.dumps(side)}, right: sales.customers.id}}"),
        encoding="utf-8",
    )
    with pytest.raises(AgentInvalid) as excinfo:
        load_agent(tmp_path / "agent.yaml", catalog)
    assert excinfo.value.errors == [
        {
            "loc": ["knowledge_store", "joins", 0, "left"],
            "message": f"关联关系格式不对：{side}（应为 <表> 或 <表>.<列>）",
            "type": "value_error",
        }
    ]


@pytest.mark.parametrize(
    "knowledge_store",
    ["", "knowledge_store: {}\n", "knowledge_store:\n  joins: []\n"],
    ids=["absent", "empty", "no-joins"],
)
def test_load_agent_without_joins_is_unchanged(tmp_path, catalog, knowledge_store):
    (tmp_path / "agent.yaml").write_text(
        f"""
id: sales
name: 销售
description: 销售域
tables: [sales.orders]
{knowledge_store}""",
        encoding="utf-8",
    )
    agent = load_agent(tmp_path / "agent.yaml", catalog)
    assert agent.knowledge_store.joins == []


def test_validate_agent_without_catalog_skips_join_checks():
    agent = validate_agent(
        {
            "id": "sales",
            "name": "销售",
            "description": "销售域",
            "tables": ["sales.orders"],
            "knowledge_store": {"joins": [{"left": "sales.orders.nope", "right": "hr.employees"}]},
        }
    )
    assert agent.knowledge_store.joins[0].left == "sales.orders.nope"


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
