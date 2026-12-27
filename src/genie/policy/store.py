from __future__ import annotations

from dataclasses import dataclass, field
from fnmatch import fnmatch
from pathlib import Path

import yaml

from genie.policy.identity import UnknownUser, User


@dataclass(frozen=True)
class Permissions:
    tables: frozenset[str] = frozenset()
    row_filters: dict[str, str] = field(default_factory=dict)
    column_masks: dict[tuple[str, str], str] = field(default_factory=dict)

    def allows(self, table: str) -> bool:
        return any(fnmatch(table, pattern) for pattern in self.tables)


class PolicyStore:
    """Users, groups and the data rules attached to groups.

    A user in several groups gets the union of tables and rows; a column masked
    by any group stays masked.
    """

    def __init__(self, data: dict) -> None:
        self._users = data.get("users", {})
        self._groups = data.get("groups", {})

    @classmethod
    def from_file(cls, path: Path) -> "PolicyStore":
        return cls(yaml.safe_load(Path(path).read_text(encoding="utf-8")) or {})

    def replace(self, data: dict) -> None:
        """Swap in another policy document; everything holding this store sees it at once."""
        self._users = data.get("users", {})
        self._groups = data.get("groups", {})

    def user(self, user_id: str) -> User:
        entry = self._users.get(user_id)
        if entry is None:
            raise UnknownUser(user_id)
        return User(user_id=user_id, groups=tuple(entry.get("groups", [])))

    def user_ids(self) -> list[str]:
        return sorted(self._users)

    def permissions(self, user: User) -> Permissions:
        tables: set[str] = set()
        filters: dict[str, list[str]] = {}
        masks: dict[tuple[str, str], str] = {}
        for group in user.groups:
            definition = self._groups.get(group, {})
            tables.update(definition.get("tables", []))
            for row_filter in definition.get("row_filters", []):
                filters.setdefault(row_filter["table"], []).append(row_filter["sql"])
            for mask in definition.get("column_masks", []):
                masks.setdefault((mask["table"], mask["column"]), mask["sql"])
        return Permissions(
            tables=frozenset(tables),
            row_filters={
                table: " OR ".join(f"({sql})" for sql in parts) for table, parts in filters.items()
            },
            column_masks=masks,
        )
