from __future__ import annotations

from pathlib import Path

from genie.backends.duckdb_backend import DuckDbBackend
from genie.config.settings import load_settings
from genie.policy.identity import UnknownUser
from genie.policy.store import PolicyStore
from genie.runtime.services import Services

DEFAULT_USER = "alice"


class StartupError(Exception):
    """A session cannot start. The message says what the user should do."""


def prepare_services(
    root: Path | None = None, user_id: str = DEFAULT_USER
) -> tuple[Services, str]:
    """Build the services a session needs, or explain why it cannot start.

    Returns the services and the identity the session runs as. Configuration is
    read from the environment, falling back to <root>/.env; nothing is written
    back to the environment.
    """
    try:
        settings = load_settings(root)
    except RuntimeError as exc:
        raise StartupError(str(exc)) from exc
    if not settings.db_path.exists():
        raise StartupError(
            f"database {settings.db_path} not found; run `genie seed` first"
        )
    policy = PolicyStore.from_file(settings.users_file)
    try:
        policy.user(user_id)
    except UnknownUser as exc:
        known = ", ".join(policy.user_ids())
        raise StartupError(f"unknown user {user_id}; known users: {known}") from exc
    backend = DuckDbBackend(settings.db_path, timeout_s=settings.query_timeout_s)
    return (
        Services(
            settings=settings,
            backend=backend,
            catalog=backend.tables(),
            policy=policy,
        ),
        user_id,
    )
