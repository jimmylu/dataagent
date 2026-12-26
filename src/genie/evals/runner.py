from __future__ import annotations

import json
from collections.abc import Callable
from dataclasses import dataclass, field
from datetime import date, datetime
from typing import Any

import sqlglot
from langchain_core.language_models import BaseChatModel
from sqlglot import exp
from sqlglot.errors import SqlglotError

from genie.agents.definition import AgentDefinition, Benchmark
from genie.policy.sql_guard import DIALECT
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services
from genie.tools.sql_tools import build_guard

MAX_ROWS = 20
CURRENT_DATE_IN_MODEL_SQL = "current_date_in_model_sql"
CURRENT_DATE_IN_EXPECTED_SQL = "current_date_in_expected_sql"
SQL_PARSE_ERROR = "parse_error"


@dataclass
class BenchmarkResult:
    question: str
    passed: bool
    generated_sql: str | None
    detail: str
    error: str | None = None
    # What the question returned, and what was expected, for display.
    columns: list[str] = field(default_factory=list)
    rows: list[list[Any]] = field(default_factory=list)
    row_count: int = 0
    expected_columns: list[str] = field(default_factory=list)
    expected_rows: list[list[Any]] = field(default_factory=list)
    expected_row_count: int = 0

    def as_dict(self) -> dict[str, Any]:
        """The result as JSON-safe data; values the database returns as dates or decimals become text."""
        return {
            "question": self.question,
            "passed": self.passed,
            "generated_sql": self.generated_sql,
            "detail": self.detail,
            "error": self.error,
            "columns": list(self.columns),
            "rows": _plain(self.rows[:MAX_ROWS]),
            "row_count": self.row_count,
            "expected_columns": list(self.expected_columns),
            "expected_rows": _plain(self.expected_rows[:MAX_ROWS]),
            "expected_row_count": self.expected_row_count,
        }


def _plain(value: Any) -> Any:
    return json.loads(json.dumps(value, default=str))


def compare_results(
    actual: tuple[list[str], list[tuple]], expected: tuple[list[str], list[tuple]]
) -> bool:
    """Same rows, ignoring row order and column names."""
    return sorted(map(repr, actual[1])) == sorted(map(repr, expected[1]))


def _as_of_text(as_of: date | str | None) -> str | None:
    if as_of is None:
        return None
    if isinstance(as_of, datetime):
        return as_of.date().isoformat()
    if isinstance(as_of, date):
        return as_of.isoformat()
    text = str(as_of).strip()
    return text or None


def _is_current_date_function(node: exp.Expression) -> bool:
    if isinstance(node, (exp.CurrentDate, exp.CurrentTimestamp)):
        return True
    if isinstance(node, exp.Anonymous):
        return node.name.lower() in {"now", "today", "current_date", "current_timestamp"}
    return type(node).__name__ in {"Now", "Today", "CurrentDatetime"}


def current_date_functions(sql: str) -> list[str] | None:
    """Current-date functions in ``sql``; ``None`` when the SQL cannot be parsed."""
    try:
        tree = sqlglot.parse_one(sql, read=DIALECT)
    except SqlglotError:
        return None
    if tree is None:
        return None
    found: list[str] = []
    for node in tree.walk():
        if _is_current_date_function(node):
            found.append(node.sql(dialect=DIALECT).upper())
    return sorted(set(found))


def _pin_current_dates(sql: str, as_of: str) -> str:
    """Replace date functions with a literal date, for the expected SQL only."""
    try:
        tree = sqlglot.parse_one(sql, read=DIALECT)
    except SqlglotError:
        return sql

    def replace(node: exp.Expression) -> exp.Expression:
        if isinstance(node, exp.CurrentDate) or (
            isinstance(node, exp.Anonymous) and node.name.lower() in {"now", "today"}
        ):
            return exp.Cast(
                this=exp.Literal.string(as_of), to=exp.DataType.build("DATE")
            )
        return node

    return tree.transform(replace).sql(dialect=DIALECT)


def audit_current_dates(
    expected_sql: str | None,
    generated_sql: str | None,
    as_of: date | str | None = None,
) -> list[dict[str, Any]]:
    """Static check of the SQL that is executed for one benchmark question.

    The generated SQL is scanned as the guard passed it to the backend. The
    expected SQL is scanned after the optional as-of rewrite, which is the
    version the backend executes. A parse failure is reported as unpinned.
    """
    anchor = _as_of_text(as_of)
    findings: list[dict[str, Any]] = []
    sources = (
        ("model_sql", generated_sql, CURRENT_DATE_IN_MODEL_SQL),
        ("expected_sql", expected_sql, CURRENT_DATE_IN_EXPECTED_SQL),
    )
    for source, sql, marker in sources:
        if sql is None:
            continue
        executed = _pin_current_dates(sql, anchor) if source == "expected_sql" and anchor else sql
        functions = current_date_functions(executed)
        if functions is None:
            findings.append({"source": source, "reason": SQL_PARSE_ERROR})
        elif functions:
            findings.append({"source": source, "reason": marker, "functions": functions})
    return findings


def _with_findings(detail: str, findings: list[dict[str, Any]]) -> str:
    markers = list(dict.fromkeys(str(finding["reason"]) for finding in findings))
    return f"{detail}; {'; '.join(markers)}" if markers else detail


def benchmark_runner(
    agent: AgentDefinition,
    services: Services,
    model: BaseChatModel,
    user_id: str = "alice",
    as_of: date | str | None = None,
) -> Callable[[int, Benchmark], BenchmarkResult]:
    """A function that runs one benchmark question in Chat mode; the agent is built once.

    The expected SQL goes through the same guard as the agent's SQL, so a
    benchmark run under a restricted user checks that user's view. The generated
    SQL is taken from the last query the agent ran in that turn. With an as_of
    anchor the prompt states the date and the expected SQL's current-date
    functions are pinned to it; the model's SQL is checked statically, not
    rewritten.
    """
    anchor = _as_of_text(as_of)
    guard = build_guard(agent, services.catalog, services.policy, user_id)
    compiled = build_agent(agent, "chat", services, model=model, as_of=anchor)

    def run(index: int, benchmark: Benchmark) -> BenchmarkResult:
        ctx = GenieContext(agent_id=agent.id, user_id=user_id, mode="chat")
        compiled.invoke(
            {"messages": [{"role": "user", "content": benchmark.question}]},
            {"configurable": {"thread_id": f"eval-{agent.id}-{index}"}},
            context=ctx,
        )
        if not ctx.artifacts:
            findings = audit_current_dates(benchmark.expected_sql, None, anchor)
            return BenchmarkResult(
                benchmark.question,
                False,
                None,
                _with_findings("no SQL was executed", findings),
            )
        generated = ctx.artifacts[-1]
        if benchmark.expected_sql is None:
            findings = audit_current_dates(None, generated.sql, anchor)
            return BenchmarkResult(
                benchmark.question,
                False,
                generated.sql,
                _with_findings("no expected_sql; LLM judge not configured", findings),
            )
        expected_sql = (
            _pin_current_dates(benchmark.expected_sql, anchor)
            if anchor
            else benchmark.expected_sql
        )
        findings = audit_current_dates(expected_sql, generated.sql, anchor)
        expected = services.backend.execute(guard.rewrite(expected_sql))
        rows = [[row[column] for column in generated.columns] for row in generated.rows]
        passed = compare_results(
            (generated.columns, [tuple(row) for row in rows]),
            (expected.columns, expected.rows),
        )
        return BenchmarkResult(
            benchmark.question,
            passed,
            generated.sql,
            _with_findings("result sets match" if passed else "result sets differ", findings),
            columns=generated.columns,
            rows=rows,
            row_count=len(rows),
            expected_columns=expected.columns,
            expected_rows=[list(row) for row in expected.rows],
            expected_row_count=len(expected.rows),
        )

    return run


def run_benchmarks(
    agent: AgentDefinition,
    services: Services,
    model: BaseChatModel,
    user_id: str = "alice",
    as_of: date | str | None = None,
) -> list[BenchmarkResult]:
    """Run every benchmark and compare with the expected result set."""
    run_one = benchmark_runner(agent, services, model, user_id, as_of=as_of)
    return [run_one(index, benchmark) for index, benchmark in enumerate(agent.benchmarks)]


def accuracy(results: list[BenchmarkResult]) -> float:
    return sum(r.passed for r in results) / len(results) if results else 0.0


def report(results: list[BenchmarkResult]) -> str:
    lines = [
        f"{'PASS' if r.passed else 'FAIL'}  {r.question}  ({r.detail})" for r in results
    ]
    lines.append(
        f"accuracy: {accuracy(results):.0%} ({sum(r.passed for r in results)}/{len(results)})"
    )
    return "\n".join(lines)
