from __future__ import annotations

import contextlib
import json
import os
import re
import tempfile
import threading
from collections.abc import Callable
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

KINDS = ("dashboards", "queries", "chats", "drafts", "evaluations", "code", "history")

_NAME = re.compile(r"^[a-z0-9][a-z0-9_-]{0,63}$")


class InvalidResourceId(ValueError):
    """A kind or resource id that is not a plain lowercase name."""


def check_name(name: str, what: str) -> None:
    if not isinstance(name, str) or not _NAME.match(name):
        raise InvalidResourceId(f"invalid {what}: {name!r}")


def utcnow() -> datetime:
    return datetime.now(UTC)


def stamp(moment: datetime) -> str:
    """Format a moment so that string order equals time order."""
    return moment.astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%S.%fZ")


def write_atomic(path: Path, text: str) -> None:
    """Replace a file in one step: readers see the old or the new content, never a mix."""
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=f".{path.name}.", suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(text)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp, path)
    except BaseException:
        with contextlib.suppress(OSError):
            os.unlink(tmp)
        raise


def read_json(path: Path) -> dict[str, Any] | None:
    try:
        raw = path.read_text(encoding="utf-8")
    except FileNotFoundError:
        return None
    return json.loads(raw)


class ResourceStore:
    """Metadata resources as one JSON file per resource, grouped by kind.

    Single-process by design: a lock per resource serialises read-modify-write,
    and every write is atomic so a crash leaves either the old or the new file.
    """

    def __init__(self, root: Path, now: Callable[[], datetime] = utcnow) -> None:
        self.root = Path(root)
        self._now = now
        self._guard = threading.Lock()
        self._locks: dict[tuple[str, str], threading.Lock] = {}
        for kind in KINDS:
            (self.root / kind).mkdir(parents=True, exist_ok=True)

    def _path(self, kind: str, id: str) -> Path:
        check_name(kind, "resource kind")
        if kind not in KINDS:
            raise InvalidResourceId(f"unknown resource kind: {kind!r}")
        check_name(id, "resource id")
        return self.root / kind / f"{id}.json"

    def _lock(self, kind: str, id: str) -> threading.Lock:
        key = (kind, id)
        with self._guard:
            return self._locks.setdefault(key, threading.Lock())

    def get(self, kind: str, id: str) -> dict[str, Any] | None:
        return read_json(self._path(kind, id))

    def list(self, kind: str) -> list[dict[str, Any]]:
        directory = self._path(kind, "x").parent
        docs = [
            doc
            for path in directory.glob("*.json")
            if not path.name.startswith(".")
            and (doc := read_json(path)) is not None
        ]
        return sorted(docs, key=lambda d: (d.get("updated_at", ""), d["id"]), reverse=True)

    def put(self, kind: str, id: str, data: dict[str, Any]) -> dict[str, Any]:
        path = self._path(kind, id)
        if not isinstance(data, dict):
            raise TypeError("resource data must be a JSON object")
        with self._lock(kind, id):
            existing = read_json(path)
            now = stamp(self._now())
            doc = {
                **data,
                "id": id,
                "created_at": existing["created_at"] if existing else now,
                "updated_at": now,
            }
            write_atomic(path, json.dumps(doc, ensure_ascii=False))
        return doc

    def delete(self, kind: str, id: str) -> bool:
        path = self._path(kind, id)
        with self._lock(kind, id):
            existed = path.exists()
            path.unlink(missing_ok=True)
        return existed
