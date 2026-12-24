from __future__ import annotations

from dataclasses import dataclass
from typing import Protocol


class UnknownUser(KeyError):
    pass


@dataclass(frozen=True)
class User:
    user_id: str
    groups: tuple[str, ...]


class IdentityResolver(Protocol):
    """Maps an incoming identity to a User. The demo resolves by header value."""

    def resolve(self, user_id: str) -> User: ...
