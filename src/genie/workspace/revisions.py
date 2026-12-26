from __future__ import annotations

import json
import threading
from collections.abc import Callable
from datetime import datetime
from pathlib import Path
from typing import Any

from genie.workspace.store import check_name, read_json, stamp, utcnow, write_atomic


class Revisions:
    """A bounded stack of pre-images per resource, so a change can be undone.

    Callers snapshot the current state before mutating it; ``pop`` hands back
    the most recent pre-image and drops it, so undoing twice walks further back.
    """

    def __init__(self, root: Path, keep: int = 20, now: Callable[[], datetime] = utcnow) -> None:
        if keep < 1:
            raise ValueError("keep must be at least 1")
        self.root = Path(root)
        self._keep = keep
        self._now = now
        self._guard = threading.Lock()
        self._locks: dict[tuple[str, str], threading.Lock] = {}

    def _dir(self, kind: str, id: str) -> Path:
        check_name(kind, "resource kind")
        check_name(id, "resource id")
        return self.root / "revisions" / kind / id

    def _lock(self, kind: str, id: str) -> threading.Lock:
        with self._guard:
            return self._locks.setdefault((kind, id), threading.Lock())

    def _files(self, directory: Path) -> list[Path]:
        return sorted(directory.glob("*.json")) if directory.is_dir() else []

    def _next_seq(self, directory: Path, files: list[Path]) -> int:
        try:
            return int((directory / ".seq").read_text(encoding="utf-8"))
        except FileNotFoundError:
            return int(files[-1].stem) + 1 if files else 1

    def snapshot(
        self,
        kind: str,
        id: str,
        data: dict[str, Any] | None,
        actor: str,
        tag: str | None = None,
    ) -> dict[str, Any]:
        """Record the state of a resource before it changes; ``None`` means it did not exist."""
        directory = self._dir(kind, id)
        record_data = json.loads(json.dumps(data, ensure_ascii=False))
        with self._lock(kind, id):
            directory.mkdir(parents=True, exist_ok=True)
            files = self._files(directory)
            seq = self._next_seq(directory, files)
            record = {
                "seq": seq,
                "ts": stamp(self._now()),
                "actor": actor,
                "tag": tag,
                "data": record_data,
            }
            write_atomic(directory / f"{seq:08d}.json", json.dumps(record, ensure_ascii=False))
            # The counter outlives pruned and undone revisions, so a number
            # always refers to one revision and is never handed out twice.
            write_atomic(directory / ".seq", str(seq + 1))
            for stale in files[: max(0, len(files) + 1 - self._keep)]:
                stale.unlink()
        return record

    def list(self, kind: str, id: str) -> list[dict[str, Any]]:
        return [record for path in reversed(self._files(self._dir(kind, id))) if (record := read_json(path))]

    def restorable(self, kind: str, id: str, tag: str) -> bool:
        """Whether the change with this tag can still be undone.

        It can as long as its revision is the resource's latest one.
        """
        files = self._files(self._dir(kind, id))
        record = read_json(files[-1]) if files else None
        return bool(record and record.get("tag") == tag)

    def restore(self, kind: str, id: str, tag: str, store: Any) -> bool:
        """Put a resource back to the state it had before the change with this tag.

        Only the resource's latest revision can be restored: a revision recorded
        after it belongs to a change that came later, and restoring over that
        would discard it. Nothing is restored in that case.
        """
        directory = self._dir(kind, id)
        with self._lock(kind, id):
            files = self._files(directory)
            record = read_json(files[-1]) if files else None
            if not record or record.get("tag") != tag:
                return False
            data = record["data"]
            if data is None:
                store.delete(kind, id)
            else:
                store.put(kind, id, data)
            files[-1].unlink()
        return True

    def pop(self, kind: str, id: str) -> dict[str, Any] | None:
        directory = self._dir(kind, id)
        with self._lock(kind, id):
            files = self._files(directory)
            if not files:
                return None
            record = read_json(files[-1])
            files[-1].unlink()
        return record
