import json

from langchain.tools import ToolRuntime

from genie.agents.definition import TrustedAsset, TrustedAssetParam
from genie.runtime.context import GenieContext
from genie.tools.sql_tools import _bind_params, build_tools


def call(tool, context, **kwargs):
    runtime = ToolRuntime(
        state={},
        context=context,
        config={},
        stream_writer=None,
        tool_call_id="t",
        store=None,
        tools=[],
    )
    return tool.func(runtime=runtime, **kwargs)


def tools_of(env):
    return {t.name: t for t in build_tools(env.agent, env.catalog, env.backend, env.policy)}


def test_tools_are_exactly_the_three_sql_tools(env):
    assert sorted(tools_of(env)) == ["describe_table", "run_sql", "run_trusted_asset"]


def test_run_sql_applies_user_policy(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="bob", mode="chat")
    out = json.loads(call(tools["run_sql"], ctx, sql="SELECT region, phone FROM sales.customers"))
    assert {r["region"] for r in out["rows"]} == {"east"}
    assert {r["phone"] for r in out["rows"]} == {"***"}
    assert out["row_count"] == len(out["rows"])
    assert ctx.artifacts[-1].sql.startswith("SELECT")
    assert ctx.artifacts[-1].columns == ["region", "phone"]


def test_run_sql_for_alice_has_no_filter(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = json.loads(call(tools["run_sql"], ctx, sql="SELECT COUNT(*) AS n FROM sales.customers"))
    assert out["rows"] == [{"n": 200}]


def test_policy_holds_for_cte_and_subquery_shapes(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="bob", mode="chat")
    cte = json.loads(
        call(
            tools["run_sql"],
            ctx,
            sql="WITH c AS (SELECT * FROM sales.customers) SELECT region, COUNT(*) AS n FROM c GROUP BY 1",
        )
    )
    assert {r["region"] for r in cte["rows"]} == {"east"}
    expected = json.loads(
        call(
            tools["run_sql"],
            ctx,
            sql="SELECT COUNT(*) AS n FROM sales.orders o JOIN sales.customers c ON o.customer_id = c.id",
        )
    )
    in_subquery = json.loads(
        call(
            tools["run_sql"],
            ctx,
            sql="SELECT COUNT(*) AS n FROM sales.orders o WHERE o.customer_id IN (SELECT id FROM sales.customers)",
        )
    )
    assert in_subquery["rows"] == expected["rows"]
    bare_orders = json.loads(call(tools["run_sql"], ctx, sql="SELECT SUM(amount) AS total FROM sales.orders"))
    joined_total = json.loads(
        call(
            tools["run_sql"],
            ctx,
            sql="SELECT SUM(o.amount) AS total FROM sales.orders o JOIN sales.customers c ON o.customer_id = c.id",
        )
    )
    assert bare_orders["rows"] == joined_total["rows"]


def test_run_sql_rejects_unauthorized_table(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="bob", mode="chat")
    out = call(tools["run_sql"], ctx, sql="SELECT * FROM hr.salaries")
    assert out.startswith("ERROR:") and "not available" in out
    assert ctx.artifacts == []


def test_run_sql_rejects_writes(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = call(tools["run_sql"], ctx, sql="DELETE FROM sales.orders")
    assert out.startswith("ERROR: only SELECT")
    assert ctx.artifacts == []


def test_run_sql_reports_database_errors_without_raising(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = call(tools["run_sql"], ctx, sql="SELECT nope FROM sales.orders")
    assert out.startswith("ERROR: database rejected the query")
    assert ctx.artifacts == []


def test_run_sql_rejects_unknown_user(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="mallory", mode="chat")
    assert call(tools["run_sql"], ctx, sql="SELECT 1 FROM sales.orders") == "ERROR: unknown user"


def test_describe_table(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = call(tools["describe_table"], ctx, table="sales.customers")
    assert "region" in out and "所属大区" in out


def test_describe_table_rejects_unknown_table(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = call(tools["describe_table"], ctx, table="hr.salaries")
    assert out.startswith("ERROR: unknown table")


def test_trusted_asset(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = json.loads(call(tools["run_trusted_asset"], ctx, name="top_customers", params={"n": 3}))
    assert len(out["rows"]) == 3
    assert out["columns"] == ["name", "net_sales"]


def test_trusted_asset_applies_user_policy(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="bob", mode="chat")
    out = json.loads(call(tools["run_trusted_asset"], ctx, name="top_customers", params={"n": 5}))
    names = {r["name"] for r in out["rows"]}
    east = json.loads(call(tools["run_sql"], ctx, sql="SELECT name FROM sales.customers"))
    assert names <= {r["name"] for r in east["rows"]}


def test_trusted_asset_rejects_unknown_params(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    assert call(tools["run_trusted_asset"], ctx, name="nope", params={}).startswith("ERROR: unknown trusted asset")
    out = call(tools["run_trusted_asset"], ctx, name="top_customers", params={"n": 3, "x": 1})
    assert out.startswith("ERROR: unknown parameters")
    out = call(tools["run_trusted_asset"], ctx, name="top_customers", params={})
    assert out.startswith("ERROR: missing parameter")
    assert ctx.artifacts == []


def test_trusted_asset_parameters_are_type_checked(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = call(
        tools["run_trusted_asset"], ctx, name="top_customers", params={"n": "3; DROP TABLE sales.orders"}
    )
    assert out == "ERROR: parameter n must be integer"
    assert ctx.artifacts == []
    still_there = json.loads(call(tools["run_sql"], ctx, sql="SELECT COUNT(*) AS n FROM sales.orders"))
    assert still_there["rows"] == [{"n": 800}]


def test_trusted_asset_accepts_a_whole_number_written_as_text_or_float(env):
    """Models often send "3" or 3.0 for an integer parameter; both mean 3."""
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    expected = json.loads(call(tools["run_trusted_asset"], ctx, name="top_customers", params={"n": 3}))
    for value in ("3", " 3 ", 3.0, "+3"):
        out = json.loads(call(tools["run_trusted_asset"], ctx, name="top_customers", params={"n": value}))
        assert out["rows"] == expected["rows"], value


def test_trusted_asset_still_rejects_what_is_not_a_whole_number(env):
    tools = tools_of(env)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    for value in ("3.5", 3.5, "three", "", True, None, "3; DROP TABLE sales.orders", "1e3"):
        out = call(tools["run_trusted_asset"], ctx, name="top_customers", params={"n": value})
        assert out == "ERROR: parameter n must be integer", value
    assert ctx.artifacts == []


def test_number_parameters_accept_numbers_written_as_text():
    asset = TrustedAsset(
        name="by_amount",
        description="",
        parameters=[TrustedAssetParam(name="floor", type="number")],
        sql="SELECT 1 WHERE 1 = :floor",
    )
    assert _bind_params(asset, {"floor": "1.5"}) == {"floor": 1.5}
    assert _bind_params(asset, {"floor": 2}) == {"floor": 2}
    for value in ("abc", True, None, "nan", "inf"):
        assert _bind_params(asset, {"floor": value}) == "ERROR: parameter floor must be number", value


def test_tools_honour_the_row_limit_they_are_built_with(env):
    tools = {
        t.name: t
        for t in build_tools(env.agent, env.catalog, env.backend, env.policy, max_rows=5)
    }
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = json.loads(call(tools["run_sql"], ctx, sql="SELECT id FROM sales.orders"))
    assert out["row_count"] == 5
