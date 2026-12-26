from langchain_core.messages import AIMessage, HumanMessage, ToolMessage

from genie.agents.definition import TrustedAsset
from genie.one.router import build_router
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.session.events import (
    AgentSelected,
    DelegationFailed,
    SqlCall,
    SqlResult,
    TextDelta,
)
from genie.session.stream import TurnStream
from tests.fake_model import ScriptedChatModel
from tests.test_one import task_call
from tests.test_runtime import run_sql_call

BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"


def asset_call(name="top_customers", params=None):
    return AIMessage(
        content="",
        tool_calls=[
            {
                "name": "run_trusted_asset",
                "args": {"name": name, "params": {"n": 3} if params is None else params},
                "id": "a1",
            }
        ],
    )


def turn(compiled, context, agent_names=None, question="各地区客户数", agents=None):
    stream = TurnStream(
        compiled,
        [HumanMessage(question)],
        context,
        agent_names=agent_names,
        agents=agents,
    )
    return stream, list(stream)


def agent_turn(env, replies, user_id="bob"):
    model = ScriptedChatModel(replies=replies)
    compiled = build_agent(env.agent, "chat", env.services, model=model)
    return turn(
        compiled, GenieContext("sales", user_id, "chat"), agents={env.agent.id: env.agent}
    )


def router_turn(env, replies, user_id="bob"):
    model = ScriptedChatModel(replies=replies)
    context = GenieContext("one", user_id, "chat")
    compiled = build_router(env.services, model=model, context=context)
    return turn(
        compiled,
        context,
        agent_names={"sales": "销售分析"},
        agents={env.agent.id: env.agent},
    )


def test_agent_turn_yields_call_result_and_text(env):
    _, events = agent_turn(env, [run_sql_call(BY_REGION), AIMessage(content="共 52 个")])
    assert events[0] == SqlCall(tool="run_sql", sql=BY_REGION)
    assert isinstance(events[1], SqlResult)
    assert events[1].columns == ("region", "n")
    assert events[1].rows == ({"region": "east", "n": 52},)
    assert events[1].error is None
    assert events[2] == TextDelta("共 52 个")


def test_agent_turn_records_the_new_messages(env):
    stream, _ = agent_turn(env, [run_sql_call(BY_REGION), AIMessage(content="共 52 个")])
    assert [type(m) for m in stream.new_messages] == [AIMessage, ToolMessage, AIMessage]
    assert stream.new_messages[-1].content == "共 52 个"


def test_router_turn_reports_the_selected_agent_first(env):
    _, events = router_turn(
        env,
        [task_call(), run_sql_call(BY_REGION), AIMessage(content="子答案"), AIMessage(content="汇总")],
    )
    assert events[0] == AgentSelected(agent_id="sales", name="销售分析")
    assert isinstance(events[1], SqlCall) and isinstance(events[2], SqlResult)
    assert events[3:] == [TextDelta("子答案"), TextDelta("汇总")]


def test_router_turn_keeps_only_its_own_messages(env):
    stream, _ = router_turn(
        env,
        [task_call(), run_sql_call(BY_REGION), AIMessage(content="子答案"), AIMessage(content="汇总")],
    )
    assert [type(m) for m in stream.new_messages] == [AIMessage, ToolMessage, AIMessage]
    assert stream.new_messages[-1].content == "汇总"


def test_text_is_not_duplicated(env):
    _, events = router_turn(
        env,
        [task_call(), run_sql_call(BY_REGION), AIMessage(content="子答案"), AIMessage(content="汇总")],
    )
    assert "".join(e.text for e in events if isinstance(e, TextDelta)) == "子答案汇总"


def test_unknown_subagent_reports_a_failed_delegation(env):
    _, events = router_turn(
        env, [task_call(subagent_type="nope"), AIMessage(content="无法委派")]
    )
    assert events[0] == DelegationFailed(agent_id="nope")
    assert not any(isinstance(e, (AgentSelected, SqlCall, SqlResult)) for e in events)
    assert "".join(e.text for e in events if isinstance(e, TextDelta)) == "无法委派"


def test_router_reply_without_delegation_has_no_hit(env):
    _, events = router_turn(env, [AIMessage(content="我无法回答这个问题")])
    assert not any(isinstance(e, (AgentSelected, DelegationFailed)) for e in events)
    assert "".join(e.text for e in events if isinstance(e, TextDelta)) == "我无法回答这个问题"


def test_trusted_asset_call_and_result(env):
    _, events = agent_turn(env, [asset_call(), AIMessage(content="ok")], user_id="alice")
    assert events[0] == SqlCall(
        tool="run_trusted_asset",
        sql=env.agent.trusted_assets[0].sql,
        asset="top_customers",
        params={"n": 3},
    )
    assert isinstance(events[1], SqlResult)
    assert events[1].columns == ("name", "net_sales")
    assert len(events[1].rows) == 3


def test_a_delegated_agents_trusted_asset_call_carries_that_agents_sql(env):
    _, events = router_turn(
        env,
        [task_call(), asset_call(), AIMessage(content="子答案"), AIMessage(content="汇总")],
    )
    assert events[0] == AgentSelected(agent_id="sales", name="销售分析")
    assert events[1] == SqlCall(
        tool="run_trusted_asset",
        sql=env.agent.trusted_assets[0].sql,
        asset="top_customers",
        params={"n": 3},
    )


def test_an_unknown_trusted_asset_is_reported_without_sql(env):
    _, events = agent_turn(env, [asset_call(name="nope"), AIMessage(content="ok")], user_id="alice")
    assert events[0] == SqlCall(tool="run_trusted_asset", asset="nope", params={"n": 3})
    assert isinstance(events[1], SqlResult) and events[1].error


class ScriptedGraph:
    """Stands in for a compiled graph and replays root-graph updates."""

    def __init__(self, *updates):
        self._updates = updates

    def stream(self, *args, **kwargs):
        yield from self._updates


def tool_update(call: dict):
    return ("", "updates", {"model": {"messages": [AIMessage(content="", tool_calls=[call])]}})


def test_the_sql_comes_from_the_agent_delegated_to_last(env):
    ops_asset = TrustedAsset(
        name="recent_orders",
        description="订单数",
        sql="SELECT COUNT(*) AS n FROM sales.orders",
    )
    ops = env.agent.model_copy(update={"id": "ops", "trusted_assets": [ops_asset]})
    stream = TurnStream(
        ScriptedGraph(
            tool_update({"name": "task", "args": {"subagent_type": "sales"}, "id": "t1"}),
            tool_update(
                {
                    "name": "run_trusted_asset",
                    "args": {"name": "top_customers", "params": {"n": 3}},
                    "id": "a1",
                }
            ),
            tool_update({"name": "task", "args": {"subagent_type": "ops"}, "id": "t2"}),
            tool_update(
                {
                    "name": "run_trusted_asset",
                    "args": {"name": "recent_orders", "params": {}},
                    "id": "a2",
                }
            ),
            tool_update(
                {
                    "name": "run_trusted_asset",
                    "args": {"name": "top_customers", "params": {"n": 1}},
                    "id": "a3",
                }
            ),
        ),
        [],
        GenieContext("one", "alice", "chat"),
        agent_names={"sales": "销售分析", "ops": "运营分析"},
        agents={"sales": env.agent, "ops": ops},
    )
    assert list(stream) == [
        AgentSelected(agent_id="sales", name="销售分析"),
        SqlCall(
            tool="run_trusted_asset",
            sql=env.agent.trusted_assets[0].sql,
            asset="top_customers",
            params={"n": 3},
        ),
        AgentSelected(agent_id="ops", name="运营分析"),
        SqlCall(
            tool="run_trusted_asset",
            sql=ops_asset.sql,
            asset="recent_orders",
            params={},
        ),
        # ops 没有 top_customers：解析不到，SQL 留空。
        SqlCall(tool="run_trusted_asset", asset="top_customers", params={"n": 1}),
    ]


def test_rejected_query_yields_an_error_result(env):
    _, events = agent_turn(env, [run_sql_call("SELECT * FROM hr.salaries"), AIMessage(content="无法查询")])
    assert isinstance(events[0], SqlCall)
    assert isinstance(events[1], SqlResult)
    assert events[1].error and "hr.salaries" in events[1].error
    assert events[1].rows == () and events[1].columns == ()


def test_describe_table_produces_no_event(env):
    call = AIMessage(
        content="",
        tool_calls=[{"name": "describe_table", "args": {"table": "sales.customers"}, "id": "d1"}],
    )
    _, events = agent_turn(env, [call, AIMessage(content="ok")])
    assert events == [TextDelta("ok")]


class RecordingGraph:
    """Stands in for a compiled graph and remembers whether its stream was closed."""

    def __init__(self):
        self.closed = False

    def stream(self, *args, **kwargs):
        try:
            yield ("", "messages", (AIMessage(content="a"),))
            yield ("", "messages", (AIMessage(content="b"),))
        finally:
            self.closed = True


def test_close_stops_the_underlying_graph_stream():
    graph = RecordingGraph()
    stream = TurnStream(graph, [], GenieContext("sales", "alice", "chat"))
    iterator = iter(stream)
    assert next(iterator) == TextDelta("a")
    stream.close()
    assert graph.closed


def test_close_is_harmless_before_and_after_iteration():
    graph = RecordingGraph()
    stream = TurnStream(graph, [], GenieContext("sales", "alice", "chat"))
    stream.close()
    assert list(stream) == [TextDelta("a"), TextDelta("b")]
    stream.close()
    assert graph.closed
