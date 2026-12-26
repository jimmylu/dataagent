from __future__ import annotations

import re
from pathlib import Path
from typing import Any

import sqlglot
import yaml
from pydantic import BaseModel, Field, ValidationError
from sqlglot import exp

from genie.backends.base import TableMeta
from genie.policy.sql_guard import DIALECT, SqlGuard, SqlGuardError
from genie.policy.store import Permissions
from genie.validation import FieldErrors, field_error


class Join(BaseModel):
    left: str
    right: str


class KnowledgeStore(BaseModel):
    synonyms: dict[str, str] = Field(default_factory=dict)
    joins: list[Join] = Field(default_factory=list)
    sql_expressions: dict[str, str] = Field(default_factory=dict)
    column_values: dict[str, list[str]] = Field(default_factory=dict)


class ExampleSql(BaseModel):
    question: str
    sql: str


class TrustedAssetParam(BaseModel):
    name: str
    type: str
    required: bool = True


class TrustedAsset(BaseModel):
    name: str
    description: str
    parameters: list[TrustedAssetParam] = Field(default_factory=list)
    sql: str


class Benchmark(BaseModel):
    question: str
    expected_sql: str | None = None


AGENT_ID = re.compile(r"^[a-z0-9][a-z0-9_-]{0,63}$")
AGENT_ID_MESSAGE = "标识只能由小写字母、数字、下划线与连字符组成，以字母或数字开头，最长 64 个字符"
JOIN_SIDE = re.compile(r"[^\s.]+(?:\.[^\s.]+){0,2}")


class AgentDefinition(BaseModel):
    id: str = Field(pattern=AGENT_ID.pattern)
    name: str = Field(min_length=1)
    description: str = Field(min_length=1)
    tables: list[str] = Field(min_length=1)
    knowledge_store: KnowledgeStore = Field(default_factory=KnowledgeStore)
    instructions: str = ""
    example_sql: list[ExampleSql] = Field(default_factory=list)
    trusted_assets: list[TrustedAsset] = Field(default_factory=list)
    benchmarks: list[Benchmark] = Field(default_factory=list)


class AgentInvalid(FieldErrors):
    """A definition that fails the checks loading applies, with one error per field."""


def validate_agent(
    data: dict[str, Any], catalog: dict[str, TableMeta] | None = None
) -> AgentDefinition:
    """The checks every definition passes, whether it is loaded from disk or saved from the builder.

    With a catalog, tables must exist, every side of a join must be one of the
    agent's own tables or a column of one, and every stored SQL statement must
    be a single read-only query over the agent's own tables, so a broken
    definition fails at startup rather than in the middle of a conversation.
    """
    try:
        agent = AgentDefinition.model_validate(data)
    except ValidationError as exc:
        raise AgentInvalid([field_error(list(e["loc"]), e["msg"], e["type"]) for e in exc.errors()]) from exc
    if catalog is None:
        return agent

    errors = [
        field_error(["tables", index], f"表不存在：{table}")
        for index, table in enumerate(agent.tables)
        if table not in catalog
    ]
    if errors:
        raise AgentInvalid(errors)

    columns = {name: [c.name for c in meta.columns] for name, meta in catalog.items()}
    own = set(agent.tables)
    for index, join in enumerate(agent.knowledge_store.joins):
        for side_name, side in (("left", join.left), ("right", join.right)):
            loc = ["knowledge_store", "joins", index, side_name]
            if side in own:
                continue  # a whole table
            if not JOIN_SIDE.fullmatch(side):
                errors.append(field_error(loc, f"关联关系格式不对：{side}（应为 <表> 或 <表>.<列>）"))
                continue
            table, _, column = side.rpartition(".")
            table = table or side  # a bare name: it can only be a table, and not one of the agent's
            if table not in own:
                errors.append(field_error(loc, f"关联关系引用了 agent 之外的表：{table}"))
            elif column not in columns[table]:
                errors.append(field_error(loc, f"列不存在：{table}.{column}"))

    guard = SqlGuard(
        catalog=columns,
        permissions=Permissions(tables=frozenset({"*"})),
        allowed_tables=own,
    )

    def check(sql: str, loc: list[Any], what: str) -> None:
        try:
            guard.rewrite(sql)
        except SqlGuardError as exc:
            errors.append(field_error(loc, f"{what}不是单条只读查询，或引用了 agent 之外的表：{exc}"))

    for index, example in enumerate(agent.example_sql):
        check(example.sql, ["example_sql", index, "sql"], "示例 SQL ")
    for index, benchmark in enumerate(agent.benchmarks):
        if benchmark.expected_sql:
            check(benchmark.expected_sql, ["benchmarks", index, "expected_sql"], "期望 SQL ")
    for index, asset in enumerate(agent.trusted_assets):
        try:
            used = {
                p.name for p in sqlglot.parse_one(asset.sql, read=DIALECT).find_all(exp.Placeholder)
            }
        except sqlglot.errors.ParseError as exc:
            errors.append(field_error(["trusted_assets", index, "sql"], f"可信资产 SQL 无法解析：{exc}"))
            continue
        declared = {param.name for param in asset.parameters}
        if declared != used:
            errors.append(
                field_error(
                    ["trusted_assets", index, "parameters"],
                    f"可信资产 {asset.name}：声明的参数 {sorted(declared)} "
                    f"与 SQL 中的占位符 {sorted(used)} 不一致",
                )
            )
        check(asset.sql, ["trusted_assets", index, "sql"], "可信资产 SQL ")
    if errors:
        raise AgentInvalid(errors)
    return agent


def load_agent(path: Path, catalog: dict[str, TableMeta] | None = None) -> AgentDefinition:
    """Load and validate one agent.yaml."""
    data = yaml.safe_load(Path(path).read_text(encoding="utf-8"))
    return validate_agent(data, catalog)
