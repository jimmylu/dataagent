from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Protocol


@dataclass(frozen=True)
class ResultSet:
    columns: list[str]
    rows: list[tuple[Any, ...]]


@dataclass(frozen=True)
class ColumnMeta:
    name: str
    data_type: str
    comment: str | None = None


@dataclass(frozen=True)
class TableMeta:
    schema: str
    name: str
    comment: str | None
    columns: list[ColumnMeta] = field(default_factory=list)

    @property
    def fq_name(self) -> str:
        return f"{self.schema}.{self.name}"


class SqlBackend(Protocol):
    """The only way agents reach data. Implementations must be read-only."""

    def execute(self, sql: str) -> ResultSet: ...

    def tables(self) -> dict[str, TableMeta]: ...
