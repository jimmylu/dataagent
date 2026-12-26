from __future__ import annotations

from pathlib import Path

from fastapi import FastAPI
from fastapi.responses import FileResponse
from fastapi.staticfiles import StaticFiles

from genie.api.errors import ApiError

NO_BUILD_MESSAGE = "the web frontend is not built (web/dist is missing); run `pnpm build` in web/"


def mount_frontend(app: FastAPI, dist: Path) -> None:
    """Serve the built SPA, or explain at the root that it is missing.

    Must be called after every API route: the fallback matches any GET path,
    so anything registered later would be unreachable.
    """
    index = dist / "index.html"
    assets = dist / "assets"
    if assets.is_dir():
        app.mount("/assets", StaticFiles(directory=assets), name="assets")

    if not index.is_file():

        @app.get("/", include_in_schema=False)
        def no_frontend():
            raise ApiError(404, "NOT_FOUND", NO_BUILD_MESSAGE)

        return

    @app.api_route(
        "/api/{rest:path}",
        methods=["GET", "POST", "PUT", "PATCH", "DELETE"],
        include_in_schema=False,
    )
    def unknown_api(rest: str):
        # Without this, an unknown API path would match the SPA fallback below
        # and answer 405 for every method but GET.
        raise ApiError(404, "NOT_FOUND", f"unknown endpoint: /api/{rest}")

    @app.get("/{path:path}", include_in_schema=False)
    def spa(path: str):
        candidate = (dist / path).resolve() if path else None
        if (
            candidate is not None
            and candidate.is_relative_to(dist.resolve())
            and candidate.is_file()
        ):
            return FileResponse(candidate)
        # Unknown paths are client routes: hand them the app shell.
        return FileResponse(index)
