from __future__ import annotations

import json
import uuid
from collections.abc import Iterator
from dataclasses import asdict, dataclass, field
from typing import Any

from deepagents import create_deep_agent
from langchain.agents.middleware import (
    ModelCallLimitMiddleware,
    ToolCallLimitMiddleware,
)
from langchain.tools import ToolRuntime
from langchain_core.language_models import BaseChatModel
from langchain_core.messages import AIMessage, BaseMessage, ToolMessage
from langchain_core.tools import StructuredTool

from genie.actions import Action, ActionContext, ActionRegistry
from genie.actions.common import COMMON_PAGE
from genie.api.errors import ApiError
from genie.policy.identity import Actor
from genie.runtime.builder import RestrictTools
from genie.session.events import TextDelta
from genie.workspace import AuditLog

PAGE_NAMES = {
    "chat": "问数",
    "sql": "SQL 工作区",
    "dashboards": "仪表盘",
    "catalog": "数据目录",
    "agents": "Agent 构建器",
    "governance": "治理",
}
PAGES = tuple(PAGE_NAMES)
# Same budget as a chat turn in agent mode: building a full agent definition takes
# a dozen actions with a real model, and the turn must still be able to save it.
TOOL_CALL_LIMIT = 20
MODEL_CALL_LIMIT = 26
MAX_ERROR_CHARS = 500
MAX_RESULT_BYTES = 32_000


def tool_name(action_name: str) -> str:
    """Action names are dotted; tool names must be plain identifiers."""
    return action_name.replace(".", "__")


@dataclass
class Step:
    """One action Genie Code called, as the panel shows it and the server remembers it."""

    id: str
    action: str
    page: str
    params: dict[str, Any]
    destructive: bool = False
    status: str = "running"
    summary: str = ""
    error: str | None = None
    affected: list[dict[str, Any]] = field(default_factory=list)
    changes: list[dict[str, Any]] = field(default_factory=list)
    result: dict[str, Any] | None = None

    def as_dict(self) -> dict[str, Any]:
        return {**asdict(self), "undoable": self.status == "done" and bool(self.changes)}


@dataclass
class CodeContext:
    """Per-turn context: who is acting, and the step behind each tool call."""

    actor: Actor
    steps: dict[str, Step] = field(default_factory=dict)  # tool call id -> step


@dataclass(frozen=True)
class StepStarted:
    step: dict[str, Any]


@dataclass(frozen=True)
class StepFinished:
    step: dict[str, Any]


@dataclass(frozen=True)
class StateChanged:
    resources: list[dict[str, Any]]


CodeEvent = TextDelta | StepStarted | StepFinished | StateChanged


def step_result(data: dict[str, Any]) -> dict[str, Any] | None:
    """What a finished step keeps of what the action returned, for the page to pick up.

    A page reads its new content from the step: the SQL an action generated, say.
    Query rows can be large, and steps are kept for as long as the conversation
    is, so a result that does not fit is left out and only the summary remains.
    """
    if not data or len(json.dumps(data, ensure_ascii=False, default=str).encode()) > MAX_RESULT_BYTES:
        return None
    return data


def run_action(
    registry: ActionRegistry,
    action: Action,
    params: dict[str, Any],
    actor: Actor,
    step: Step | None,
    platform: Any,
) -> str:
    """Run one action for Genie Code and return what the model should see."""
    if step is None:
        return "ERROR: this tool call has no step; nothing was executed"
    if action.destructive:
        step.status = "pending_confirmation"
        return json.dumps(
            {
                "status": "pending_confirmation",
                "message": "该动作需要用户在面板中确认后才会执行。请告诉用户点击确认或取消。",
            },
            ensure_ascii=False,
        )
    try:
        result = registry.invoke(
            action.name, params, ActionContext(platform=platform, actor=actor), tag=step.id
        )
    except ApiError as exc:
        step.status = "failed"
        step.error = exc.message
        return f"ERROR: {exc.message}"
    step.status = "done"
    step.summary = result.summary
    step.affected = [ref.as_dict() for ref in result.affected]
    step.changes = [asdict(change) for change in result.changes]
    step.result = step_result(result.data)
    return json.dumps(
        {"status": "ok", "summary": result.summary, "data": result.data, "affected": step.affected},
        ensure_ascii=False,
        default=str,
    )


def build_tools(platform: Any, actions: list[Action]) -> list[StructuredTool]:
    """One tool per action. Each goes through the same registry the UI's routes use."""
    tools = []
    for action in actions:

        def run(runtime: ToolRuntime[CodeContext], _action: Action = action, **params: Any) -> str:
            context = runtime.context
            return run_action(
                platform.actions, _action, params, context.actor, context.steps.get(runtime.tool_call_id), platform
            )

        tools.append(
            StructuredTool.from_function(
                func=run,
                name=tool_name(action.name),
                description=action.description,
                args_schema=action.params,
            )
        )
    return tools


def _describe(action: Action) -> str:
    suffix = "【删除类，需用户确认】" if action.destructive else ""
    return f"- {tool_name(action.name)}（{action.description}）{suffix}"


def system_prompt(page: str, actions: list[Action], others: dict[str, list[Action]]) -> str:
    own = [a for a in actions if a.page == page]
    common = [a for a in actions if a.page == COMMON_PAGE]
    lines = [
        "你是 Genie Code，Genie 数据+AI 平台里的页面级助手。",
        f"用户正在「{PAGE_NAMES[page]}」页面（page={page}）。你通过调用动作来生成或修改这个页面的内容，页面会随之更新。",
        "",
        "规则：",
        "1. 先用一句话说明你要做什么，再执行动作。",
        "2. 只能调用下面列出的动作。其他页面的动作不在本页面的范围内；用户要求时，说明它属于哪个页面，不要尝试调用。",
        "3. 数据访问一律经过动作，不要编造查询结果或数据。",
        "4. 删除类动作需要用户在面板中确认后才会执行；发起后请告诉用户点击确认或取消。",
        "5. 动作失败时，根据返回的 ERROR 信息修正或如实说明，不要假装成功。",
        (
            "6. 一轮里最多能调用 20 次动作。先完成用户要求的核心部分并保存（例如在 Agent 构建页先填好定义并保存），"
            "再补充示例、基准题这类细节；不要为了查资料而绕远。"
        ),
        "",
        "本页面的动作：",
        *([_describe(a) for a in own] or ["（暂无）"]),
        "通用只读动作：",
        *([_describe(a) for a in common] or ["（暂无）"]),
    ]
    if others:
        lines.append("其他页面的动作（不可用）：")
        for other_page, other_actions in sorted(others.items()):
            names = "、".join(tool_name(a.name) for a in other_actions) or "（暂无）"
            lines.append(f"- {PAGE_NAMES[other_page]}：{names}")
    return "\n".join(lines)


def compile_code_agent(
    platform: Any,
    model: BaseChatModel,
    page: str,
    actions: list[Action],
    others: dict[str, list[Action]],
) -> Any:
    tools = build_tools(platform, actions)
    return create_deep_agent(
        model=model,
        tools=tools,
        system_prompt=system_prompt(page, actions, others),
        context_schema=CodeContext,
        middleware=[
            RestrictTools([tool.name for tool in tools]),
            ToolCallLimitMiddleware(run_limit=TOOL_CALL_LIMIT, exit_behavior="continue"),
            ModelCallLimitMiddleware(run_limit=MODEL_CALL_LIMIT, exit_behavior="end"),
        ],
        name=f"genie-code-{page}",
    )


def _short(content: Any) -> str:
    text = content if isinstance(content, str) else json.dumps(content, ensure_ascii=False, default=str)
    return text[:MAX_ERROR_CHARS]


class CodeTurnStream:
    """One Genie Code turn as events: text, and the steps of the actions it calls.

    Tool calls are read from the complete AI messages that ``updates`` reports
    when the model node finishes, so a step appears before its tool runs and is
    completed from the tool's own outcome when the tool message arrives.
    """

    def __init__(
        self,
        compiled: Any,
        messages: list[BaseMessage],
        context: CodeContext,
        actions: dict[str, Action],
        audit: AuditLog,
        steps: dict[str, Step],
    ) -> None:
        self._compiled = compiled
        self._messages = messages
        self._context = context
        self._actions = actions
        self._by_name = {action.name: action for action in actions.values()}
        self._audit = audit
        self._steps = steps
        self._iterator: Iterator[CodeEvent] | None = None
        self.new_messages: list[BaseMessage] = []

    def __iter__(self) -> Iterator[CodeEvent]:
        self._iterator = self._events()
        return self._iterator

    def close(self) -> None:
        if self._iterator is not None:
            self._iterator.close()

    def _events(self) -> Iterator[CodeEvent]:
        config = {"configurable": {"thread_id": f"code-{uuid.uuid4().hex}"}}
        for namespace, mode, data in self._compiled.stream(
            {"messages": self._messages},
            config,
            context=self._context,
            stream_mode=["messages", "updates"],
            subgraphs=True,
        ):
            if mode == "messages":
                message = data[0]
                if isinstance(message, AIMessage) and isinstance(message.content, str) and message.content:
                    yield TextDelta(message.content)
            elif mode == "updates" and isinstance(data, dict):
                root = not namespace
                for update in data.values():
                    if not isinstance(update, dict):
                        continue
                    for message in update.get("messages") or []:
                        if root:
                            self.new_messages.append(message)
                        if isinstance(message, AIMessage):
                            for tool_call in message.tool_calls:
                                yield from self._started(tool_call)
                        elif isinstance(message, ToolMessage):
                            yield from self._finished(message)

    def _started(self, tool_call: dict[str, Any]) -> Iterator[CodeEvent]:
        name = tool_call.get("name", "")
        args = tool_call.get("args") or {}
        action = self._actions.get(name)
        if action is None:
            step = Step(
                id=uuid.uuid4().hex,
                action=name,
                page="",
                params=args,
                status="failed",
                error=f"动作不可用：{name} 不在本页面的动作范围内",
            )
            self._audit.record(self._context.actor, name, None, "failure", step.error)
            yield StepFinished(step.as_dict())
            return
        step = Step(
            id=uuid.uuid4().hex,
            action=action.name,
            page=action.page,
            params=args,
            destructive=action.destructive,
        )
        self._steps[step.id] = step
        self._context.steps[tool_call.get("id") or step.id] = step
        yield StepStarted(step.as_dict())

    def _finished(self, message: ToolMessage) -> Iterator[CodeEvent]:
        step = self._context.steps.pop(message.tool_call_id, None)
        if step is None:
            return
        if step.status == "running":
            # The tool never ran, most likely because its arguments were invalid.
            # Nothing reached the action registry, so the refusal is audited here.
            step.status = "failed"
            step.error = _short(message.content)
            action = self._by_name.get(step.action)
            resource = action.resource.resolve(step.params) if action and action.resource else None
            self._audit.record(self._context.actor, step.action, resource, "failure", step.error)
        yield StepFinished(step.as_dict())
        if step.status == "done" and step.affected:
            yield StateChanged(step.affected)
