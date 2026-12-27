from datetime import date

import pytest
from langchain_core.messages import AIMessage

from genie.agents.definition import AgentDefinition, Benchmark
from genie.backends.seed import DEMO_AS_OF
from genie.evals.runner import (
    BenchmarkResult,
    audit_current_dates,
    compare_results,
    current_date_functions,
    report,
    run_benchmarks,
)
from genie.runtime.prompts import system_prompt
from tests.fake_model import ScriptedChatModel
from tests.test_runtime import run_sql_call

BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"
CUSTOMER_COUNT = "SELECT COUNT(*) FROM sales.customers"


def two_benchmarks():
    return AgentDefinition(
        id="t",
        name="t",
        description="t",
        tables=["sales.customers", "sales.orders"],
        benchmarks=[
            Benchmark(question="各地区客户数", expected_sql=BY_REGION),
            Benchmark(question="客户总数", expected_sql=CUSTOMER_COUNT),
        ],
    )


def test_compare_ignores_row_order_and_column_names():
    assert compare_results((["a", "b"], [(1, 2), (3, 4)]), (["x", "y"], [(3, 4), (1, 2)]))


def test_compare_detects_difference():
    assert not compare_results((["a"], [(1,)]), (["a"], [(2,)]))


def test_compare_treats_empty_result_sets_as_equal():
    assert compare_results((["a"], []), (["a"], []))


def test_run_benchmarks_passes_matching_sql_and_fails_wrong_sql(env):
    model = ScriptedChatModel(
        replies=[
            run_sql_call(BY_REGION),
            AIMessage(content="done"),
            run_sql_call("SELECT COUNT(*) FROM sales.orders"),
            AIMessage(content="done"),
        ]
    )
    results = run_benchmarks(two_benchmarks(), env.services, model=model)
    assert [(r.passed, r.detail) for r in results] == [
        (True, "result sets match"),
        (False, "result sets differ"),
    ]
    # artifacts record the SQL after the guard rewrote it, so match loosely
    assert "FROM sales.orders" in results[1].generated_sql


def test_run_benchmarks_fails_when_no_sql_was_run(env):
    model = ScriptedChatModel(replies=[AIMessage(content="无可奉告"), AIMessage(content="无可奉告")])
    results = run_benchmarks(two_benchmarks(), env.services, model=model)
    assert all(not r.passed and r.detail == "no SQL was executed" for r in results)


def test_run_benchmarks_applies_the_users_policy_to_expected_sql(env):
    agent = AgentDefinition(
        id="t",
        name="t",
        description="t",
        tables=["sales.customers"],
        benchmarks=[Benchmark(question="各地区客户数", expected_sql=BY_REGION)],
    )
    model = ScriptedChatModel(replies=[run_sql_call(BY_REGION), AIMessage(content="done")])
    results = run_benchmarks(agent, env.services, model=model, user_id="bob")
    assert results[0].passed
    assert "region = 'east'" in results[0].generated_sql


def test_report_counts_accuracy():
    results = [
        BenchmarkResult(question="a", passed=True, generated_sql="SELECT 1", detail="result sets match"),
        BenchmarkResult(question="b", passed=False, generated_sql=None, detail="no SQL was executed"),
    ]
    text = report(results)
    assert "PASS  a" in text
    assert "FAIL  b" in text
    assert "accuracy: 50% (1/2)" in text


# --- as_of pinning ---------------------------------------------------------------

RELATIVE_COUNT = (
    "SELECT COUNT(*) AS n FROM sales.orders "
    "WHERE order_date >= current_date - INTERVAL 30 DAY"
)
PINNED_COUNT = (
    "SELECT COUNT(*) AS n FROM sales.orders "
    "WHERE order_date >= DATE '2026-12-24' - INTERVAL 30 DAY"
)


def single_benchmark(expected_sql: str):
    return AgentDefinition(
        id="t",
        name="t",
        description="t",
        tables=["sales.orders"],
        benchmarks=[Benchmark(question="最近 30 天订单数", expected_sql=expected_sql)],
    )


def test_as_of_rewrites_expected_sql_and_matches_the_literal_date(env):
    model = ScriptedChatModel(replies=[run_sql_call(PINNED_COUNT), AIMessage(content="done")])
    results = run_benchmarks(
        single_benchmark(RELATIVE_COUNT), env.services, model=model, as_of=DEMO_AS_OF
    )
    assert results[0].passed, results[0].detail
    literal = env.backend.execute(PINNED_COUNT)
    assert results[0].rows == [[row[0] for row in literal.rows]]
    assert results[0].expected_rows == [[row[0] for row in literal.rows]]
    # The expected SQL is scanned after rewriting, so it is pinned.
    assert audit_current_dates(RELATIVE_COUNT, PINNED_COUNT, DEMO_AS_OF) == []
    assert current_date_functions(RELATIVE_COUNT) == ["CURRENT_DATE"]


def test_without_as_of_expected_sql_and_results_are_unchanged(env, monkeypatch):
    executed: list[str] = []
    original = env.backend.execute

    def capture(sql: str):
        executed.append(sql)
        return original(sql)

    monkeypatch.setattr(env.backend, "execute", capture)
    model = ScriptedChatModel(replies=[run_sql_call(RELATIVE_COUNT), AIMessage(content="done")])
    results = run_benchmarks(single_benchmark(RELATIVE_COUNT), env.services, model=model)
    assert results[0].passed
    assert any("CURRENT_DATE" in sql for sql in executed)


def test_with_as_of_the_executed_expected_sql_has_no_current_date(env, monkeypatch):
    executed: list[str] = []
    original = env.backend.execute

    def capture(sql: str):
        executed.append(sql)
        return original(sql)

    monkeypatch.setattr(env.backend, "execute", capture)
    model = ScriptedChatModel(replies=[run_sql_call(PINNED_COUNT), AIMessage(content="done")])
    results = run_benchmarks(
        single_benchmark(RELATIVE_COUNT), env.services, model=model, as_of=DEMO_AS_OF
    )
    assert results[0].passed
    assert executed and all("CURRENT_DATE" not in sql for sql in executed)


def test_system_prompt_states_as_of_and_is_unchanged_without_it(env):
    plain = system_prompt(env.agent, "chat", "CTX")
    assert plain == system_prompt(env.agent, "chat", "CTX", as_of=None)
    assert plain == system_prompt(env.agent, "chat", "CTX", as_of="")
    assert "当前日期" not in plain
    pinned = system_prompt(env.agent, "chat", "CTX", as_of=DEMO_AS_OF)
    assert "当前日期：2026-12-24。数据截至该日，相对时间以它为准。" in pinned
    assert pinned.startswith(plain.split("\n\n", 1)[0])
    assert pinned.endswith("\n\nCTX")


@pytest.mark.parametrize(
    "sql",
    [
        "SELECT COUNT(*) FROM sales.orders WHERE order_date >= CURRENT_DATE - INTERVAL 30 DAY",
        "SELECT COUNT(*) FROM sales.orders WHERE order_date >= now() - INTERVAL 30 DAY",
        "SELECT COUNT(*) FROM sales.orders WHERE order_date >= today()",
        "SELECT COUNT(*) FROM sales.orders WHERE order_date >= CURRENT_TIMESTAMP - INTERVAL 1 DAY",
    ],
)
def test_model_sql_with_current_date_functions_is_flagged(env, sql):
    model = ScriptedChatModel(replies=[run_sql_call(sql), AIMessage(content="done")])
    results = run_benchmarks(
        single_benchmark("SELECT COUNT(*) FROM sales.orders"),
        env.services,
        model=model,
        as_of=DEMO_AS_OF,
    )
    assert "current_date_in_model_sql" in results[0].detail


def test_static_scan_reports_parse_failure_as_unpinned():
    findings = audit_current_dates("SELECT * FROM", None, date(2026, 12, 24))
    assert findings == [{"source": "expected_sql", "reason": "parse_error"}]


def test_static_scan_checks_expected_sql_and_reports_model_parse_errors():
    assert audit_current_dates(RELATIVE_COUNT, None, None) == [
        {
            "source": "expected_sql",
            "reason": "current_date_in_expected_sql",
            "functions": ["CURRENT_DATE"],
        }
    ]
    assert audit_current_dates(None, "SELECT * FROM", DEMO_AS_OF) == [
        {"source": "model_sql", "reason": "parse_error"}
    ]
