"""What can be done on the governance page: who is in which group, and what each group may read."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from pydantic import BaseModel, ConfigDict, Field

from genie.actions.registry import (
    Action,
    ActionContext,
    ActionRegistry,
    ActionResult,
    ResourceTarget,
)
from genie.api.errors import ApiError
from genie.policy.service import PolicyInvalid, PolicyService, api_error
from genie.workspace import ResourceRef

GOVERNANCE_PAGE = "governance"


class UserGroups(BaseModel):
    user_id: str
    groups: list[str]


class NewUser(BaseModel):
    user_id: str
    groups: list[str] = Field(default_factory=list)


class User(BaseModel):
    user_id: str


class Group(BaseModel):
    group: str


class TableGrant(BaseModel):
    group: str
    table: str


class RowFilter(BaseModel):
    group: str
    table: str
    sql: str


class ColumnMask(BaseModel):
    group: str
    table: str
    column: str
    sql: str


class MaskRef(BaseModel):
    group: str
    table: str
    column: str


class Effect(BaseModel):
    user_id: str
    table: str


class SavePolicy(BaseModel):
    """The whole policy as the page sends it: the document, plus the demo notice a read returns."""

    model_config = ConfigDict(extra="allow")
    policy: Any = None


def _group(policy: dict[str, Any], name: str) -> dict[str, Any]:
    group = policy["groups"].get(name)
    if group is None:
        raise ApiError(404, "NOT_FOUND", f"unknown group: {name}")
    return group


def _change(ctx: ActionContext, change: Callable[[dict[str, Any]], None], summary: str) -> ActionResult:
    """Apply one change to the policy. Nothing is written unless the whole policy still validates."""
    service = PolicyService(ctx.services)
    previous = service.read()
    try:
        document = service.update(change)
    except PolicyInvalid as exc:
        raise api_error(exc) from exc
    # The policy file is not in the workspace store; the platform's restorer
    # for "policy" puts it back when this step is undone.
    ctx.snapshot("policy", "current", previous)
    return ActionResult(
        data={"policy": document}, affected=[ResourceRef("policy")], summary=summary
    )


def _set_user_groups(params: UserGroups, ctx: ActionContext) -> ActionResult:
    def change(policy: dict[str, Any]) -> None:
        if params.user_id not in policy["users"]:
            raise ApiError(404, "NOT_FOUND", f"unknown user: {params.user_id}")
        policy["users"][params.user_id]["groups"] = list(params.groups)

    return _change(ctx, change, f"调整用户 {params.user_id} 的所属组：{', '.join(params.groups) or '无'}")


def _add_user(params: NewUser, ctx: ActionContext) -> ActionResult:
    def change(policy: dict[str, Any]) -> None:
        if params.user_id in policy["users"]:
            raise ApiError(409, "USER_EXISTS", f"用户名已存在：{params.user_id}")
        policy["users"][params.user_id] = {"groups": list(params.groups)}

    return _change(ctx, change, f"新增用户 {params.user_id}")


def _remove_user(params: User, ctx: ActionContext) -> ActionResult:
    def change(policy: dict[str, Any]) -> None:
        if params.user_id not in policy["users"]:
            raise ApiError(404, "NOT_FOUND", f"unknown user: {params.user_id}")
        del policy["users"][params.user_id]

    return _change(ctx, change, f"删除用户 {params.user_id}")


def _add_group(params: Group, ctx: ActionContext) -> ActionResult:
    def change(policy: dict[str, Any]) -> None:
        if params.group in policy["groups"]:
            raise ApiError(409, "GROUP_EXISTS", f"组已存在：{params.group}")
        policy["groups"][params.group] = {"tables": [], "row_filters": [], "column_masks": []}

    return _change(ctx, change, f"新增组 {params.group}")


def _remove_group(params: Group, ctx: ActionContext) -> ActionResult:
    def change(policy: dict[str, Any]) -> None:
        _group(policy, params.group)
        del policy["groups"][params.group]
        # Nobody is left in a group that no longer exists; what each member may
        # read is then worked out from the groups they still belong to.
        for user in policy["users"].values():
            user["groups"] = [name for name in user["groups"] if name != params.group]

    return _change(ctx, change, f"删除组 {params.group}")


def _grant_table(params: TableGrant, ctx: ActionContext) -> ActionResult:
    def change(policy: dict[str, Any]) -> None:
        tables = _group(policy, params.group)["tables"]
        if params.table not in tables:
            tables.append(params.table)

    return _change(ctx, change, f"授予组 {params.group} 表权限 {params.table}")


def _revoke_table(params: TableGrant, ctx: ActionContext) -> ActionResult:
    def change(policy: dict[str, Any]) -> None:
        tables = _group(policy, params.group)["tables"]
        if params.table not in tables:
            raise ApiError(404, "NOT_FOUND", f"组 {params.group} 没有表权限 {params.table}")
        tables.remove(params.table)

    return _change(ctx, change, f"收回组 {params.group} 的表权限 {params.table}")


def _add_row_filter(params: RowFilter, ctx: ActionContext) -> ActionResult:
    rule = {"table": params.table, "sql": params.sql}

    def change(policy: dict[str, Any]) -> None:
        rules = _group(policy, params.group)["row_filters"]
        if rule not in rules:
            rules.append(rule)

    return _change(ctx, change, f"为组 {params.group} 添加行过滤 {params.table}：{params.sql}")


def _remove_row_filter(params: RowFilter, ctx: ActionContext) -> ActionResult:
    rule = {"table": params.table, "sql": params.sql}

    def change(policy: dict[str, Any]) -> None:
        rules = _group(policy, params.group)["row_filters"]
        if rule not in rules:
            raise ApiError(404, "NOT_FOUND", f"组 {params.group} 没有这条行过滤：{params.sql}")
        rules.remove(rule)

    return _change(ctx, change, f"删除组 {params.group} 的行过滤 {params.table}：{params.sql}")


def _add_column_mask(params: ColumnMask, ctx: ActionContext) -> ActionResult:
    mask = {"table": params.table, "column": params.column, "sql": params.sql}

    def change(policy: dict[str, Any]) -> None:
        masks = _group(policy, params.group)["column_masks"]
        kept = [m for m in masks if (m["table"], m["column"]) != (params.table, params.column)]
        kept.append(mask)
        masks[:] = kept

    return _change(ctx, change, f"为组 {params.group} 添加列掩码 {params.table}.{params.column}")


def _remove_column_mask(params: MaskRef, ctx: ActionContext) -> ActionResult:
    def change(policy: dict[str, Any]) -> None:
        masks = _group(policy, params.group)["column_masks"]
        kept = [m for m in masks if (m["table"], m["column"]) != (params.table, params.column)]
        if len(kept) == len(masks):
            raise ApiError(404, "NOT_FOUND", f"组 {params.group} 没有列掩码 {params.table}.{params.column}")
        masks[:] = kept

    return _change(ctx, change, f"删除组 {params.group} 的列掩码 {params.table}.{params.column}")


def _save_policy(params: SavePolicy, ctx: ActionContext) -> ActionResult:
    service = PolicyService(ctx.services)
    previous = service.read()
    try:
        document = service.save(params.model_dump())
    except PolicyInvalid as exc:
        raise api_error(exc) from exc
    ctx.snapshot("policy", "current", previous)
    return ActionResult(
        data={"policy": document}, affected=[ResourceRef("policy")], summary="保存策略"
    )


def _preview_effect(params: Effect, ctx: ActionContext) -> ActionResult:
    try:
        effect = PolicyService(ctx.services).effect(params.user_id, params.table)
    except LookupError as exc:
        raise api_error(exc) from exc
    return ActionResult(data=effect, summary=f"预览 {params.user_id} 在 {params.table} 上的权限效果")


def register_governance_actions(registry: ActionRegistry) -> None:
    """What a person or Genie Code can do on the governance page."""
    registry.register(
        Action(
            "policy.preview_effect",
            GOVERNANCE_PAGE,
            "预览某个用户在某张表上实际生效的权限：是否可访问、行过滤条件、被掩码的列",
            Effect,
            _preview_effect,
            mutates=False,
            resource=ResourceTarget("policy"),
        )
    )
    registry.register(
        Action(
            "policy.set_user_groups",
            GOVERNANCE_PAGE,
            "调整一个用户所属的组（传入完整的组列表），权限按新的组重新计算",
            UserGroups,
            _set_user_groups,
            resource=ResourceTarget("policy"),
        )
    )
    registry.register(
        Action("policy.add_user", GOVERNANCE_PAGE, "新增一个用户及其所属组", NewUser, _add_user, resource=ResourceTarget("policy"))
    )
    registry.register(
        Action(
            "policy.remove_user", GOVERNANCE_PAGE, "删除一个用户【删除类，需用户确认】", User, _remove_user, destructive=True,
            resource=ResourceTarget("policy"),
        )
    )
    registry.register(Action("policy.add_group", GOVERNANCE_PAGE, "新增一个空组", Group, _add_group, resource=ResourceTarget("policy")))
    registry.register(
        Action(
            "policy.remove_group",
            GOVERNANCE_PAGE,
            "删除一个组，并把用户从该组移出（权限按剩余的组重新计算）【删除类，需用户确认】",
            Group,
            _remove_group,
            destructive=True,
            resource=ResourceTarget("policy"),
        )
    )
    registry.register(
        Action(
            "policy.grant_table",
            GOVERNANCE_PAGE,
            "为组添加表权限（表名或通配，如 sales.*）",
            TableGrant,
            _grant_table,
            resource=ResourceTarget("policy"),
        )
    )
    registry.register(
        Action(
            "policy.revoke_table",
            GOVERNANCE_PAGE,
            "收回组的某项表权限【删除类，需用户确认】",
            TableGrant,
            _revoke_table,
            destructive=True,
            resource=ResourceTarget("policy"),
        )
    )
    registry.register(
        Action(
            "policy.add_row_filter",
            GOVERNANCE_PAGE,
            "为组在某个表上添加行过滤条件（SQL 表达式，如 region = 'east'）",
            RowFilter,
            _add_row_filter,
            resource=ResourceTarget("policy"),
        )
    )
    registry.register(
        Action(
            "policy.remove_row_filter",
            GOVERNANCE_PAGE,
            "删除组的一条行过滤条件（表与 SQL 都要相同）【删除类，需用户确认】",
            RowFilter,
            _remove_row_filter,
            destructive=True,
            resource=ResourceTarget("policy"),
        )
    )
    registry.register(
        Action(
            "policy.add_column_mask",
            GOVERNANCE_PAGE,
            "为组在某个表的列上添加或替换列掩码（SQL 表达式，如 '***'）",
            ColumnMask,
            _add_column_mask,
            resource=ResourceTarget("policy"),
        )
    )
    registry.register(
        Action(
            "policy.remove_column_mask",
            GOVERNANCE_PAGE,
            "删除组的某个列掩码【删除类，需用户确认】",
            MaskRef,
            _remove_column_mask,
            destructive=True,
            resource=ResourceTarget("policy"),
        )
    )
    registry.register(
        Action(
            "policy.save",
            GOVERNANCE_PAGE,
            "用整份策略文档覆盖当前策略（用户、组与全部规则）；校验不通过则不保存【删除类，需用户确认】",
            SavePolicy,
            _save_policy,
            destructive=True,
            resource=ResourceTarget("policy"),
        )
    )
