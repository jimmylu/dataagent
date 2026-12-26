from __future__ import annotations

import json
import re
from typing import Any

from langchain_core.messages import HumanMessage, SystemMessage

from genie.actions.registry import ActionContext

MAX_QUESTIONS = 5
_BULLET = re.compile(r"^\s*(?:[-*•]|\d+[.)、])\s*")


def ask(ctx: ActionContext, system: str, user: str) -> str:
    """One model call for a short answer: what the model said, as text."""
    model = ctx.platform.make_model(ctx.services.settings)
    reply = model.invoke([SystemMessage(system), HumanMessage(user)])
    return str(reply.content).strip()


def parse_questions(text: str, limit: int = MAX_QUESTIONS) -> list[str]:
    """Questions from a model reply: a JSON array if it holds one, otherwise one per line."""
    start, end = text.find("["), text.rfind("]")
    if start != -1 and end > start:
        try:
            parsed = json.loads(text[start : end + 1])
        except ValueError:
            parsed = None
        if isinstance(parsed, list):
            return _clean(parsed, limit)
    return _clean(text.splitlines(), limit)


def _clean(items: Any, limit: int) -> list[str]:
    questions: list[str] = []
    for item in items:
        if not isinstance(item, str):
            continue
        question = _BULLET.sub("", item).strip()
        if question and question not in questions:
            questions.append(question)
    return questions[:limit]
