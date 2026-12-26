from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path

from dotenv import dotenv_values


@dataclass(frozen=True)
class Settings:
    minimax_api_key: str
    minimax_base_url: str
    model: str
    db_path: Path
    agents_dir: Path
    users_file: Path
    workspace_dir: Path | None = None
    web_dist: Path | None = None
    max_rows: int = 1000
    query_timeout_s: float = 10.0
    chat_tool_limit: int = 4
    agent_mode_tool_limit: int = 20
    chat_model_call_limit: int = 8
    agent_mode_model_call_limit: int = 26


def load_settings(root: Path | None = None) -> Settings:
    """Read configuration from the environment, falling back to <root>/.env.

    Environment variables win over the .env file. Nothing is written back to
    os.environ, so this is safe to call from tests.
    """
    root = Path(root) if root is not None else Path.cwd()
    file_values = dotenv_values(root / ".env")

    def get(name: str, default: str | None = None) -> str | None:
        value = os.environ.get(name)
        if value is not None:
            return value
        value = file_values.get(name)
        return value if value is not None else default

    key = get("MINIMAX_API_KEY")
    if not key:
        raise RuntimeError(
            "MINIMAX_API_KEY is not set; copy .env.example to .env and fill it in"
        )
    return Settings(
        minimax_api_key=key,
        minimax_base_url=get("MINIMAX_BASE_URL", "https://api.minimax.cn/v1"),
        model=get("GENIE_MODEL", "MiniMax-M4"),
        db_path=root / "data" / "demo.duckdb",
        agents_dir=root / "agents",
        users_file=root / "config" / "users.yaml",
        workspace_dir=Path(get("GENIE_WORKSPACE_DIR", str(root / "workspace"))),
        web_dist=root / "web" / "dist",
    )
