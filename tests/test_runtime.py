from langchain_core.messages import AIMessage

from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from tests.fake_model import ScriptedChatModel

COUNT_BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"


def run_sql_call(sql: str, call_id: str = "c1") -> AIMessage:
    return AIMessage(
        content="",
        tool_calls=[{"name": "run_sql", "args": {"sql": sql}, "id": call_id}],
    )


def test_chat_mode_runs_sql_and_returns_answer(env):
    model = ScriptedChatModel(replies=[run_sql_call(COUNT_BY_REGION), AIMessage(content="查询完成")])
    agent = build_agent(env.agent, "chat", env.services, model=model)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = agent.invoke(
        {"messages": [{"role": "user", "content": "各地区客户数"}]},
        {"configurable": {"thread_id": "t1"}},
        context=ctx,
    )
    assert out["messages"][-1].content == "查询完成"
    assert ctx.artifacts and ctx.artifacts[0].columns == ["region", "n"]


def test_tool_sees_the_same_context_instance(env):
    model = ScriptedChatModel(replies=[run_sql_call(COUNT_BY_REGION), AIMessage(content="ok")])
    agent = build_agent(env.agent, "chat", env.services, model=model)
    ctx = GenieContext(agent_id="sales", user_id="bob", mode="chat")
    agent.invoke(
        {"messages": [{"role": "user", "content": "各地区客户数"}]},
        {"configurable": {"thread_id": "t2"}},
        context=ctx,
    )
    assert {r["region"] for r in ctx.artifacts[0].rows} == {"east"}


def test_model_only_sees_genie_tools(env):
    model = ScriptedChatModel(replies=[AIMessage(content="ok")])
    agent = build_agent(env.agent, "chat", env.services, model=model)
    agent.invoke(
        {"messages": [{"role": "user", "content": "hi"}]},
        {"configurable": {"thread_id": "t3"}},
        context=GenieContext(agent_id="sales", user_id="alice", mode="chat"),
    )
    assert model.seen_tools[0] == ["describe_table", "run_sql", "run_trusted_asset"]


def test_chat_prompt_contains_semantic_layer(env):
    model = ScriptedChatModel(replies=[AIMessage(content="ok")])
    agent = build_agent(env.agent, "chat", env.services, model=model)
    agent.invoke(
        {"messages": [{"role": "user", "content": "hi"}]},
        {"configurable": {"thread_id": "t4"}},
        context=GenieContext(agent_id="sales", user_id="alice", mode="chat"),
    )
    prompt = model.seen_system_prompts[0]
    assert "sales.orders" in prompt and "净销售额" in prompt and "不解读" in prompt


def test_agent_mode_uses_research_prompt(env):
    model = ScriptedChatModel(replies=[AIMessage(content="报告")])
    agent = build_agent(env.agent, "agent", env.services, model=model)
    agent.invoke(
        {"messages": [{"role": "user", "content": "为什么华东销售额下降"}]},
        {"configurable": {"thread_id": "t5"}},
        context=GenieContext(agent_id="sales", user_id="alice", mode="agent"),
    )
    prompt = model.seen_system_prompts[0]
    assert "假设" in prompt and "报告" in prompt and "不解读" not in prompt


def test_unknown_mode_is_rejected(env):
    import pytest

    with pytest.raises(ValueError, match="unknown mode"):
        build_agent(env.agent, "whatever", env.services, model=ScriptedChatModel())


def test_chat_mode_answers_after_the_tool_limit(env):
    """At the cap the extra tool call is blocked, but the model still answers."""
    replies = [run_sql_call(COUNT_BY_REGION, f"c{i}") for i in range(5)]
    model = ScriptedChatModel(replies=replies + [AIMessage(content="基于已有结果的回答")])
    agent = build_agent(env.agent, "chat", env.services, model=model)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = agent.invoke(
        {"messages": [{"role": "user", "content": "各地区客户数"}]},
        {"configurable": {"thread_id": "t6"}},
        context=ctx,
    )
    assert len(ctx.artifacts) == env.settings.chat_tool_limit
    assert out["messages"][-1].content == "基于已有结果的回答"


def test_chat_mode_ends_when_the_model_keeps_calling_tools(env):
    model = ScriptedChatModel(loop_tool_call={"name": "run_sql", "args": {"sql": COUNT_BY_REGION}})
    agent = build_agent(env.agent, "chat", env.services, model=model)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    agent.invoke(
        {"messages": [{"role": "user", "content": "各地区客户数"}]},
        {"configurable": {"thread_id": "t7"}},
        context=ctx,
    )
    assert len(ctx.artifacts) == env.settings.chat_tool_limit
    assert model.call_count <= env.settings.chat_model_call_limit
