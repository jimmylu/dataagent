"""What can be done on the Agent builder page: fill the definition being edited, check it, save it, evaluate it."""

from __future__ import annotations

import copy
from collections.abc import Callable
from typing import Any, Literal

from pydantic import BaseModel, Field

from genie.actions.registry import (
    Action,
    ActionContext,
    ActionRegistry,
    ActionResult,
    ResourceTarget,
)
from genie.agents.definition import AgentInvalid, validate_agent
from genie.agents.draft import check_id, current, draft_id, load_draft
from genie.agents.store import AgentExists, AgentNotFound, AgentStore, api_error
from genie.api.errors import ApiError
from genie.workspace import ResourceRef

AGENT_BUILDER_PAGE = "agents"
FIELDS = (
    "name",
    "description",
    "instructions",
    "tables",
    "knowledge_store",
    "example_sql",
    "trusted_assets",
    "benchmarks",
)
KNOWLEDGE = ("synonyms", "joins", "sql_expressions", "column_values")


class AgentRef(BaseModel):
    agent_id: str


class Save(AgentRef):
    definition: dict[str, Any] | None = None
    only: Literal["create", "update"] | None = None


class UpdateDefinition(AgentRef):
    changes: dict[str, Any]


class AddExample(AgentRef):
    question: str = Field(min_length=1)
    sql: str = Field(min_length=1)


class RemoveExample(AgentRef):
    question: str


class AssetParam(BaseModel):
    name: str
    type: str
    required: bool = True


class AddTrustedAsset(AgentRef):
    name: str = Field(min_length=1)
    description: str = ""
    parameters: list[AssetParam] = Field(default_factory=list)
    sql: str = Field(min_length=1)


class RemoveTrustedAsset(AgentRef):
    name: str


class AddBenchmark(AgentRef):
    question: str = Field(min_length=1)
    expected_sql: str | None = None


class RemoveBenchmark(AgentRef):
    question: str


class SetKnowledge(AgentRef):
    synonyms: dict[str, str] | None = None
    joins: list[dict[str, str]] | None = None
    sql_expressions: dict[str, str] | None = None
    column_values: dict[str, list[str]] | None = None


def _draft_ref(agent_id: str) -> ResourceRef:
    return ResourceRef("agent_draft", agent_id)


def _edit(ctx: ActionContext, agent_id: str, change: Callable[[dict[str, Any]], None], summary: str) -> ActionResult:
    """Apply a change to the definition being edited and keep the result as the draft."""
    try:
        _, definition = current(ctx.platform, ctx.actor, agent_id)
    except AgentInvalid as exc:
        raise api_error(exc) from exc
    draft = copy.deepcopy(definition)
    change(draft)
    doc = ctx.write(
        "drafts",
        draft_id(ctx.actor.user_id, agent_id),
        {
            "owner": ctx.actor.user_id,
            "agent_id": agent_id,
            "page": AGENT_BUILDER_PAGE,
            "definition": draft,
        },
    )
    return ActionResult(
        data={"agent_id": agent_id, "definition": doc["definition"]},
        affected=[_draft_ref(agent_id)],
        summary=summary,
    )


def _drop(items: list[dict[str, Any]], kept: Callable[[dict[str, Any]], bool], what: str) -> None:
    remaining = [item for item in items if not kept(item)]
    if len(remaining) == len(items):
        raise ApiError(404, "NOT_FOUND", f"定义里没有{what}")
    items[:] = remaining


def _get_definition(params: AgentRef, ctx: ActionContext) -> ActionResult:
    try:
        source, definition = current(ctx.platform, ctx.actor, params.agent_id)
    except AgentInvalid as exc:
        raise api_error(exc) from exc
    return ActionResult(
        data={"agent_id": params.agent_id, "source": source, "definition": definition},
        summary=f"查看 agent 定义（{'草稿' if source == 'draft' else '已保存' if source == 'saved' else '新建'}）",
    )


def _update_definition(params: UpdateDefinition, ctx: ActionContext) -> ActionResult:
    unknown = sorted(set(params.changes) - set(FIELDS))
    if unknown:
        raise ApiError(422, "INVALID_PARAMS", f"不能修改这些字段：{', '.join(unknown)}")
    if not params.changes:
        raise ApiError(422, "INVALID_PARAMS", "至少要修改一个字段")

    def change(definition: dict[str, Any]) -> None:
        definition.update(params.changes)

    return _edit(ctx, params.agent_id, change, f"修改定义字段：{', '.join(sorted(params.changes))}")


def _add_example(params: AddExample, ctx: ActionContext) -> ActionResult:
    def change(definition: dict[str, Any]) -> None:
        definition["example_sql"] = [
            *[e for e in definition["example_sql"] if e["question"] != params.question],
            {"question": params.question, "sql": params.sql},
        ]

    return _edit(ctx, params.agent_id, change, f"添加示例 SQL：{params.question}")


def _remove_example(params: RemoveExample, ctx: ActionContext) -> ActionResult:
    return _edit(
        ctx,
        params.agent_id,
        lambda d: _drop(d["example_sql"], lambda e: e["question"] == params.question, f"示例 SQL「{params.question}」"),
        f"删除示例 SQL：{params.question}",
    )


def _add_trusted_asset(params: AddTrustedAsset, ctx: ActionContext) -> ActionResult:
    asset = {
        "name": params.name,
        "description": params.description,
        "parameters": [p.model_dump() for p in params.parameters],
        "sql": params.sql,
    }

    def change(definition: dict[str, Any]) -> None:
        definition["trusted_assets"] = [
            *[a for a in definition["trusted_assets"] if a["name"] != params.name],
            asset,
        ]

    return _edit(ctx, params.agent_id, change, f"添加可信资产：{params.name}")


def _remove_trusted_asset(params: RemoveTrustedAsset, ctx: ActionContext) -> ActionResult:
    return _edit(
        ctx,
        params.agent_id,
        lambda d: _drop(d["trusted_assets"], lambda a: a["name"] == params.name, f"可信资产 {params.name}"),
        f"删除可信资产：{params.name}",
    )


def _add_benchmark(params: AddBenchmark, ctx: ActionContext) -> ActionResult:
    def change(definition: dict[str, Any]) -> None:
        definition["benchmarks"] = [
            *[b for b in definition["benchmarks"] if b["question"] != params.question],
            {"question": params.question, "expected_sql": params.expected_sql},
        ]

    return _edit(ctx, params.agent_id, change, f"添加基准题：{params.question}")


def _remove_benchmark(params: RemoveBenchmark, ctx: ActionContext) -> ActionResult:
    return _edit(
        ctx,
        params.agent_id,
        lambda d: _drop(d["benchmarks"], lambda b: b["question"] == params.question, f"基准题「{params.question}」"),
        f"删除基准题：{params.question}",
    )


def _set_knowledge(params: SetKnowledge, ctx: ActionContext) -> ActionResult:
    provided = params.model_dump(exclude_none=True, exclude={"agent_id"})
    if not provided:
        raise ApiError(422, "INVALID_PARAMS", "至少要提供知识库的一个部分")

    def change(definition: dict[str, Any]) -> None:
        definition["knowledge_store"].update(provided)

    return _edit(ctx, params.agent_id, change, f"修改知识库：{', '.join(sorted(provided))}")


def _validate(params: AgentRef, ctx: ActionContext) -> ActionResult:
    try:
        _, definition = current(ctx.platform, ctx.actor, params.agent_id)
        validate_agent(definition, ctx.services.catalog)
    except AgentInvalid as exc:
        return ActionResult(
            data={"valid": False, "errors": exc.errors},
            summary=f"定义有 {len(exc.errors)} 处问题",
        )
    return ActionResult(data={"valid": True, "errors": []}, summary="定义校验通过")


def _save(params: Save, ctx: ActionContext) -> ActionResult:
    store = AgentStore(ctx.services.settings.agents_dir, ctx.services.catalog)
    if params.definition is None:
        try:
            source, definition = current(ctx.platform, ctx.actor, params.agent_id)
        except AgentInvalid as exc:
            raise api_error(exc) from exc
        if definition.get("id") != params.agent_id:
            raise ApiError(422, "VALIDATION_ERROR", "agent definition is invalid", [
                {"loc": ["id"], "message": "定义的标识与正在编辑的 agent 不一致", "type": "value_error"}
            ])
    else:
        source, definition = "given", params.definition
        if params.only == "create":
            # a create is refused for an invalid definition before it is refused for a taken id
            try:
                validate_agent(definition, ctx.services.catalog)
            except AgentInvalid as exc:
                raise api_error(exc) from exc
    # Whether this is a new agent is decided by the file, not by where the
    # definition came from: a saved agent being edited again also has a draft.
    try:
        previous: dict[str, Any] | None = store.read(params.agent_id).model_dump()
    except AgentNotFound:
        previous = None
    except AgentInvalid as exc:
        raise api_error(exc) from exc
    if params.only == "create" and previous is not None:
        raise ApiError(409, "ID_TAKEN", f"标识已被占用：{params.agent_id}")
    if params.only == "update" and previous is None:
        raise ApiError(404, "NOT_FOUND", f"unknown agent: {params.agent_id}")
    if params.definition is not None and definition.get("id") != params.agent_id:
        raise ApiError(422, "VALIDATION_ERROR", "agent definition is invalid", [
            {"loc": ["id"], "message": "定义的标识与正在编辑的 agent 不一致", "type": "value_error"}
        ])
    try:
        if previous is None:
            agent = store.create(definition)
        else:
            agent = store.update(params.agent_id, definition)
    except (AgentInvalid, AgentNotFound, AgentExists) as exc:
        raise api_error(exc) from exc
    # The definition file is not in the workspace store; the platform's
    # restorer for "agents" puts it back when this step is undone.
    ctx.snapshot("agents", params.agent_id, previous)
    ctx.platform.registry.put(agent)
    if source == "draft":
        ctx.remove("drafts", draft_id(ctx.actor.user_id, params.agent_id))
    created = previous is None
    return ActionResult(
        data={"agent": agent.model_dump(), "created": created},
        affected=[ResourceRef("agent", params.agent_id)],
        summary=f"{'新建' if created else '保存'} agent 定义 {agent.name}",
    )


def _delete(params: AgentRef, ctx: ActionContext) -> ActionResult:
    store = AgentStore(ctx.services.settings.agents_dir, ctx.services.catalog)
    try:
        previous = store.read(params.agent_id).model_dump()
    except (AgentNotFound, AgentInvalid) as exc:
        raise api_error(exc) from exc
    try:
        store.delete(params.agent_id)
    except AgentNotFound as exc:
        raise api_error(exc) from exc
    ctx.snapshot("agents", params.agent_id, previous)
    ctx.platform.registry.remove(params.agent_id)
    return ActionResult(
        data={"agent_id": params.agent_id, "deleted": True},
        affected=[ResourceRef("agent", params.agent_id)],
        summary=f"删除 agent {previous['name']}",
    )


def _discard_draft(params: AgentRef, ctx: ActionContext) -> ActionResult:
    try:
        doc = load_draft(ctx.platform, ctx.actor, params.agent_id)
    except AgentInvalid as exc:
        raise api_error(exc) from exc
    if doc is None:
        raise ApiError(404, "NOT_FOUND", "没有草稿可以放弃")
    ctx.remove("drafts", doc["id"])
    return ActionResult(
        data={"agent_id": params.agent_id, "definition": doc["definition"]},
        affected=[_draft_ref(params.agent_id)],
        summary="放弃定义草稿",
    )


def _run_evaluation(params: AgentRef, ctx: ActionContext) -> ActionResult:
    check_id(params.agent_id)
    evaluation = ctx.platform.evaluations.start(ctx.actor, params.agent_id)
    return ActionResult(
        data={"evaluation": evaluation},
        affected=[ResourceRef("evaluation", evaluation["id"])],
        summary=f"运行评测：{evaluation['total']} 道基准题",
    )


def register_agent_actions(registry: ActionRegistry) -> None:
    """What a person or Genie Code can do on the Agent builder page."""
    registry.register(
        Action(
            "agent.get_definition",
            AGENT_BUILDER_PAGE,
            "查看正在编辑的 agent 定义：草稿优先，其次是已保存的定义；返回定义全文与来源",
            AgentRef,
            _get_definition,
            mutates=False,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.update_definition",
            AGENT_BUILDER_PAGE,
            "填写或修改定义草稿的字段：name、description、instructions、tables、knowledge_store、example_sql、trusted_assets、benchmarks（每个字段整体替换）",
            UpdateDefinition,
            _update_definition,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.add_example",
            AGENT_BUILDER_PAGE,
            "向定义草稿添加一条示例 SQL（问题 + 只读 SQL）；同名问题会被替换",
            AddExample,
            _add_example,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.remove_example",
            AGENT_BUILDER_PAGE,
            "从定义草稿删除一条示例 SQL【删除类，需用户确认】",
            RemoveExample,
            _remove_example,
            destructive=True,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.add_trusted_asset",
            AGENT_BUILDER_PAGE,
            "向定义草稿添加一个可信资产：名称、说明、参数（name/type）与带占位符的 SQL；同名资产会被替换",
            AddTrustedAsset,
            _add_trusted_asset,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.remove_trusted_asset",
            AGENT_BUILDER_PAGE,
            "从定义草稿删除一个可信资产【删除类，需用户确认】",
            RemoveTrustedAsset,
            _remove_trusted_asset,
            destructive=True,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.add_benchmark",
            AGENT_BUILDER_PAGE,
            "向定义草稿添加一道基准题（问题与可选的期望 SQL）；同名问题会被替换",
            AddBenchmark,
            _add_benchmark,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.remove_benchmark",
            AGENT_BUILDER_PAGE,
            "从定义草稿删除一道基准题【删除类，需用户确认】",
            RemoveBenchmark,
            _remove_benchmark,
            destructive=True,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.set_knowledge",
            AGENT_BUILDER_PAGE,
            "修改定义草稿知识库的一部分：synonyms（业务词）、joins（关联关系）、sql_expressions（指标定义）、column_values（取值字典）",
            SetKnowledge,
            _set_knowledge,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.validate",
            AGENT_BUILDER_PAGE,
            "用与加载相同的规则校验定义草稿，返回是否通过与字段级错误，不会保存",
            AgentRef,
            _validate,
            mutates=False,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.save",
            AGENT_BUILDER_PAGE,
            "把定义草稿保存为正式定义（写入 agent.yaml 并立即生效），校验不通过则不保存；"
            "也可以直接传入完整定义（definition）来新建或覆盖，only=create 时标识已被占用则拒绝，only=update 时 agent 不存在则拒绝",
            Save,
            _save,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.delete",
            AGENT_BUILDER_PAGE,
            "删除一个 agent 及其定义文件【删除类，需用户确认】",
            AgentRef,
            _delete,
            destructive=True,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.discard_draft",
            AGENT_BUILDER_PAGE,
            "放弃定义草稿，回到已保存的定义【删除类，需用户确认】",
            AgentRef,
            _discard_draft,
            destructive=True,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
    registry.register(
        Action(
            "agent.run_evaluation",
            AGENT_BUILDER_PAGE,
            "对已保存的定义运行基准评测（不修改定义；草稿需先保存）",
            AgentRef,
            _run_evaluation,
            mutates=False,
            resource=ResourceTarget("agent", "agent_id"),
        )
    )
