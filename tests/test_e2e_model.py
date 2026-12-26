from __future__ import annotations

import json

from langchain_core.messages import (
    AIMessage,
    BaseMessage,
    HumanMessage,
    SystemMessage,
    ToolMessage,
)

from genie.code.service import system_block, user_block
from tests.e2e.model import BY_REGION, RuleBasedChatModel

ROUTER = "你是 Genie One。用户用自然语言提问，你负责找到最合适的 Genie Agent 并委派给它。"
AGENT = "你是「销售分析」agent。只回答销售域的问题。"
CODE = "你是 Genie Code，Genie 数据+AI 平台里的页面级助手。\n用户正在「{page}」页面（page={page}）。"
FOLLOWUPS = "你是数据分析助手。根据用户刚才的问题和查询结果，提出 3 个有价值的追问。"


def ask(model: RuleBasedChatModel, system: str, *messages):
    """One model call. A turn is a list of messages (see block); anything else is a message."""
    turns = [message for item in messages for message in (item if isinstance(item, list) else [item])]
    return model.invoke([SystemMessage(system), *turns])


def result(call_id: str = "t1") -> ToolMessage:
    return ToolMessage(content='{"status": "ok"}', tool_call_id=call_id)


def block(
    page: str, text: str, selection: str | None = None, summary: dict | None = None
) -> list[BaseMessage]:
    """One Genie Code turn as the product hands it to the model.

    The page context is a system message of its own, right before the user's own
    words; the blocks are the ones the Code service builds.
    """
    kind, _, selected = (selection or "").partition(": ")
    turn = {
        "text": text,
        "context": {
            "page": page,
            "selection": {"type": kind, "id": selected} if selection else None,
            "summary": summary,
        },
    }
    return [SystemMessage(system_block(turn)), HumanMessage(user_block(turn, []))]


def test_the_router_delegates_to_an_agent_and_then_summarizes():
    model = RuleBasedChatModel()
    model.bind_tools([type("T", (), {"name": "task"})()])

    first = ask(model, ROUTER, HumanMessage("各地区客户数"))
    assert [(c["name"], c["args"]) for c in first.tool_calls] == [
        ("task", {"description": "各地区客户数", "subagent_type": "sales"})
    ]

    second = ask(model, ROUTER, HumanMessage("各地区客户数"), first, result())
    assert second.tool_calls == []
    assert second.content


def test_an_agent_runs_one_query_and_then_answers():
    model = RuleBasedChatModel()
    model.bind_tools([type("T", (), {"name": "run_sql"})()])

    first = ask(model, AGENT, HumanMessage("各地区客户数"))
    assert [(c["name"], c["args"]) for c in first.tool_calls] == [("run_sql", {"sql": BY_REGION})]

    second = ask(model, AGENT, HumanMessage("各地区客户数"), first, result())
    assert second.tool_calls == []
    assert second.content


def test_genie_code_adds_a_widget_to_the_selected_dashboard_and_then_reports():
    model = RuleBasedChatModel()
    model.bind_tools([type("T", (), {"name": "dashboard__add_widget"})()])
    system = CODE.format(page="dashboards")
    page = block("dashboards", "加一个各地区客户数的柱状图", "dashboard: sample-sales-overview")

    first = ask(model, system, page)
    assert first.content
    assert [(c["name"], c["args"]) for c in first.tool_calls] == [
        (
            "dashboard__add_widget",
            {
                "dashboard_id": "sample-sales-overview",
                "title": "各地区客户数",
                "type": "bar",
                "sql": BY_REGION,
                "mapping": {"x": "region", "y": "n"},
            },
        )
    ]

    second = ask(model, system, page, first, result())
    assert second.tool_calls == []
    assert second.content


def test_genie_code_uses_the_first_listed_dashboard_when_nothing_is_selected():
    model = RuleBasedChatModel()
    page = block(
        "dashboards",
        "加一个柱状图",
        summary={"dashboards": [{"id": "d-2", "title": "客户洞察"}, {"id": "d-1", "title": "销售"}]},
    )

    first = ask(model, CODE.format(page="dashboards"), page)
    assert first.tool_calls[0]["args"]["dashboard_id"] == "d-2"


def test_genie_code_fills_an_agent_definition_then_saves_it():
    model = RuleBasedChatModel()
    system = CODE.format(page="agents")
    page = block("agents", "帮我配置一个退货分析 agent", "agent: returns")

    first = ask(model, system, page)
    assert [c["name"] for c in first.tool_calls] == ["agent__update_definition"]
    args = first.tool_calls[0]["args"]
    assert args["agent_id"] == "returns"
    assert args["changes"]["name"] == "退货分析"
    assert args["changes"]["tables"] == ["sales.orders", "sales.customers"]

    second = ask(model, system, page, first, result())
    assert [(c["name"], c["args"]) for c in second.tool_calls] == [
        ("agent__save", {"agent_id": "returns"})
    ]

    third = ask(model, system, page, first, result(), second, result())
    assert third.tool_calls == []
    assert third.content


def test_genie_code_has_nothing_to_do_on_a_page_it_does_not_own():
    model = RuleBasedChatModel()
    page = block("catalog", "帮我建一个仪表盘")

    reply = ask(model, CODE.format(page="catalog"), page)
    assert reply.tool_calls == []
    assert reply.content


def test_followups_come_back_as_a_json_array():
    model = RuleBasedChatModel()

    reply = ask(model, FOLLOWUPS, HumanMessage("问题：各地区客户数\nSQL：（无）\n回答：（无）"))
    assert len(json.loads(reply.content)) == 3


def test_a_failed_action_is_reported_not_retried_forever():
    model = RuleBasedChatModel()
    system = CODE.format(page="dashboards")
    page = block("dashboards", "加一个柱状图", "dashboard: d1")

    first = ask(model, system, page)
    failed = ToolMessage(content="ERROR: 组件查询必须是只读查询", tool_call_id="t1")
    second = ask(model, system, page, first, failed)
    assert second.tool_calls == []
    assert second.content


def _old_call(name: str, args: dict) -> AIMessage:
    return AIMessage(content="", tool_calls=[{"name": name, "args": args, "id": "old"}])


def test_genie_code_adds_a_widget_even_when_an_earlier_turn_already_used_tools():
    model = RuleBasedChatModel()
    system = CODE.format(page="dashboards")
    earlier = block("agents", "帮我配置一个退货分析 agent", "agent: returns")
    page = block("dashboards", "加一个各地区客户数的柱状图", "dashboard: sample-sales-overview")

    first = ask(
        model,
        system,
        earlier,
        _old_call("agent__save", {"agent_id": "returns"}),
        result("old"),
        page,
    )
    assert [c["name"] for c in first.tool_calls] == ["dashboard__add_widget"]


def test_genie_code_fills_an_agent_even_when_an_earlier_turn_already_used_tools():
    model = RuleBasedChatModel()
    system = CODE.format(page="agents")
    earlier = block("dashboards", "加一个柱状图", "dashboard: sample-sales-overview")
    page = block("agents", "帮我配置一个退货分析 agent", "agent: returns")

    first = ask(
        model,
        system,
        earlier,
        _old_call("dashboard__add_widget", {"dashboard_id": "sample-sales-overview"}),
        result("old-1"),
        _old_call("dashboard__set_layout", {}),
        result("old-2"),
        page,
    )
    assert [c["name"] for c in first.tool_calls] == ["agent__update_definition"]
