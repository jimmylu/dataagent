from __future__ import annotations

import asyncio
import json
import logging
import threading
import time
from collections.abc import AsyncIterator
from contextlib import suppress
from typing import Any

from genie.workspace.store import stamp, utcnow

logger = logging.getLogger("genie.streaming")

HEARTBEAT_SECONDS = 5.0
POLL_SECONDS = 0.2
DONE = object()


def sse(event: str, data: dict[str, Any], id: int | None = None) -> str:
    head = f"id: {id}\n" if id is not None else ""
    return f"{head}event: {event}\ndata: {json.dumps(data, ensure_ascii=False, default=str)}\n\n"


class StreamedTurn:
    """Work that runs in a worker thread and reaches the client as server-sent events.

    The worker calls ``record`` for everything it produces; the request that
    started it iterates ``stream``. Stopping is cooperative: closing the
    connection or asking the worker to stop sets ``cancel``, which the worker
    checks between the events it produces, so work already in flight (a model
    call, a query) is allowed to return before the turn is abandoned.
    """

    def __init__(self, message_id: str, loop: asyncio.AbstractEventLoop) -> None:
        self.message_id = message_id
        self.queue: asyncio.Queue = asyncio.Queue()
        self.cancel = threading.Event()
        self.status = "running"
        self.error: str | None = None
        self.events: list[dict[str, Any]] = []
        self._seq = 0
        self._loop = loop
        self._thread = threading.Thread(
            target=self._run, name=f"turn-{message_id[:8]}", daemon=True
        )

    def start(self) -> None:
        self._thread.start()

    # --- hooks for subclasses ---------------------------------------------

    def produce(self) -> None:
        """Do the work, calling ``record`` as results arrive. May return early when cancelled."""
        raise NotImplementedError

    def finish(self) -> None:
        """Persist the outcome. Runs after ``produce`` however it ended; must not raise."""

    def settled(self) -> None:
        """Release whatever tracks this turn. Runs last; must not raise."""

    def failure(self, exc: Exception) -> str:
        return str(exc)

    # --- worker -------------------------------------------------------------

    def _run(self) -> None:
        try:
            self.produce()
            self.status = "stopped" if self.cancel.is_set() else "completed"
        except Exception as exc:  # noqa: BLE001 - surfaced to the user as a failed turn
            self.status = "failed"
            self.error = self.failure(exc)
            self.record("error", message=self.error)
        finally:
            with suppress(Exception):
                self.finish()
            self.emit(DONE)
            with suppress(Exception):
                self.settled()

    def record(self, type: str, **payload: Any) -> dict[str, Any]:
        self._seq += 1
        item = {"seq": self._seq, "message_id": self.message_id, "type": type, **payload}
        self.events.append(item)
        self.emit(item)
        return item

    def emit(self, item: Any) -> None:
        try:
            self._loop.call_soon_threadsafe(self.queue.put_nowait, item)
        except RuntimeError:
            pass  # the request's event loop is gone; the turn is still persisted

    # --- request side -------------------------------------------------------

    async def stream(self, request) -> AsyncIterator[str]:
        """Events for this turn, ending with ``done`` once the worker has finished."""
        try:
            idle_since = time.monotonic()
            disconnected = False
            while True:
                try:
                    item = await asyncio.wait_for(self.queue.get(), timeout=POLL_SECONDS)
                except TimeoutError:
                    if not disconnected and await request.is_disconnected():
                        disconnected = True
                        self.cancel.set()
                    # A stop is only honoured at the worker's next event, which can be
                    # far away while a model call is in flight. The connection is still
                    # open until then, so keep it alive: a client that sees nothing for
                    # a while treats the turn as failed instead of stopped.
                    if (
                        not disconnected
                        and time.monotonic() - idle_since >= HEARTBEAT_SECONDS
                    ):
                        idle_since = time.monotonic()
                        yield sse("heartbeat", {"ts": stamp(utcnow())})
                    continue
                if item is DONE:
                    break
                if not disconnected:
                    idle_since = time.monotonic()
                    yield sse(item["type"], item, id=item["seq"])
            if not disconnected:
                yield sse(
                    "done",
                    {"seq": self._seq + 1, "message_id": self.message_id, "status": self.status},
                )
        except Exception:
            logger.debug("stream for %s ended early", self.message_id, exc_info=True)
        finally:
            # Also covers the generator being closed or cancelled by the server.
            self.cancel.set()
