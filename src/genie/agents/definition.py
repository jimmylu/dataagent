from __future__ import annotations

from pathlib import Path

import sqlglot
import yaml
from pydantic import BaseModel, Field
from sqlglot import exp

from genie.backends.base import TableMeta
from genie.policy.sql_guard import DIALECT, SqlGuard, SqlGuardError
from genie.policy.store import Permissions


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


class AgentDefinition(BaseModel):
    id: str
    name: str
    description: str
    tables: list[str]
    knowledge_store: KnowledgeStore = Field(default_factory=KnowledgeStore)
    instructions: str = ""
    example_sql: list[ExampleSql] = Field(default_factory=list)
    trusted_assets: list[TrustedAsset] = Field(default_factory=list)
    benchmarks: list[Benchmark] = Field(default_factory=list)


def load_agent(path: Path, catalog: dict[str, TableMeta] | None = None) -> AgentDefinition:
    """Load and validate one agent.yaml.

    With a catalog, tables must exist and every stored SQL statement must be a
    single read-only query over the agent's own tables, so a broken definition
    fails at startup rather than in the middle of a conversation.
    """
    data = yaml.safe_load(Path(path).read_text(encoding="utf-8"))
    agent = AgentDefinition.model_validate(data)
    if catalog is None:
        return agent

    missing = [table for table in agent.tables if table not in catalog]
    if missing:
        raise ValueError(f"agent {agent.id}: tables not found in the database: {missing}")

    guard = SqlGuard(
        catalog={name: [c.name for c in meta.columns] for name, meta in catalog.items()},
        permissions=Permissions(tables=frozenset({"*"})),
        allowed_tables=set(agent.tables),
    )

    def check(sql: str, what: str) -> None:
        try:
            guard.rewrite(sql)
        except SqlGuardError as exc:
            raise ValueError(f"agent {agent.id}: {what} is invalid: {exc}") from exc

    for example in agent.example_sql:
        check(example.sql, f"example SQL for {example.question!r}")
    for benchmark in agent.benchmarks:
        if benchmark.expected_sql:
            check(benchmark.expected_sql, f"expected SQL for {benchmark.question!r}")
    for asset in agent.trusted_assets:
        declared = {param.name for param in asset.parameters}
        used = {p.name for p in sqlglot.parse_one(asset.sql, read=DIALECT).find_all(exp.Placeholder)}
        if declared != used:
            raise ValueError(
                f"agent {agent.id}: trusted asset {asset.name}: declared parameters "
                f"{sorted(declared)} do not match placeholders {sorted(used)}"
            )
        check(asset.sql, f"trusted asset {asset.name}")
    return agent
