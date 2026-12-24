from langchain_core.messages import AIMessage

from genie.agents.definition import AgentDefinition, Benchmark
from genie.evals.runner import BenchmarkResult, compare_results, report, run_benchmarks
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
