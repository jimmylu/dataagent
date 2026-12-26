from __future__ import annotations

from collections.abc import Callable
from datetime import date
from typing import Any

from deepagents import create_deep_agent
from langchain.agents.middleware import (
    ModelCallLimitMiddleware,
    ToolCallLimitMiddleware,
)
from langchain.agents.middleware.types import (
    AgentMiddleware,
    ModelRequest,
    ModelResponse,
)
from langchain_core.language_models import BaseChatModel

from genie.agents.definition import AgentDefinition
from genie.runtime.context import GenieContext
from genie.runtime.prompts import system_prompt
from genie.runtime.services import Services
from genie.semantic.context import select_context
from genie.tools.sql_tools import build_tools


class RestrictTools(AgentMiddleware):
    """Let the model see only the named tools.

    A Genie Agent reaches data only through the guarded SQL tools. An allow-list
    keeps Deep Agents' built-in file, shell and subagent tools out of reach even
    when the library adds new ones.
    """

    def __init__(self, allowed: list[str]) -> None:
        self.allowed = set(allowed)

    def wrap_model_call(
        self, request: ModelRequest, handler: Callable[[ModelRequest], ModelResponse]
    ) -> ModelResponse:
        kept = [t for t in request.tools if getattr(t, "name", None) in self.allowed]
        return handler(request.override(tools=kept))


def build_agent(
    agent: AgentDefinition,
    mode: str,
    services: Services,
    model: BaseChatModel,
    checkpointer: Any = None,
    as_of: date | str | None = None,
):
    """Compile one Genie Agent for Chat mode or Agent mode.

    The two modes share definition, tools and guard; they differ in prompt,
    tool-call budget and (at the API layer) whether output is streamed.

    When the tool budget runs out, further tool calls are blocked but the model
    may still answer from what it already has. A separate cap on model calls
    stops a model that keeps asking for tools.
    """
    if mode not in ("chat", "agent"):
        raise ValueError(f"unknown mode {mode}")
    settings = services.settings
    chat = mode == "chat"
    tool_limit = settings.chat_tool_limit if chat else settings.agent_mode_tool_limit
    model_limit = (
        settings.chat_model_call_limit if chat else settings.agent_mode_model_call_limit
    )
    # Compiled without a question, so every table up to the cap is in context.
    prompt = system_prompt(
        agent, mode, select_context(agent, services.catalog, question=""), as_of=as_of
    )
    tools = build_tools(
        agent, services.catalog, services.backend, services.policy, settings.max_rows
    )
    return create_deep_agent(
        model=model,
        tools=tools,
        system_prompt=prompt,
        context_schema=GenieContext,
        checkpointer=checkpointer,
        middleware=[
            RestrictTools([tool.name for tool in tools]),
            ToolCallLimitMiddleware(run_limit=tool_limit, exit_behavior="continue"),
            ModelCallLimitMiddleware(run_limit=model_limit, exit_behavior="end"),
        ],
        name=f"{agent.id}-{mode}",
    )
