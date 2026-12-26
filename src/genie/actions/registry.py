from __future__ import annotations

import uuid
from collections.abc import Callable
from dataclasses import dataclass, field, replace
from typing import TYPE_CHECKING, Any

from pydantic import BaseModel, ValidationError

from genie.api.errors import ApiError
from genie.policy.identity import Actor, UnknownUser
from genie.workspace import ResourceRef

if TYPE_CHECKING:
    from genie.api.common import Platform


class ActionError(ApiError):
    """An action that could not run: unknown, bad parameters, or a failed handler."""

    def __init__(
        self, code: str, message: str, details: Any = None, status_code: int = 500
    ) -> None:
        super().__init__(status_code, code, message, details)


@dataclass(frozen=True)
class Change:
    """One resource an action wrote or removed, and the revision that can undo it."""

    kind: str
    id: str
    tag: str


@dataclass(frozen=True)
class ResourceTarget:
    """The resource an action acts on: its type, and the parameter that names it.

    A failed action is audited against this, so the log says what the call was
    aimed at even when the handler never got far enough to report it.
    """

    type: str
    id_param: str | None = None

    def resolve(self, params: Any) -> ResourceRef:
        value = params.get(self.id_param) if self.id_param and isinstance(params, dict) else None
        return ResourceRef(self.type, str(value) if value is not None else None)


@dataclass
class ActionContext:
    """Who is acting, and the stores and services they act through.

    Handlers change metadata through ``write`` and ``remove`` rather than the
    store directly: that records a revision before each change, so the action
    can be undone, and lets a failed action roll back what it had written.
    """

    platform: Platform
    actor: Actor
    mutating: bool = True
    tag: str = ""
    changes: list[Change] = field(default_factory=list)

    def write(self, kind: str, id: str, data: dict[str, Any]) -> dict[str, Any]:
        self._check_mutating()
        self._remember(kind, id)
        return self.store.put(kind, id, data)

    def remove(self, kind: str, id: str) -> bool:
        self._check_mutating()
        if self.store.get(kind, id) is not None:
            self._remember(kind, id)
        return self.store.delete(kind, id)

    def snapshot(self, kind: str, id: str, data: dict[str, Any] | None) -> None:
        """Record a revision for a resource that is not in the workspace store.

        The handler has already changed it; the platform's restorer for
        ``kind`` puts it back if the action is rolled back or undone.
        """
        self._check_mutating()
        self.revisions.snapshot(kind, id, data, self.actor.user_id, tag=self.tag)
        self.changes.append(Change(kind=kind, id=id, tag=self.tag))

    def _check_mutating(self) -> None:
        if not self.mutating:
            raise RuntimeError("a read-only action cannot change resources")

    def _remember(self, kind: str, id: str) -> None:
        if any(change.kind == kind and change.id == id for change in self.changes):
            return
        self.revisions.snapshot(kind, id, self.store.get(kind, id), self.actor.user_id, tag=self.tag)
        self.changes.append(Change(kind=kind, id=id, tag=self.tag))

    @property
    def services(self):
        return self.platform.services

    @property
    def store(self):
        return self.platform.store

    @property
    def revisions(self):
        return self.platform.revisions

    @property
    def audit(self):
        return self.platform.audit

    def user(self):
        return self.platform.user(self.actor)

    def permissions(self):
        return self.platform.permissions(self.actor)


@dataclass
class ActionResult:
    data: dict[str, Any] = field(default_factory=dict)
    affected: list[ResourceRef] = field(default_factory=list)
    summary: str = ""
    changes: list[Change] = field(default_factory=list)


@dataclass(frozen=True)
class Action:
    """One thing that can be done on a page. The UI and Genie Code both go through it."""

    name: str
    page: str
    description: str
    params: type[BaseModel]
    handler: Callable[[Any, ActionContext], ActionResult]
    destructive: bool = False
    mutates: bool = True
    resource: ResourceTarget | None = None

    def __post_init__(self) -> None:
        if not self.name:
            raise ValueError("an action needs a name")
        if not isinstance(self.params, type) or not issubclass(self.params, BaseModel):
            raise TypeError("action params must be a pydantic model")


class ActionRegistry:
    def __init__(self) -> None:
        self._actions: dict[str, Action] = {}

    def register(self, action: Action) -> None:
        if action.name in self._actions:
            raise ValueError(f"action already registered: {action.name}")
        self._actions[action.name] = action

    def list(self, page: str | None = None) -> list[Action]:
        return sorted(
            (a for a in self._actions.values() if page is None or a.page == page),
            key=lambda a: a.name,
        )

    def describe(self, page: str | None = None) -> list[dict[str, Any]]:
        return [
            {
                "name": a.name,
                "page": a.page,
                "description": a.description,
                "params_schema": a.params.model_json_schema(),
                "destructive": a.destructive,
                "mutates": a.mutates,
            }
            for a in self.list(page)
        ]

    def invoke(
        self, name: str, params: dict[str, Any], ctx: ActionContext, tag: str | None = None
    ) -> ActionResult:
        """Validate, run and audit one action. Every outcome is audited, success or failure.

        A handler that fails after writing is rolled back, so a failed action
        leaves no half-applied change.
        """
        action = self._actions.get(name)
        if action is None:
            self._fail(ctx, name, f"unknown action: {name}")
            raise ActionError("UNKNOWN_ACTION", f"unknown action: {name}", status_code=404)
        target = action.resource.resolve(params) if action.resource else None

        try:
            validated = action.params.model_validate(params)
        except ValidationError as exc:
            details = [
                {"loc": list(error["loc"]), "message": error["msg"], "type": error["type"]}
                for error in exc.errors()
            ]
            self._fail(ctx, name, f"invalid parameters for {name}", target)
            raise ActionError(
                "INVALID_PARAMS", f"invalid parameters for {name}", details, status_code=422
            )

        try:
            ctx.services.policy.user(ctx.actor.user_id)
        except UnknownUser:
            self._fail(ctx, name, f"unknown user: {ctx.actor.user_id}", target)
            raise ApiError(401, "UNKNOWN_USER", f"unknown user: {ctx.actor.user_id}")

        run = replace(ctx, mutating=action.mutates, tag=tag or uuid.uuid4().hex, changes=[])
        try:
            result = action.handler(validated, run)
        except ApiError as exc:
            self._rollback(run)
            self._fail(ctx, name, exc.message, target)
            raise
        except PermissionError as exc:
            self._rollback(run)
            self._fail(ctx, name, str(exc), target)
            raise ApiError(403, "FORBIDDEN", str(exc))
        except Exception as exc:  # noqa: BLE001 - any handler failure is reported the same way
            self._rollback(run)
            self._fail(ctx, name, f"{name} failed: {exc}", target)
            raise ActionError("ACTION_FAILED", f"{name} failed: {exc}")

        if not isinstance(result, ActionResult):
            self._fail(ctx, name, f"{name} did not return an ActionResult", target)
            raise ActionError("ACTION_FAILED", f"{name} did not return an ActionResult")
        result.changes = run.changes
        ctx.audit.record(
            ctx.actor,
            name,
            result.affected[0] if result.affected else None,
            "success",
            result.summary,
        )
        return result

    def _rollback(self, ctx: ActionContext) -> None:
        for change in reversed(ctx.changes):
            ctx.revisions.restore(
                change.kind,
                change.id,
                change.tag,
                ctx.platform.restorers.get(change.kind, ctx.store),
            )

    def _fail(
        self, ctx: ActionContext, name: str, summary: str, resource: ResourceRef | None = None
    ) -> None:
        ctx.audit.record(ctx.actor, name, resource, "failure", summary)
