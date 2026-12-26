from fastapi.testclient import TestClient
from langchain_core.messages import AIMessage

from genie.api.app import create_app
from genie.one.router import build_router
from genie.runtime.context import GenieContext
from tests.fake_model import ScriptedChatModel
from tests.test_runtime import run_sql_call

BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"


def task_call(description: str = "各地区客户数", subagent_type: str = "sales") -> AIMessage:
    return AIMessage(
        content="",
        tool_calls=[
            {
                "name": "task",
                "args": {"description": description, "subagent_type": subagent_type},
                "id": "t1",
            }
        ],
    )


def delegation_replies():
    """router delegates -> subagent runs SQL -> subagent answers -> router summarizes."""
    return [task_call(), run_sql_call(BY_REGION), AIMessage(content="子 agent 答案"), AIMessage(content="汇总答案")]


def test_router_delegates_to_agent(env):
    model = ScriptedChatModel(replies=delegation_replies())
    ctx = GenieContext(agent_id="one", user_id="bob", mode="chat")
    router = build_router(env.services, model=model, context=ctx)
    out = router.invoke(
        {"messages": [{"role": "user", "content": "各地区客户数"}]},
        {"configurable": {"thread_id": "one"}},
        context=ctx,
    )
    assert out["messages"][-1].content == "汇总答案"
    assert ctx.artifacts and {r["region"] for r in ctx.artifacts[0].rows} == {"east"}


def test_router_model_only_sees_the_task_tool(env):
    model = ScriptedChatModel(replies=[AIMessage(content="ok")])
    ctx = GenieContext(agent_id="one", user_id="alice", mode="chat")
    router = build_router(env.services, model=model, context=ctx)
    router.invoke(
        {"messages": [{"role": "user", "content": "hi"}]},
        {"configurable": {"thread_id": "one"}},
        context=ctx,
    )
    assert model.seen_tools[0] == ["task"]


def test_router_rejects_a_user_without_any_agent(env):
    import pytest

    ctx = GenieContext(agent_id="one", user_id="dave", mode="chat")
    with pytest.raises(PermissionError, match="dave"):
        build_router(env.services, model=ScriptedChatModel(), context=ctx)


def test_one_ask_endpoint(env):
    model = ScriptedChatModel(replies=delegation_replies())
    with TestClient(create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", model_factory=lambda _settings: model, seed=False)) as c:
        response = c.post(
            "/api/v1/one/ask", json={"question": "各地区客户数"}, headers={"X-User-Id": "bob"}
        )
    assert response.status_code == 200
    body = response.json()
    assert body["text"] == "汇总答案"
    assert body["agent"] == "sales"
    assert {r["region"] for r in body["rows"]} == {"east"}
    assert body["sql"].startswith("SELECT")


def test_one_ask_requires_a_known_user(env):
    with TestClient(create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", model_factory=lambda _s: ScriptedChatModel(), seed=False)) as c:
        response = c.post(
            "/api/v1/one/ask", json={"question": "x"}, headers={"X-User-Id": "mallory"}
        )
    assert response.status_code == 401


def test_one_ask_is_forbidden_without_any_agent(env):
    with TestClient(create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", model_factory=lambda _s: ScriptedChatModel(), seed=False)) as c:
        response = c.post(
            "/api/v1/one/ask", json={"question": "x"}, headers={"X-User-Id": "dave"}
        )
    assert response.status_code == 403
