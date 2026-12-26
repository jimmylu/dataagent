from __future__ import annotations

from deepagents import create_deep_agent
from langchain_core.language_models import BaseChatModel

from genie.agents.registry import AgentRegistry
from genie.runtime.builder import RestrictTools, build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services

ROUTER_PROMPT = """
你是 Genie One。用户用自然语言提问，你负责找到最合适的 Genie Agent 并委派给它。

规则：
1. 按 agent 的描述选择；用 task 工具委派，subagent_type 填 agent 的 id。
2. 一次只委派给一个最合适的 agent，每轮只调用一次 task。
3. 自己不要写 SQL，也不要调用其他工具。
4. 把子 agent 的结果汇总成答案，并说明用的是哪个 agent。
5. 没有合适的 agent 时，直接告诉用户你无法回答。
"""


def build_router(services: Services, model: BaseChatModel, context: GenieContext):
    """Compile Genie One: a router whose subagents are the user's Genie Agents.

    Only agents the user may read are compiled in, so the router cannot reach
    data the user is not entitled to. The router itself has no SQL tools; it
    only has `task`.
    """
    user = services.policy.user(context.user_id)
    permissions = services.policy.permissions(user)
    registry = AgentRegistry.load(services.settings.agents_dir, services.catalog)
    subagents = []
    for agent in registry.list():
        if not any(permissions.allows(table) for table in agent.tables):
            continue
        compiled = build_agent(agent, "chat", services, model=model)
        subagents.append(
            {"name": agent.id, "description": agent.description, "runnable": compiled}
        )
    if not subagents:
        raise PermissionError(f"user {context.user_id} has no accessible Genie Agents")
    return create_deep_agent(
        model=model,
        system_prompt=ROUTER_PROMPT,
        subagents=subagents,
        middleware=[RestrictTools(["task"])],
        name="genie-one",
    )
