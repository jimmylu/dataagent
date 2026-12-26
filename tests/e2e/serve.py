"""Start the real API for end-to-end tests: a rule-based model, an isolated copy of the data.

Nothing outside the temporary root is read or written: the demo database, the
agent definitions, the policy file and the workspace are all created there, so a
run cannot change the repository. The built frontend (web/dist) is served by the
same process, as `genie serve` does.

The server stops when the process that started it is gone, or when it is asked
to stop (Playwright sends SIGTERM to its process group when the run ends).
Without that, the server would keep the port and serve its stale data to the
next run.

    uv run python -m tests.e2e.serve --port 8765
"""

from __future__ import annotations

import argparse
import os
import shutil
import signal
import tempfile
import threading
import time
from pathlib import Path

import uvicorn

from genie.api.app import create_app
from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import DEMO_AS_OF, seed_demo_db
from genie.config.settings import Settings
from genie.policy.store import PolicyStore
from genie.runtime.services import Services
from tests.agents_dir import agents_dir_with_sales_only
from tests.e2e.model import RuleBasedChatModel

REPO = Path(__file__).resolve().parents[2]


def build_app(root: Path, repo: Path = REPO):
    """The product app, with every file it reads or writes under ``root``."""
    dist = repo / "web" / "dist"
    if not (dist / "index.html").is_file():
        raise SystemExit("web/dist is missing; run `pnpm build` in web/ first")

    root.mkdir(parents=True, exist_ok=True)
    db_path = root / "demo.duckdb"
    # The same pinned anchor as the Python tests: an end-to-end run must see the
    # same data whatever day it runs on.
    seed_demo_db(db_path, today=DEMO_AS_OF)
    # Only the shipped sales agent: what else is in the repository's agents/
    # directory must not change what an end-to-end run sees.
    agents_dir_with_sales_only(root / "agents", repo / "agents" / "sales" / "agent.yaml")
    shutil.copy(repo / "config" / "users.yaml", root / "users.yaml")

    settings = Settings(
        minimax_api_key="e2e",
        minimax_base_url="https://example.test/v1",
        model="e2e-rules",
        db_path=db_path,
        agents_dir=root / "agents",
        users_file=root / "users.yaml",
        workspace_dir=root / "workspace",
        web_dist=dist,
    )
    backend = DuckDbBackend(db_path, timeout_s=settings.query_timeout_s)
    services = Services(
        settings=settings,
        backend=backend,
        catalog=backend.tables(),
        policy=PolicyStore.from_file(settings.users_file),
    )
    return create_app(services, model_factory=lambda _settings: RuleBasedChatModel())


def stop_when_orphaned(parent: int) -> None:
    """Ask the server to shut down once its parent process is gone."""

    def watch() -> None:
        while os.getppid() == parent:
            time.sleep(1.0)
        os.kill(os.getpid(), signal.SIGTERM)

    threading.Thread(target=watch, daemon=True).start()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--root", type=Path, default=None, help="where to put the data (default: a new temp dir)")
    args = parser.parse_args()

    stop_when_orphaned(os.getppid())
    if args.root is not None:
        run(args.root, args.host, args.port)
        return
    # The default data root goes when the server does: the database, definitions
    # and workspace of one run never reach the next one or stay behind on disk.
    with tempfile.TemporaryDirectory(prefix="genie-e2e-") as temp:
        run(Path(temp), args.host, args.port)


def run(root: Path, host: str, port: int) -> None:
    print(f"e2e data root: {root}", flush=True)
    # Do not wait for a connection that never closes: a run must be able to stop.
    server = uvicorn.Server(
        uvicorn.Config(build_app(root), host=host, port=port, log_level="warning", timeout_graceful_shutdown=5)
    )
    # More than one stop signal can arrive: the whole process group gets SIGTERM,
    # and the watchdog sends one more once the parent is gone. uvicorn also raises
    # the signal again, with the handler that was in place before it started, once
    # its shutdown is done. Letting every one of them only ask the server to exit
    # keeps the caller's cleanup from being interrupted half-way.
    signal.signal(signal.SIGTERM, lambda *_: setattr(server, "should_exit", True))
    server.run()


if __name__ == "__main__":
    main()
