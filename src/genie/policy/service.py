from __future__ import annotations

import copy
import re
import threading
from collections.abc import Callable
from fnmatch import fnmatch
from pathlib import Path
from typing import Any

import sqlglot
import yaml
from sqlglot import exp
from sqlglot.errors import SqlglotError

from genie.api.errors import ApiError
from genie.backends.base import TableMeta
from genie.policy.identity import UnknownUser
from genie.policy.sql_guard import DIALECT
from genie.runtime.services import Services
from genie.validation import FieldErrors, field_error
from genie.workspace.store import write_atomic

NAME = re.compile(r"^[a-z0-9][a-z0-9_-]{0,63}$")
NAME_MESSAGE = "名称只能由小写字母、数字、下划线与连字符组成，以字母或数字开头，最长 64 个字符"
HEADER = "# 用户 → 组 → 表/行/列规则。由治理页面保存；演示级策略，未接入真实认证。\n"
GROUP_KEYS = ("tables", "row_filters", "column_masks")
_CLAUSES = ("expressions", "from", "where")  # what a query that is nothing but WHERE has

# Reading the policy, checking it and writing it back must not interleave with
# another change to it.
_writes = threading.Lock()


class PolicyInvalid(FieldErrors):
    """A policy that fails the checks saving applies, with one error per field."""


class UnknownTable(LookupError):
    pass


def api_error(exc: Exception) -> ApiError:
    """The API's answer to a refusal from the policy service."""
    if isinstance(exc, PolicyInvalid):
        return ApiError(422, "VALIDATION_ERROR", "policy is invalid", exc.errors)
    return ApiError(404, "NOT_FOUND", f"not found: {exc}")


def _is_expression(sql: Any) -> bool:
    """A SQL expression: the text must parse as the whole WHERE clause of a query.

    Anything else, a statement or a second statement or half an expression, is
    rejected here rather than breaking every query on the table it is applied to.
    """
    if not isinstance(sql, str) or not sql.strip():
        return False
    try:
        tree = sqlglot.parse_one(f"SELECT 1 WHERE {sql}", read=DIALECT)
    except SqlglotError:
        return False
    if not isinstance(tree, exp.Select) or tree.args.get("where") is None:
        return False
    return not any(value for key, value in tree.args.items() if key not in _CLAUSES)


def _items(value: Any, loc: list[Any], errors: list[dict[str, Any]]) -> list[Any]:
    if not isinstance(value, list):
        errors.append(field_error(loc, "必须是列表"))
        return []
    return value


def _known_keys(mapping: dict[str, Any], allowed: tuple[str, ...], loc: list[Any], errors: list[dict[str, Any]]) -> None:
    for key in mapping:
        if key not in allowed:
            errors.append(field_error([*loc, key], f"未知字段：{key}"))


def _rules(value: Any, loc: list[Any], errors: list[dict[str, Any]], allowed: tuple[str, ...]) -> list[dict[str, Any]]:
    rules: list[dict[str, Any]] = []
    for index, rule in enumerate(_items(value, loc, errors)):
        base = [*loc, index]
        if not isinstance(rule, dict):
            errors.append(field_error(base, "必须是对象"))
            continue
        _known_keys(rule, allowed, base, errors)
        rules.append(rule)
    return rules


def validate_policy(data: Any, catalog: dict[str, TableMeta]) -> dict[str, Any]:
    """Check a policy document and return it in its canonical shape.

    Tables are checked against the catalog: a table permission is a pattern and
    must match at least one table; row filters and column masks name one table
    and, for a mask, one of its columns. Row filters and masks must be SQL
    expressions, since they are spliced into queries.
    """
    if not isinstance(data, dict):
        raise PolicyInvalid([field_error([], "策略必须是对象")])
    errors: list[dict[str, Any]] = []
    _known_keys(data, ("users", "groups"), [], errors)

    raw_users = data.get("users", {})
    raw_groups = data.get("groups", {})
    if not isinstance(raw_users, dict):
        errors.append(field_error(["users"], "必须是对象"))
        raw_users = {}
    if not isinstance(raw_groups, dict):
        errors.append(field_error(["groups"], "必须是对象"))
        raw_groups = {}

    groups: dict[str, Any] = {}
    for name, definition in raw_groups.items():
        loc = ["groups", name]
        if not isinstance(name, str) or not NAME.match(name):
            errors.append(field_error(loc, NAME_MESSAGE))
            continue
        if not isinstance(definition, dict):
            errors.append(field_error(loc, "组必须是对象"))
            continue
        _known_keys(definition, GROUP_KEYS, loc, errors)

        tables: list[str] = []
        for index, table in enumerate(_items(definition.get("tables", []), [*loc, "tables"], errors)):
            if not isinstance(table, str) or not any(fnmatch(known, table) for known in catalog):
                errors.append(field_error([*loc, "tables", index], f"表不存在：{table}"))
            else:
                tables.append(table)

        row_filters: list[dict[str, Any]] = []
        for index, rule in enumerate(
            _rules(definition.get("row_filters", []), [*loc, "row_filters"], errors, ("table", "sql"))
        ):
            base = [*loc, "row_filters", index]
            table, sql = rule.get("table"), rule.get("sql")
            if not isinstance(table, str) or table not in catalog:
                errors.append(field_error([*base, "table"], f"表不存在：{table}"))
            if not _is_expression(sql):
                errors.append(field_error([*base, "sql"], "行过滤必须是合法的 SQL 表达式"))
            if isinstance(table, str) and table in catalog and _is_expression(sql):
                row_filters.append({"table": table, "sql": sql})

        column_masks: list[dict[str, Any]] = []
        for index, rule in enumerate(
            _rules(
                definition.get("column_masks", []),
                [*loc, "column_masks"],
                errors,
                ("table", "column", "sql"),
            )
        ):
            base = [*loc, "column_masks", index]
            table, column, sql = rule.get("table"), rule.get("column"), rule.get("sql")
            meta = catalog.get(table) if isinstance(table, str) else None
            if meta is None:
                errors.append(field_error([*base, "table"], f"表不存在：{table}"))
            elif not isinstance(column, str) or column not in {c.name for c in meta.columns}:
                errors.append(field_error([*base, "column"], f"列不存在：{table}.{column}"))
            if not _is_expression(sql):
                errors.append(field_error([*base, "sql"], "列掩码必须是合法的 SQL 表达式"))
            if meta is not None and isinstance(column, str) and _is_expression(sql):
                column_masks.append({"table": table, "column": column, "sql": sql})

        groups[name] = {"tables": tables, "row_filters": row_filters, "column_masks": column_masks}

    users: dict[str, Any] = {}
    for user_id, entry in raw_users.items():
        loc = ["users", user_id]
        if not isinstance(user_id, str) or not NAME.match(user_id):
            errors.append(field_error(loc, NAME_MESSAGE))
            continue
        if not isinstance(entry, dict):
            errors.append(field_error(loc, "用户必须是对象"))
            continue
        _known_keys(entry, ("groups",), loc, errors)
        names = _items(entry.get("groups", []), [*loc, "groups"], errors)
        for index, name in enumerate(names):
            if not isinstance(name, str) or name not in raw_groups:
                errors.append(field_error([*loc, "groups", index], f"组不存在：{name}"))
        users[user_id] = {"groups": [name for name in names if isinstance(name, str)]}

    if errors:
        raise PolicyInvalid(errors)
    return {"users": users, "groups": groups}


def _normalized(data: Any) -> dict[str, Any]:
    """The document as stored, with every group listing all three kinds of rule."""
    data = data if isinstance(data, dict) else {}
    users = data.get("users") if isinstance(data.get("users"), dict) else {}
    groups = data.get("groups") if isinstance(data.get("groups"), dict) else {}
    return {
        "users": {user_id: {"groups": list(entry.get("groups", []))} for user_id, entry in users.items()},
        "groups": {
            name: {key: list(definition.get(key, [])) for key in GROUP_KEYS}
            for name, definition in groups.items()
        },
    }


ENVELOPE_KEYS = ("policy", "demo", "notice")


def _document(envelope: Any) -> Any:
    """The policy document inside the API envelope.

    ``demo`` and ``notice`` are accepted so that what a read returns can be
    sent back as it is; every other key is refused.
    """
    if not isinstance(envelope, dict):
        raise PolicyInvalid([field_error(["policy"], "策略必须是对象")])
    errors = [
        field_error([key], f"未知字段：{key}") for key in envelope if key not in ENVELOPE_KEYS
    ]
    document = envelope.get("policy")
    if not isinstance(document, dict):
        errors.append(field_error(["policy"], "策略必须是对象"))
    if errors:
        raise PolicyInvalid(errors)
    return document


class PolicyService:
    """The policy file as the governance page sees it: read it, save it, preview its effect."""

    def __init__(self, services: Services) -> None:
        self._services = services

    @property
    def path(self) -> Path:
        return Path(self._services.settings.users_file)

    def read(self) -> dict[str, Any]:
        return _normalized(yaml.safe_load(self.path.read_text(encoding="utf-8")))

    def save(self, envelope: Any) -> dict[str, Any]:
        """Validate, write atomically, and swap the new policy in. A rejected policy is not written."""
        document = validate_policy(_document(envelope), self._services.catalog)
        with _writes:
            self._write(document)
        return document

    def update(self, change: Callable[[dict[str, Any]], None]) -> dict[str, Any]:
        """Apply one change to the policy. Nothing is written unless the whole policy still validates."""
        with _writes:
            policy = copy.deepcopy(self.read())
            change(policy)
            document = validate_policy(policy, self._services.catalog)
            self._write(document)
        return document

    def _write(self, document: dict[str, Any]) -> None:
        write_atomic(
            self.path,
            HEADER
            + yaml.safe_dump(
                document, allow_unicode=True, sort_keys=False, default_flow_style=False
            ),
        )
        self._services.policy.replace(document)

    def effect(self, user_id: str, table: str) -> dict[str, Any]:
        """What the policy does to one user on one table: access, row filter, masked columns."""
        policy = self._services.policy
        try:
            user = policy.user(user_id)
        except UnknownUser:
            raise UnknownUser(user_id) from None
        if table not in self._services.catalog:
            raise UnknownTable(table)
        permissions = policy.permissions(user)
        allowed = permissions.allows(table)
        return {
            "user_id": user_id,
            "groups": list(user.groups),
            "table": table,
            "allowed": allowed,
            "row_filter": permissions.row_filters.get(table) if allowed else None,
            "masked_columns": {
                column: sql
                for (masked_table, column), sql in sorted(permissions.column_masks.items())
                if allowed and masked_table == table
            },
        }


class PolicyFiles:
    """The policy file seen as a store by the revision mechanism.

    Putting a document back rewrites the file and swaps it in, so undoing a
    change takes effect for every query that follows.
    """

    def __init__(self, service: PolicyService) -> None:
        self._service = service

    def put(self, kind: str, id: str, data: dict[str, Any]) -> dict[str, Any]:
        return self._service.save({"policy": data})

    def delete(self, kind: str, id: str) -> bool:
        return False  # the policy file is always there
