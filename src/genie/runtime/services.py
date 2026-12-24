from __future__ import annotations

from dataclasses import dataclass

from genie.backends.base import SqlBackend, TableMeta
from genie.config.settings import Settings
from genie.policy.store import PolicyStore


@dataclass
class Services:
    """Everything an agent needs that is shared across runs."""

    settings: Settings
    backend: SqlBackend
    catalog: dict[str, TableMeta]
    policy: PolicyStore
