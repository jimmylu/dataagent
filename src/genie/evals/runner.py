from __future__ import annotations

from dataclasses import dataclass

from langchain_core.language_models import BaseChatModel

from genie.agents.definition import AgentDefinition
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services
from genie.tools.sql_tools import build_guard


@dataclass
class BenchmarkResult:
    question: str
    passed: bool
    generated_sql: str | None
    detail: str


def compare_results(
    actual: tuple[list[str], list[tuple]], expected: tuple[list[str], list[tuple]]
) -> bool:
    """Same rows, ignoring row order and column names."""
    return sorted(map(repr, actual[1])) == sorted(map(repr, expected[1]))


def run_benchmarks(
    agent: AgentDefinition,
    services: Services,
    model: BaseChatModel,
    user_id: str = "alice",
) -> list[BenchmarkResult]:
    """Run every benchmark in Chat mode and compare with the expected result set.

    The expected SQL goes through the same guard as the agent's SQL, so a
    benchmark run under a restricted user checks that user's view. The generated
    SQL is taken from the last query the agent ran in that turn.
    """
    guard = build_guard(agent, services.catalog, services.policy, user_id)
    compiled = build_agent(agent, "chat", services, model=model)
    results: list[BenchmarkResult] = []
    for i, benchmark in enumerate(agent.benchmarks):
        ctx = GenieContext(agent_id=agent.id, user_id=user_id, mode="chat")
        compiled.invoke(
            {"messages": [{"role": "user", "content": benchmark.question}]},
            {"configurable": {"thread_id": f"eval-{agent.id}-{i}"}},
            context=ctx,
        )
        if not ctx.artifacts:
            results.append(BenchmarkResult(benchmark.question, False, None, "no SQL was executed"))
            continue
        generated = ctx.artifacts[-1]
        if benchmark.expected_sql is None:
            results.append(
                BenchmarkResult(
                    benchmark.question, False, generated.sql, "no expected_sql; LLM judge not configured"
                )
            )
            continue
        expected = services.backend.execute(guard.rewrite(benchmark.expected_sql))
        passed = compare_results(
            (generated.columns, [tuple(row.values()) for row in generated.rows]),
            (expected.columns, expected.rows),
        )
        results.append(
            BenchmarkResult(
                benchmark.question,
                passed,
                generated.sql,
                "result sets match" if passed else "result sets differ",
            )
        )
    return results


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
