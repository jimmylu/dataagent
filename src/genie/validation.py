"""Field-level validation errors, shared by the documents that are edited in the product."""

from __future__ import annotations

from typing import Any


def field_error(loc: list[Any], message: str, type: str = "value_error") -> dict[str, Any]:
    return {"loc": list(loc), "message": message, "type": type}


class FieldErrors(ValueError):
    """A document that fails its checks, with one error per field."""

    def __init__(self, errors: list[dict[str, Any]]) -> None:
        self.errors = errors
        super().__init__(
            "; ".join(f"{'.'.join(str(part) for part in e['loc'])}: {e['message']}" for e in errors)
        )
