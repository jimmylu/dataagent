from __future__ import annotations

from genie.policy.sql_guard import SqlGuard
from genie.runtime.services import Services


def guard_for(services: Services, user_id: str, max_rows: int) -> SqlGuard:
    """The guard for a user on the whole platform: every table that user may read."""
    permissions = services.policy.permissions(services.policy.user(user_id))
    return SqlGuard(
        catalog={name: [c.name for c in meta.columns] for name, meta in services.catalog.items()},
        permissions=permissions,
        allowed_tables={name for name in services.catalog if permissions.allows(name)},
        max_rows=max_rows,
    )

