"""An agents directory that holds only the shipped sales agent.

Tests that count agents, or that pick "the only agent", must not see whatever
else happens to be in the repository's agents/ directory.
"""

from __future__ import annotations

import shutil
from pathlib import Path

SALES_AGENT = Path(__file__).resolve().parents[1] / "agents" / "sales" / "agent.yaml"


def agents_dir_with_sales_only(agents_dir: Path, source: Path = SALES_AGENT) -> Path:
    """Create ``agents_dir`` with the shipped sales agent as its only agent, and return it."""
    target = Path(agents_dir) / "sales"
    target.mkdir(parents=True, exist_ok=True)
    shutil.copy(source, target / "agent.yaml")
    return Path(agents_dir)
