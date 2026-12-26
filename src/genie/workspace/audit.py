from __future__ import annotations

import json
import threading
import uuid
from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from genie.policy.identity import ACTOR_KINDS, Actor
from genie.workspace.store import stamp, utcnow

RESULTS = ("success", "failure")


@dataclass(frozen=True)
class ResourceRef:
    type: str
    id: str | None = None

    def as_dict(self) -> dict[str, str | None]:
        return {"type": self.type, "id": self.id}


class AuditLog:
    """Append-only JSON Lines, one file per month, one line per action.

    Lines are only ever appended, so a crash can truncate the last line but
    never rewrite history; a truncated line is skipped when reading.
    """

    def __init__(self, root: Path, now: Callable[[], datetime] = utcnow) -> None:
        self.root = Path(root)
        self._now = now
        self._lock = threading.Lock()

    def record(
        self,
        actor: Actor,
        action: str,
        resource: ResourceRef | None,
        result: str,
        summary: str = "",
        ts: datetime | None = None,
    ) -> dict[str, Any]:
        if actor.kind not in ACTOR_KINDS:
            raise ValueError(f"unknown actor kind: {actor.kind!r}")
        if result not in RESULTS:
            raise ValueError(f"unknown result: {result!r}")
        if not isinstance(action, str) or not action:
            raise ValueError("action must be a non-empty string")
        if not isinstance(summary, str):
            raise TypeError("summary must be a string")
        moment = ts if ts is not None else self._now()
        entry = {
            "id": uuid.uuid4().hex,
            "ts": stamp(moment),
            "actor": actor.as_dict(),
            "action": action,
            "resource": resource.as_dict() if resource else None,
            "result": result,
            "summary": summary,
        }
        path = self.root / "audit" / f"{moment.astimezone(UTC):%Y-%m}.jsonl"
        with self._lock:
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("a", encoding="utf-8") as handle:
                handle.write(json.dumps(entry, ensure_ascii=False) + "\n")
        return entry

    def query(
        self,
        actor_kind: str | None = None,
        user_id: str | None = None,
        resource_type: str | None = None,
        result: str | None = None,
        limit: int = 100,
        until: datetime | None = None,
    ) -> list[dict[str, Any]]:
        """Return matching entries, newest first. Every filter is optional and they combine with AND."""
        if limit <= 0:
            return []
        directory = self.root / "audit"
        files = sorted(directory.glob("*.jsonl"), reverse=True) if directory.is_dir() else []
        cutoff = stamp(until) if until is not None else None
        entries: list[dict[str, Any]] = []
        for path in files:
            for line in reversed(path.read_text(encoding="utf-8").splitlines()):
                try:
                    entry = json.loads(line)
                except ValueError:
                    continue
                if actor_kind is not None and entry["actor"]["kind"] != actor_kind:
                    continue
                if user_id is not None and entry["actor"]["user_id"] != user_id:
                    continue
                if resource_type is not None and (entry["resource"] or {}).get("type") != resource_type:
                    continue
                if result is not None and entry["result"] != result:
                    continue
                if cutoff is not None and entry["ts"] > cutoff:
                    continue
                entries.append(entry)
                if len(entries) >= limit:
                    return entries
        return entries
