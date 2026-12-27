from __future__ import annotations

import json
from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any

from langchain_core.language_models import BaseChatModel

from genie.agents.definition import AgentDefinition, Benchmark
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services
from genie.tools.sql_tools import build_guard

MAX_ROWS = 20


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


def benchmark_runner(
    agent: AgentDefinition,
    services: Services,
    model: BaseChatModel,
    user_id: str = "alice",
) -> Callable[[int, Benchmark], BenchmarkResult]:
    """A function that runs one benchmark question in Chat mode; the agent is built once.

    The expected SQL goes through the same guard as the agent's SQL, so a
    benchmark run under a restricted user checks that user's view. The generated
    SQL is taken from the last query the agent ran in that turn.
    """
    guard = build_guard(agent, services.catalog, services.policy, user_id)
    compiled = build_agent(agent, "chat", services, model=model)

    def run(index: int, benchmark: Benchmark) -> BenchmarkResult:
        ctx = GenieContext(agent_id=agent.id, user_id=user_id, mode="chat")
        compiled.invoke(
            {"messages": [{"role": "user", "content": benchmark.question}]},
            {"configurable": {"thread_id": f"eval-{agent.id}-{index}"}},
            context=ctx,
        )
        if not ctx.artifacts:
            return BenchmarkResult(benchmark.question, False, None, "no SQL was executed")
        generated = ctx.artifacts[-1]
        if benchmark.expected_sql is None:
            return BenchmarkResult(
                benchmark.question, False, generated.sql, "no expected_sql; LLM judge not configured"
            )
        expected = services.backend.execute(guard.rewrite(benchmark.expected_sql))
        rows = [[row[column] for column in generated.columns] for row in generated.rows]
        passed = compare_results(
            (generated.columns, [tuple(row) for row in rows]),
            (expected.columns, expected.rows),
        )
        return BenchmarkResult(
            benchmark.question,
            passed,
            generated.sql,
            "result sets match" if passed else "result sets differ",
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
) -> list[BenchmarkResult]:
    """Run every benchmark and compare with the expected result set."""
    run_one = benchmark_runner(agent, services, model, user_id)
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
