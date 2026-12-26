from typing import Any

from langchain_core.language_models import BaseChatModel
from langchain_core.messages import AIMessage
from langchain_core.outputs import ChatGeneration, ChatResult
from pydantic import Field


class ScriptedChatModel(BaseChatModel):
    """Replays a fixed list of AIMessages and records what it was asked.

    GenericFakeChatModel cannot be used here: it raises NotImplementedError on
    bind_tools. An exception in `replies` is raised instead of returned, which
    is how tests simulate a failing or interrupted model call.
    """

    # Any, not AIMessage: pydantic would validate an exception as a message.
    replies: list[Any] = Field(default_factory=list)
    loop_tool_call: dict | None = None
    call_count: int = 0
    seen_tools: list[list[str]] = Field(default_factory=list)
    seen_system_prompts: list[str] = Field(default_factory=list)
    seen_contents: list[list[str]] = Field(default_factory=list)
    seen_types: list[list[str]] = Field(default_factory=list)

    def _generate(self, messages, stop=None, run_manager=None, **kwargs: Any) -> ChatResult:
        self.seen_system_prompts.append(str(messages[0].content))
        self.seen_contents.append([str(m.content) for m in messages])
        self.seen_types.append([m.type for m in messages])
        self.call_count += 1
        if self.loop_tool_call is not None:
            call = {**self.loop_tool_call, "id": f"loop-{self.call_count}"}
            return ChatResult(generations=[ChatGeneration(message=AIMessage(content="", tool_calls=[call]))])
        if not self.replies:
            raise AssertionError("the scripted model ran out of replies")
        reply = self.replies.pop(0)
        if isinstance(reply, BaseException):
            raise reply
        return ChatResult(generations=[ChatGeneration(message=reply)])

    def bind_tools(self, tools, **kwargs: Any):
        self.seen_tools.append([getattr(t, "name", str(t)) for t in tools])
        return self

    @property
    def _llm_type(self) -> str:
        return "scripted"
