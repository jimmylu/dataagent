from __future__ import annotations

import asyncio
import json
import threading
import uuid
from typing import Any

from langchain_core.messages import AIMessage, HumanMessage, SystemMessage

from genie.actions import ActionContext
from genie.actions.common import COMMON_PAGE
from genie.api.errors import ApiError
from genie.code.agent import (
    PAGE_NAMES,
    PAGES,
    CodeContext,
    CodeTurnStream,
    StateChanged,
    Step,
    StepFinished,
    StepStarted,
    compile_code_agent,
    step_result,
    tool_name,
)
from genie.policy.identity import GENIE_CODE, Actor
from genie.session.events import TextDelta
from genie.session.history import dump_messages, load_messages
from genie.streaming import StreamedTurn
from genie.workspace import ResourceRef
from genie.workspace.store import stamp, utcnow

HISTORY_TURNS = 20
MAX_SUMMARY_BYTES = 32_000
# What a step looks like once it is settled, by the runner or by the user.
SETTLED = ("done", "failed", "cancelled", "undone")


def system_block(turn: dict[str, Any]) -> str:
    """What the model sees of the page: where the user is, what is selected, what the page holds."""
    context = turn["context"]
    page = context["page"]
    lines = [f"【当前页面】{PAGE_NAMES[page]}（{page}）"]
    if context.get("title"):
        lines.append(f"【页面标题】{context['title']}")
    selection = context.get("selection")
    if selection:
        lines.append(f"【选中对象】{selection['type']}: {selection['id']}")
    if context.get("summary") is not None:
        lines += ["【页面内容摘要】", json.dumps(context["summary"], ensure_ascii=False, indent=2)]
    return "\n".join(lines)


def user_block(turn: dict[str, Any], notes: list[str]) -> str:
    """The user's own words, with what happened on the page since the last answer."""
    lines: list[str] = []
    if notes:
        lines += ["【自上次回答以来的事件】", *[f"- {note}" for note in notes]]
    lines += ["【用户消息】", turn["text"]]
    return "\n".join(lines)


class CodeService:
    """Genie Code: one ongoing conversation per user, acting on the page each message comes from.

    Actions run through the same registry as the UI, as an actor of kind
    ``genie-code`` carrying the user's identity, so permissions and audit apply
    unchanged. The compiled graph is cached per page and rebuilt when that
    page's actions change.
    """

    def __init__(self, platform: Any) -> None:
        self._platform = platform
        self._guard = threading.Lock()
        self._doc_lock = threading.RLock()  # re-entered: every document change loads it first
        self._cache: dict[str, tuple[tuple[str, ...], Any]] = {}
        self._runner: CodeTurn | None = None

    def invalidate(self) -> None:
        """Drop compiled graphs, e.g. after actions were registered or changed."""
        with self._guard:
            self._cache.clear()

    def is_running(self) -> bool:
        with self._guard:
            return self._runner is not None

    # --- conversation -----------------------------------------------------

    def conversation(self, actor: Actor) -> dict[str, Any]:
        doc = self._load(actor)
        return {key: doc[key] for key in ("id", "owner", "created_at", "updated_at", "messages")}

    def start_turn(self, actor: Actor, text: str, context: dict[str, Any]) -> CodeTurn:
        if context["page"] not in PAGES:
            raise ApiError(422, "VALIDATION_ERROR", f"unknown page: {context['page']}")
        summary = context.get("summary")
        if summary is not None and len(json.dumps(summary, ensure_ascii=False).encode()) > MAX_SUMMARY_BYTES:
            raise ApiError(422, "VALIDATION_ERROR", "page summary is too large")
        with self._guard:
            if self._runner is not None:
                raise ApiError(409, "TURN_RUNNING", "a Genie Code turn is already running")
        with self._doc_lock:
            doc = self._load(actor)
            notes = doc.get("notes", [])
            doc["notes"] = []
            message_id = uuid.uuid4().hex
            doc["messages"].append(
                {
                    "id": message_id,
                    "text": text,
                    "page": context["page"],
                    "context": context,
                    "user_id": actor.user_id,
                    "status": "running",
                    "events": [],
                    "steps": [],
                    "error": None,
                    "created_at": stamp(utcnow()),
                    "completed_at": None,
                }
            )
            doc = self._platform.store.put("code", doc["id"], doc)
        runner = CodeTurn(self, doc, message_id, actor, notes, asyncio.get_running_loop())
        with self._guard:
            self._runner = runner
        runner.start()
        return runner

    def stop(self, actor: Actor, turn_id: str) -> dict[str, str]:
        turn = self._turn(self._load(actor), turn_id)
        with self._guard:
            runner = self._runner
        if runner is None or runner.message_id != turn_id:
            return {"status": turn["status"]}
        runner.cancel.set()
        return {"status": "stopping"}

    # --- steps ------------------------------------------------------------

    def confirm(self, actor: Actor, turn_id: str, step_id: str) -> dict[str, Any]:
        """Execute a destructive action the user has now approved."""
        with self._doc_lock:
            doc, step = self._step(actor, turn_id, step_id)
            if step["status"] != "pending_confirmation":
                raise ApiError(409, "NOT_PENDING", "this step is not waiting for confirmation")
            turn = self._turn(doc, turn_id)
            action = next(
                (a for a in self._platform.actions.list() if a.name == step["action"]), None
            )
            if action is None:
                raise ApiError(404, "NOT_FOUND", f"unknown action: {step['action']}")
            code_actor = Actor(actor.user_id, GENIE_CODE)
            try:
                result = self._platform.actions.invoke(
                    action.name,
                    step["params"],
                    ActionContext(platform=self._platform, actor=code_actor),
                    tag=step["id"],
                )
            except ApiError as exc:
                step.update(status="failed", error=exc.message)
                note = f"用户确认了步骤 {step['action']}，但执行失败：{exc.message}"
            else:
                step.update(
                    status="done",
                    summary=result.summary,
                    error=None,
                    affected=[ref.as_dict() for ref in result.affected],
                    changes=[
                        {"kind": c.kind, "id": c.id, "tag": c.tag} for c in result.changes
                    ],
                    result=step_result(result.data),
                )
                note = f"用户确认了步骤 {step['action']}，已执行：{result.summary}"
            self._note(doc, turn, note, step)
            return {"step": step, "changed": step["affected"] if step["status"] == "done" else []}

    def cancel(self, actor: Actor, turn_id: str, step_id: str) -> dict[str, Any]:
        with self._doc_lock:
            doc, step = self._step(actor, turn_id, step_id)
            if step["status"] != "pending_confirmation":
                raise ApiError(409, "NOT_PENDING", "this step is not waiting for confirmation")
            step["status"] = "cancelled"
            self._note(doc, self._turn(doc, turn_id), f"用户取消了步骤 {step['action']}，该操作未执行。", step)
            return {"step": step, "changed": []}

    def undo(self, actor: Actor, turn_id: str, step_id: str) -> dict[str, Any]:
        """Put back what a finished step changed.

        Every change this turn made is checked first. If any of them has been
        superseded by a later change, the undo is refused and nothing is restored.
        """
        with self._doc_lock:
            doc, step = self._step(actor, turn_id, step_id)
            if step["status"] != "done" or not step.get("changes"):
                raise ApiError(409, "NOT_UNDOABLE", "该步骤没有可撤销的版本")
            turn = self._turn(doc, turn_id)
            if not self._restorable(turn):
                raise ApiError(409, "NOT_UNDOABLE", "这一轮里有改动已被之后的步骤覆盖，无法撤销")
            restored = [
                change
                for change in reversed(step["changes"])
                if self._platform.revisions.restore(
                    change["kind"],
                    change["id"],
                    change["tag"],
                    self._platform.restorers.get(change["kind"], self._platform.store),
                )
            ]
            if not restored:
                raise ApiError(409, "NOT_UNDOABLE", "该步骤没有可撤销的版本")
            step["status"] = "undone"
            note = f"用户撤销了步骤 {step['action']}，相关内容已恢复到执行前的版本。"
            self._note(doc, turn, note, step)
            first = step["affected"][0] if step["affected"] else None
            self._platform.audit.record(
                actor,
                "code.undo",
                ResourceRef(first["type"], first["id"]) if first else None,
                "success",
                note,
            )
            return {"step": step, "changed": step["affected"]}

    # --- internals --------------------------------------------------------

    def _load(self, actor: Actor) -> dict[str, Any]:
        """The user's one conversation, created on first use.

        Finding and creating is one step under the document lock: two requests
        arriving together must not each create a conversation.
        """
        store = self._platform.store
        with self._doc_lock:
            for doc in store.list("code"):
                if doc.get("owner") == actor.user_id:
                    return doc
            return store.put(
                "code",
                uuid.uuid4().hex,
                {"owner": actor.user_id, "messages": [], "history": [], "notes": []},
            )

    def _turn(self, doc: dict[str, Any], turn_id: str) -> dict[str, Any]:
        turn = next((m for m in doc["messages"] if m["id"] == turn_id), None)
        if turn is None:
            raise ApiError(404, "NOT_FOUND", f"unknown turn: {turn_id}")
        return turn

    def _step(self, actor: Actor, turn_id: str, step_id: str) -> tuple[dict[str, Any], dict[str, Any]]:
        doc = self._load(actor)
        step = next((s for s in self._turn(doc, turn_id)["steps"] if s["id"] == step_id), None)
        if step is None:
            raise ApiError(404, "NOT_FOUND", f"unknown step: {step_id}")
        return doc, step

    def _note(self, doc: dict[str, Any], turn: dict[str, Any], note: str, step: dict[str, Any]) -> None:
        """Record what the user decided, for Genie Code to read with the next message."""
        doc.setdefault("notes", []).append(note)
        self._refresh_undoable(doc)
        self._platform.store.put("code", doc["id"], doc)

    def _restorable(self, turn: dict[str, Any]) -> bool:
        """Whether every change this turn made can still be undone."""
        revisions = self._platform.revisions
        return all(
            revisions.restorable(change["kind"], change["id"], change["tag"])
            for step in turn["steps"]
            if step["status"] == "done"
            for change in step.get("changes", [])
        )

    def _refresh_undoable(self, doc: dict[str, Any]) -> None:
        """Mark the steps that can be undone right now, across the whole conversation.

        A turn is undone as a whole or not at all: once a later change has
        superseded any change it made, none of its steps offers undo.
        """
        for turn in doc["messages"]:
            restorable = self._restorable(turn)
            for step in turn["steps"]:
                step["undoable"] = restorable and step["status"] == "done" and bool(step.get("changes"))

    def _persist(self, runner: CodeTurn) -> None:
        """Write a running turn's steps and events so far, so a reload mid-turn sees them."""
        with self._doc_lock:
            store = self._platform.store
            doc = store.get("code", runner.doc_id)
            if doc is None:
                return
            turn = self._turn(doc, runner.message_id)
            turn["steps"] = self._steps(turn, runner)
            turn["events"] = list(runner.events)
            self._refresh_undoable(doc)
            store.put("code", doc["id"], doc)

    def _steps(self, turn: dict[str, Any], runner: CodeTurn) -> list[dict[str, Any]]:
        """The runner's steps, with the user's decisions kept.

        A destructive step does not stop the turn, so the user can confirm or
        cancel one, or undo a finished one, while the turn is still running.
        The document holds that decision and the runner never saw it: its copy
        must not put the step back to waiting for one, or a destructive action
        could be confirmed a second time.
        """
        decided = {s["id"]: s for s in turn.get("steps", []) if s["status"] in SETTLED}
        return [decided.get(step.id, step.as_dict()) for step in runner.steps.values()]

    def _page_actions(self, page: str) -> list:
        registry = self._platform.actions
        return [*registry.list(page), *registry.list(COMMON_PAGE)]

    def _compiled(self, page: str) -> Any:
        actions = self._page_actions(page)
        signature = tuple(a.name for a in actions)
        with self._guard:
            cached = self._cache.get(page)
        if cached is not None and cached[0] == signature:
            return cached[1]
        others = {p: self._platform.actions.list(p) for p in PAGES if p != page}
        compiled = compile_code_agent(
            self._platform,
            self._platform.make_model(self._platform.services.settings),
            page,
            actions,
            others,
        )
        with self._guard:
            self._cache[page] = (signature, compiled)
        return compiled

    def _finalize(self, runner: CodeTurn) -> None:
        with self._doc_lock:
            store = self._platform.store
            doc = store.get("code", runner.doc_id)
            if doc is None:
                return
            turn = self._turn(doc, runner.message_id)
            answer = "".join(e["text"] for e in runner.events if e["type"] == "text")
            turn.update(
                status=runner.status,
                events=runner.events,
                steps=self._steps(turn, runner),
                error=runner.error,
                completed_at=stamp(utcnow()),
            )
            self._refresh_undoable(doc)
            # History keeps the plain words; the page context belongs to the turn it
            # came with and is shown again only when that page is current.
            group = [HumanMessage(turn["text"])]
            if runner.status == "completed":
                group.extend(runner.new_messages)
            elif answer:
                group.append(AIMessage(answer))
            doc["history"] = [*doc.get("history", []), dump_messages(group)][-HISTORY_TURNS:]
            store.put("code", doc["id"], doc)

    def _finished(self, runner: CodeTurn) -> None:
        with self._guard:
            if self._runner is runner:
                self._runner = None


class CodeTurn(StreamedTurn):
    """One Genie Code turn: the agent's text and the steps of the actions it calls."""

    def __init__(
        self,
        service: CodeService,
        doc: dict[str, Any],
        message_id: str,
        actor: Actor,
        notes: list[str],
        loop: asyncio.AbstractEventLoop,
    ) -> None:
        super().__init__(message_id, loop)
        self._service = service
        self._platform = service._platform
        self.doc_id = doc["id"]
        self.steps: dict[str, Step] = {}
        self.new_messages: list = []
        self.user_message = HumanMessage(user_block(doc["messages"][-1], notes))
        # The page context is part of this turn's input, not of the user's words, and
        # not of the compiled graph: the graph stays cached per page.
        self.system_message = SystemMessage(system_block(doc["messages"][-1]))
        self._history = load_messages(doc.get("history", []))
        # Genie Code acts on the user's behalf: same identity, its own actor kind.
        self._context = CodeContext(actor=Actor(actor.user_id, GENIE_CODE))
        self._page = doc["messages"][-1]["page"]
        self._settled: set[str] = set()
        self._stream: CodeTurnStream | None = None

    def produce(self) -> None:
        actions = {tool_name(a.name): a for a in self._service._page_actions(self._page)}
        self._stream = CodeTurnStream(
            self._service._compiled(self._page),
            [*self._history, self.system_message, self.user_message],
            self._context,
            actions,
            self._platform.audit,
            self.steps,
        )
        try:
            for event in self._stream:
                if self.cancel.is_set():
                    break
                match event:
                    case TextDelta():
                        self.record("text", text=event.text)
                    case StepStarted():
                        self.record("step", step=event.step)
                        self._service._persist(self)
                    case StepFinished():
                        self._settle(event.step)
                    case StateChanged():
                        self.record("state_changed", resources=event.resources)
        finally:
            self.new_messages = list(self._stream.new_messages)
            self._stream.close()

    def finish(self) -> None:
        # Tool calls the turn never got to are shown as cancelled, not left running.
        for step in self.steps.values():
            if step.id not in self._settled:
                if step.status == "running":
                    step.status = "cancelled"
                self._settle(step.as_dict())
        self._service._finalize(self)

    def settled(self) -> None:
        self._service._finished(self)

    def failure(self, exc: Exception) -> str:
        return f"本轮执行失败：{exc}"

    def _settle(self, step: dict[str, Any]) -> None:
        self._settled.add(step["id"])
        self.record("step", step=step)
        self._service._persist(self)
