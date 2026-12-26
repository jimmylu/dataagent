from __future__ import annotations

import json
from typing import Any

from langchain_core.messages import BaseMessage, messages_from_dict, messages_to_dict


def dump_messages(messages: list[BaseMessage]) -> list[dict[str, Any]]:
    """Serialise messages for JSON storage, coercing anything exotic to text."""
    return json.loads(json.dumps(messages_to_dict(messages), default=str))


def load_messages(groups: list[list[dict[str, Any]]]) -> list[BaseMessage]:
    """Rebuild the flat history from the per-turn groups it was stored as."""
    return messages_from_dict([message for group in groups for message in group])
