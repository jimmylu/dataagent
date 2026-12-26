from __future__ import annotations

import logging
from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any

from fastapi import Depends, FastAPI, Request
from fastapi.exception_handlers import (
    http_exception_handler,
    request_validation_exception_handler,
)
from fastapi.exceptions import RequestValidationError
from fastapi.responses import JSONResponse
from starlette.exceptions import HTTPException as StarletteHTTPException
from starlette.middleware.errors import ServerErrorMiddleware
from starlette.responses import Response

from genie.actions import ActionContext, ActionRegistry
from genie.agents.registry import AgentRegistry
from genie.api.errors import ApiError
from genie.chat import ChatService
from genie.policy.identity import USER, Actor, UnknownUser, User
from genie.policy.store import Permissions
from genie.runtime.services import Services
from genie.workspace import AuditLog, ResourceStore, Revisions

logger = logging.getLogger("genie.api")

_HTTP_CODES = {
    401: "UNAUTHENTICATED",
    403: "FORBIDDEN",
    404: "NOT_FOUND",
    405: "METHOD_NOT_ALLOWED",
}


def error_body(code: str, message: str, details: Any = None) -> dict[str, Any]:
    return {"error": {"code": code, "message": message, "details": details}}


def is_legacy_path(path: str) -> bool:
    """Is this one of the interfaces that existed before the platform?

    Matching is on whole path segments: `/api/v1/agent-definitions` is a platform
    path, not an `/api/v1/agents` one.
    """
    return path == "/api/v1/agents" or path.startswith(("/api/v1/agents/", "/api/v1/one/"))


def install_error_handlers(app: FastAPI) -> None:
    """Every error leaves the platform API in one shape: {"error": {"code", "message", "details"}}.

    The interfaces that existed before the platform (`/api/v1/agents`, `/api/v1/one/`)
    keep the bodies they always had: ApiError answers `{"error": {"code", "message"}}`,
    and request validation errors, HTTP exceptions and unexpected errors are left to
    the framework.
    """
    # What the framework answers for an unexpected error when no handler is installed.
    framework_default = ServerErrorMiddleware(app, debug=app.debug)

    @app.exception_handler(ApiError)
    async def api_error(request: Request, exc: ApiError) -> JSONResponse:
        if is_legacy_path(request.url.path):
            return JSONResponse(
                status_code=exc.status_code,
                content={"error": {"code": exc.code, "message": exc.message}},
            )
        return JSONResponse(
            status_code=exc.status_code, content=error_body(exc.code, exc.message, exc.details)
        )

    @app.exception_handler(RequestValidationError)
    async def validation_error(request: Request, exc: RequestValidationError) -> Response:
        if is_legacy_path(request.url.path):
            return await request_validation_exception_handler(request, exc)
        details = [
            {"loc": list(error["loc"]), "message": error["msg"], "type": error["type"]}
            for error in exc.errors()
        ]
        return JSONResponse(
            status_code=422, content=error_body("VALIDATION_ERROR", "request validation failed", details)
        )

    @app.exception_handler(StarletteHTTPException)
    async def http_error(request: Request, exc: StarletteHTTPException) -> Response:
        if is_legacy_path(request.url.path):
            return await http_exception_handler(request, exc)
        code = _HTTP_CODES.get(exc.status_code, f"HTTP_{exc.status_code}")
        return JSONResponse(
            status_code=exc.status_code,
            content=error_body(code, str(exc.detail)),
            headers=getattr(exc, "headers", None),
        )

    @app.exception_handler(Exception)
    async def internal_error(request: Request, exc: Exception) -> Response:
        if is_legacy_path(request.url.path):
            return framework_default.error_response(request, exc)
        logger.exception("unhandled error on %s %s", request.method, request.url.path)
        return JSONResponse(status_code=500, content=error_body("INTERNAL_ERROR", "internal server error"))


@dataclass
class Platform:
    """What the product surfaces share: services, metadata stores and the model factory."""

    services: Services
    store: ResourceStore
    revisions: Revisions
    audit: AuditLog
    registry: AgentRegistry
    make_model: Callable
    actions: ActionRegistry
    chat: ChatService
    # Set by the app factory: Genie Code runs on the platform, and the platform
    # is what it needs, so it cannot be built until the platform exists.
    code: Any = None
    evaluations: Any = None
    # How to put back resources that are not in the workspace store, by kind:
    # agent definition files and the policy file.
    restorers: dict[str, Any] = field(default_factory=dict)

    def user(self, actor: Actor) -> User:
        return self.services.policy.user(actor.user_id)

    def permissions(self, actor: Actor) -> Permissions:
        return self.services.policy.permissions(self.user(actor))


def get_platform(request: Request) -> Platform:
    return request.app.state.platform


def act(
    platform: Platform, actor: Actor, action: str, params: dict[str, Any] | None = None, **keywords: Any
) -> dict[str, Any]:
    """The routes are thin wrappers: every change goes through the action registry.

    Parameters can be passed as a mapping, as keywords, or both; a request body
    whose keys are the caller's own parameter names has to go in as a mapping.
    """
    return platform.actions.invoke(
        action, {**(params or {}), **keywords}, ActionContext(platform=platform, actor=actor)
    ).data


def current_actor(request: Request, platform: Platform = Depends(get_platform)) -> Actor:
    """Resolve the demo identity from X-User-Id; 401 when it is missing or unknown."""
    user_id = request.headers.get("X-User-Id")
    if not user_id:
        raise ApiError(401, "MISSING_IDENTITY", "the X-User-Id header is required")
    try:
        platform.services.policy.user(user_id)
    except UnknownUser:
        raise ApiError(401, "UNKNOWN_USER", f"unknown user: {user_id}")
    return Actor(user_id=user_id, kind=USER)
