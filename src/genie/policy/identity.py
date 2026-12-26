from __future__ import annotations

from dataclasses import dataclass
from typing import Protocol

USER = "user"
GENIE_CODE = "genie-code"
ACTOR_KINDS = (USER, GENIE_CODE)


class UnknownUser(KeyError):
    pass


@dataclass(frozen=True)
class User:
    user_id: str
    groups: tuple[str, ...]


class IdentityResolver(Protocol):
    """Maps an incoming identity to a User. The demo resolves by header value."""

    def resolve(self, user_id: str) -> User: ...


@dataclass(frozen=True)
class Actor:
    """Who performed an action: a person in the UI, or Genie Code acting for them."""

    user_id: str
    kind: str = USER

    def as_dict(self) -> dict[str, str]:
        return {"kind": self.kind, "user_id": self.user_id}
