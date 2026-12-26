from __future__ import annotations

from collections.abc import Callable
from contextlib import suppress
from dataclasses import dataclass, field
from typing import Any

from langchain_core.language_models import BaseChatModel
from langchain_core.messages import BaseMessage, HumanMessage

from genie.agents.definition import AgentDefinition
from genie.agents.registry import AgentRegistry
from genie.one.router import build_router
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services
from genie.session.render import Renderer
from genie.session.stream import TurnStream

MODES = ("chat", "agent")
HELP = """可用命令：
  /help               显示本帮助
  /exit               退出会话（Ctrl-D 同效）
  /clear              清除对话上下文
  /mode [chat|agent]  查看或切换模式（仅 Genie Agent 会话）
  /agents             列出可访问的 Genie Agent"""


def accessible_agents(services: Services, user_id: str) -> list[AgentDefinition]:
    """The registered agents this user may read at least one table of."""
    permissions = services.policy.permissions(services.policy.user(user_id))
    registry = AgentRegistry.load(services.settings.agents_dir, services.catalog)
    return [
        agent
        for agent in registry.list()
        if any(permissions.allows(table) for table in agent.tables)
    ]


@dataclass
class Session:
    """State of one interactive conversation: entry, agent, mode and history.

    The history is kept here rather than in a checkpointer so that it survives
    a switch between the Chat and Agent graphs, which are compiled separately.
    """

    entry: str
    services: Services
    model: BaseChatModel
    user_id: str
    agent: AgentDefinition | None = None
    mode: str = "chat"
    history: list[BaseMessage] = field(default_factory=list)
    context: GenieContext = field(init=False)
    _compiled: dict[str, Any] = field(default_factory=dict, repr=False)
    _agent_names: dict[str, str] | None = field(default=None, repr=False)

    def __post_init__(self) -> None:
        agent_id = (
            "one" if self.entry == "one" else (self.agent.id if self.agent else "")
        )
        self.context = GenieContext(
            agent_id=agent_id, user_id=self.user_id, mode=self.mode
        )

    @property
    def label(self) -> str:
        return "one" if self.entry == "one" else f"{self.agent.id}/{self.mode}"

    def compiled(self) -> Any:
        if self.entry == "one":
            if "one" not in self._compiled:
                self._compiled["one"] = build_router(
                    self.services, model=self.model, context=self.context
                )
            return self._compiled["one"]
        if self.agent is None:
            raise ValueError("an agent session needs an agent")
        if self.mode not in self._compiled:
            self._compiled[self.mode] = build_agent(
                self.agent, self.mode, self.services, model=self.model
            )
        return self._compiled[self.mode]

    def agent_names(self) -> dict[str, str]:
        if self.entry != "one":
            return {}
        if self._agent_names is None:
            self._agent_names = {
                agent.id: agent.name
                for agent in accessible_agents(self.services, self.user_id)
            }
        return self._agent_names

    def agents(self) -> dict[str, AgentDefinition]:
        """The definitions whose trusted assets this session may run, keyed by id."""
        if self.entry != "one":
            return {self.agent.id: self.agent} if self.agent else {}
        return {agent.id: agent for agent in accessible_agents(self.services, self.user_id)}


def run_turn(session: Session, text: str, renderer: Renderer) -> None:
    """Run one question. A cancelled or failed turn leaves the history untouched."""
    session.context.artifacts.clear()
    question = HumanMessage(text)
    stream = TurnStream(
        session.compiled(),
        session.history + [question],
        session.context,
        agent_names=session.agent_names(),
        agents=session.agents(),
    )
    try:
        for event in stream:
            renderer.handle(event)
    except KeyboardInterrupt:
        renderer.cancelled()
        return
    except Exception as exc:  # noqa: BLE001 - 一轮失败不能终止交互会话
        renderer.error(f"本轮执行失败：{exc}")
        return
    finally:
        with suppress(Exception):
            stream.close()
    renderer.turn_end()
    session.history.extend([question, *stream.new_messages])


def handle_command(session: Session, text: str, renderer: Renderer) -> bool:
    """Handle a slash command. Returns True when the session should end."""
    name, _, arg = text.partition(" ")
    arg = arg.strip()
    if name == "/exit":
        return True
    if name == "/help":
        renderer.info(HELP)
    elif name == "/clear":
        session.history.clear()
        renderer.info("已清除对话上下文。")
    elif name == "/mode":
        _switch_mode(session, arg, renderer)
    elif name == "/agents":
        for agent in accessible_agents(session.services, session.user_id):
            renderer.info(f"{agent.id}\t{agent.name}\t{agent.description}")
    else:
        renderer.info(f"未知命令：{name}。输入 /help 查看可用命令。")
    return False


def _switch_mode(session: Session, arg: str, renderer: Renderer) -> None:
    if session.entry != "agent":
        renderer.info("Genie One 会话不支持模式切换。")
    elif not arg:
        renderer.info(f"当前模式：{session.mode}。用法：/mode chat 或 /mode agent")
    elif arg not in MODES:
        renderer.info(f"未知模式：{arg}。用法：/mode chat 或 /mode agent")
    else:
        session.mode = arg
        session.context.mode = arg
        renderer.info(f"已切换到 {arg} 模式，下一轮生效。")


def run_session(
    session: Session, renderer: Renderer, input_fn: Callable[[str], str] = input
) -> int:
    """Read questions and commands until the user exits. Returns the exit code."""
    renderer.info(
        f"已进入 {session.label} 会话（用户 {session.user_id}）。"
        "输入 /help 查看命令，/exit 退出。"
    )
    while True:
        try:
            text = input_fn(f"{session.label}> ")
        except KeyboardInterrupt:
            renderer.info("已清空输入。")
            continue
        except EOFError:
            renderer.info("已退出。")
            return 0
        text = text.strip()
        if not text:
            continue
        if text.startswith("/"):
            if handle_command(session, text, renderer):
                return 0
            continue
        run_turn(session, text, renderer)
