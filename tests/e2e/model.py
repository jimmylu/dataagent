"""A model that answers from fixed rules, so end-to-end runs need no API key.

The product calls a hosted model; end-to-end tests need the same flows to be
deterministic. This model looks at who is asking (the system prompt) and how
far the turn has got (whether a tool has already answered), and replies from
fixed rules. Every reply is one of: a tool call, or a sentence.
"""

from __future__ import annotations

import json
import re
import uuid
from typing import Any

from langchain_core.language_models import BaseChatModel
from langchain_core.messages import (
    AIMessage,
    BaseMessage,
    HumanMessage,
    SystemMessage,
    ToolMessage,
)
from langchain_core.outputs import ChatGeneration, ChatResult
from pydantic import Field

BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1 ORDER BY 1"
FOLLOWUPS = ["按月看趋势", "只看华东", "哪个品类最高？"]

_PAGE = re.compile(r"（page=(\w+)）")
_SELECTION = re.compile(r"【选中对象】\w+: (\S+)")
_SUMMARY = re.compile(r"【页面内容摘要】\n(.*)\Z", re.DOTALL)  # the summary is the last section of the page context


def _call(name: str, args: dict[str, Any], text: str = "") -> AIMessage:
    return AIMessage(content=text, tool_calls=[{"name": name, "args": args, "id": uuid.uuid4().hex}])


def _last_human(messages: list[BaseMessage]) -> str:
    for message in reversed(messages):
        if isinstance(message, HumanMessage):
            return str(message.content)
    return ""


def _tool_results(messages: list[BaseMessage]) -> list[ToolMessage]:
    """Tool results of the current turn: those after the latest user message.

    Genie Code is given earlier turns as history. Their tool results say nothing
    about how far the current turn has got.
    """
    start = 0
    for index in range(len(messages) - 1, -1, -1):
        if isinstance(messages[index], HumanMessage):
            start = index + 1
            break
    return [message for message in messages[start:] if isinstance(message, ToolMessage)]


def _page_context(messages: list[BaseMessage]) -> str:
    """What the page looks like for this turn: selection and summary travel as a system message of their own."""
    for message in reversed(messages):
        if isinstance(message, SystemMessage):
            return str(message.content)
    return ""


def _code_reply(system: str, messages: list[BaseMessage]) -> AIMessage:
    page = _PAGE.search(system)
    block = _page_context(messages)
    selected = _SELECTION.search(block)
    selected_id = selected.group(1) if selected else None
    answered = _tool_results(messages)

    if page and page.group(1) == "dashboards":
        if answered:
            return AIMessage("已在仪表盘添加柱状图「各地区客户数」。")
        summary = _SUMMARY.search(block)
        listed = json.loads(summary.group(1)) if summary else {}
        dashboard_id = selected_id or (listed.get("dashboards") or [{}])[0].get("id") or ""
        return _call(
            "dashboard__add_widget",
            {
                "dashboard_id": dashboard_id,
                "title": "各地区客户数",
                "type": "bar",
                "sql": BY_REGION,
                "mapping": {"x": "region", "y": "n"},
            },
            "我来添加一个各地区客户数的柱状图。",
        )

    if page and page.group(1) == "agents":
        agent_id = selected_id or ""
        if not answered:
            return _call(
                "agent__update_definition",
                {
                    "agent_id": agent_id,
                    "changes": {
                        "name": "退货分析",
                        "description": "退货原因与趋势分析",
                        "instructions": "回答退货相关的问题，结果按数量降序排列。",
                        "tables": ["sales.orders", "sales.customers"],
                    },
                },
                "我来填写这个 agent 的定义。",
            )
        if len(answered) == 1:
            return _call("agent__save", {"agent_id": agent_id}, "定义已填好，现在保存。")
        return AIMessage("已保存 agent「退货分析」。")

    return AIMessage("这个页面没有可以执行的动作。")


def reply(messages: list[BaseMessage], bound: list[str]) -> AIMessage:
    """What the model says next, given the conversation so far and the tools it was given."""
    system = str(messages[0].content) if messages else ""
    answered = bool(_tool_results(messages))

    if "你是 Genie Code" in system:
        return _code_reply(system, messages)
    if "你是 Genie One" in system:
        if answered:
            return AIMessage("销售分析 agent 的回答：共 4 个地区。")
        return _call(
            "task",
            {"description": _last_human(messages), "subagent_type": "sales"},
            "我来委派给合适的 agent。",
        )
    if "追问" in system:
        return AIMessage(json.dumps(FOLLOWUPS, ensure_ascii=False))
    if answered:
        return AIMessage("共 4 个地区。")
    if bound:
        return _call("run_sql", {"sql": BY_REGION})
    # A one-shot call without tools: suggested questions, or a query to run.
    return AIMessage(json.dumps(FOLLOWUPS, ensure_ascii=False) if "问题" in system else BY_REGION)


class RuleBasedChatModel(BaseChatModel):
    """Replies from fixed rules; see ``reply``."""

    bound: list[str] = Field(default_factory=list)

    def bind_tools(self, tools: Any, **kwargs: Any) -> RuleBasedChatModel:
        self.bound = [getattr(tool, "name", str(tool)) for tool in tools]
        return self

    def _generate(self, messages, stop=None, run_manager=None, **kwargs: Any) -> ChatResult:
        return ChatResult(generations=[ChatGeneration(message=reply(list(messages), self.bound))])

    @property
    def _llm_type(self) -> str:
        return "e2e-rules"
