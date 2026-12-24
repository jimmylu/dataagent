from langchain_core.messages import AIMessage, HumanMessage, ToolMessage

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


def turn(compiled, context, agent_names=None, question="各地区客户数"):
    stream = TurnStream(
        compiled, [HumanMessage(question)], context, agent_names=agent_names
    )
    return stream, list(stream)


def agent_turn(env, replies, user_id="bob"):
    model = ScriptedChatModel(replies=replies)
    compiled = build_agent(env.agent, "chat", env.services, model=model)
    return turn(compiled, GenieContext("sales", user_id, "chat"))


def router_turn(env, replies, user_id="bob"):
    model = ScriptedChatModel(replies=replies)
    context = GenieContext("one", user_id, "chat")
    compiled = build_router(env.services, model=model, context=context)
    return turn(compiled, context, agent_names={"sales": "销售分析"})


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
    call = AIMessage(
        content="",
        tool_calls=[
            {
                "name": "run_trusted_asset",
                "args": {"name": "top_customers", "params": {"n": 3}},
                "id": "a1",
            }
        ],
    )
    _, events = agent_turn(env, [call, AIMessage(content="ok")], user_id="alice")
    assert events[0] == SqlCall(tool="run_trusted_asset", asset="top_customers", params={"n": 3})
    assert isinstance(events[1], SqlResult)
    assert events[1].columns == ("name", "net_sales")
    assert len(events[1].rows) == 3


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
