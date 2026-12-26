from __future__ import annotations

import threading
import time
from dataclasses import replace
from types import SimpleNamespace
from typing import Any

import pytest
from fastapi.testclient import TestClient
from langchain_core.messages import AIMessage

from genie.agents.definition import load_agent
from genie.api.app import create_app
from genie.backends.seed import AS_OF_ENV, DEMO_AS_OF
from tests.agents_dir import agents_dir_with_sales_only
from tests.fake_model import ScriptedChatModel
from tests.test_runtime import run_sql_call

ALICE = {"X-User-Id": "alice"}
BOB = {"X-User-Id": "bob"}
DAVE = {"X-User-Id": "dave"}

COUNT = "SELECT COUNT(*) FROM sales.customers"
BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"
WRONG = "SELECT COUNT(*) FROM sales.customers WHERE region = 'east'"

NEW_AGENT = {
    "id": "support",
    "name": "客服分析",
    "description": "客户与工单分析",
    "tables": ["sales.customers"],
    "instructions": "按地区统计",
    "example_sql": [{"question": "客户数", "sql": COUNT}],
    "trusted_assets": [
        {
            "name": "top_n",
            "description": "前 n 个客户",
            "parameters": [{"name": "n", "type": "integer"}],
            "sql": "SELECT name FROM sales.customers ORDER BY id LIMIT :n",
        }
    ],
    "benchmarks": [
        {"question": "客户总数", "expected_sql": COUNT},
        {"question": "各地区客户数", "expected_sql": BY_REGION},
    ],
}


@pytest.fixture
def builder(env, tmp_path):
    """The app over a private copy of the agents directory, with a scripted model queue."""
    agents_dir = agents_dir_with_sales_only(tmp_path / "agents")
    services = replace(env.services, settings=replace(env.settings, agents_dir=agents_dir))
    models: list[Any] = []

    def build() -> TestClient:
        return create_app(
            services,
            model_factory=lambda _settings: models.pop(0),
            workspace_dir=env.workspace,
            web_dist=env.workspace / "no-dist",
            seed=False,
        )

    app = build()
    with TestClient(app) as client:
        yield SimpleNamespace(
            client=client,
            platform=app.state.platform,
            models=models,
            agents_dir=agents_dir,
            catalog=env.catalog,
            build=build,
        )


def agent_with(**changes: Any) -> dict[str, Any]:
    return {**NEW_AGENT, **changes}


def create_support(builder) -> dict[str, Any]:
    response = builder.client.post("/api/v1/agent-definitions", json=NEW_AGENT, headers=ALICE)
    assert response.status_code == 201, response.text
    return response.json()


# --- definitions ------------------------------------------------------------------


def test_the_builder_lists_every_agent_with_its_accessibility(builder):
    listed = builder.client.get("/api/v1/agent-definitions", headers=ALICE).json()["agents"]
    assert [a["id"] for a in listed] == ["sales"]
    sales = listed[0]
    assert sales["name"] == "销售分析"
    assert sales["tables"] == ["sales.customers", "sales.products", "sales.orders"]
    assert sales["accessible"] is True
    assert sales["benchmark_count"] == 8

    for_dave = builder.client.get("/api/v1/agent-definitions", headers=DAVE).json()["agents"]
    assert for_dave[0]["accessible"] is False
    assert builder.client.get("/api/v1/agent-definitions").status_code == 401


def test_a_new_agent_is_created_on_disk_and_loaded(builder):
    created = create_support(builder)
    assert created["id"] == "support"
    assert created["name"] == "客服分析"

    path = builder.agents_dir / "support" / "agent.yaml"
    assert path.exists()
    assert load_agent(path, builder.catalog).description == "客户与工单分析"

    listed = builder.client.get("/api/v1/agent-definitions", headers=ALICE).json()["agents"]
    assert [a["id"] for a in listed] == ["sales", "support"]
    # the running app answers with the new definition
    reachable = builder.client.get("/api/v1/agents", headers=ALICE).json()
    assert [a["id"] for a in reachable] == ["sales", "support"]


def test_the_definition_can_be_read_back_as_it_was_written(builder):
    create_support(builder)
    read = builder.client.get("/api/v1/agent-definitions/support", headers=ALICE)
    assert read.status_code == 200
    definition = read.json()
    assert definition["id"] == "support"
    assert definition["tables"] == ["sales.customers"]
    assert definition["instructions"] == "按地区统计"
    assert definition["example_sql"] == [{"question": "客户数", "sql": COUNT}]
    assert definition["trusted_assets"][0]["parameters"] == [
        {"name": "n", "type": "integer", "required": True}
    ]
    assert definition["benchmarks"][1]["expected_sql"] == BY_REGION
    assert definition["knowledge_store"] == {
        "synonyms": {},
        "joins": [],
        "sql_expressions": {},
        "column_values": {},
    }


def test_a_duplicate_id_is_refused(builder):
    create_support(builder)
    before = (builder.agents_dir / "support" / "agent.yaml").read_text(encoding="utf-8")
    again = builder.client.post(
        "/api/v1/agent-definitions", json=agent_with(name="另一个"), headers=ALICE
    )
    assert again.status_code == 409
    assert again.json()["error"]["code"] == "ID_TAKEN"
    assert (builder.agents_dir / "support" / "agent.yaml").read_text(encoding="utf-8") == before


@pytest.mark.parametrize(
    ("changes", "loc", "mention"),
    [
        ({"tables": ["sales.customers", "sales.ghosts"]}, ["tables", 1], "sales.ghosts"),
        ({"name": ""}, ["name"], ""),
        ({"description": None}, ["description"], ""),
        (
            {"example_sql": [{"question": "员工数", "sql": "SELECT COUNT(*) FROM hr.employees"}]},
            ["example_sql", 0, "sql"],
            "hr.employees",
        ),
        (
            {"example_sql": [{"question": "删掉", "sql": "DELETE FROM sales.customers"}]},
            ["example_sql", 0, "sql"],
            "",
        ),
        (
            {"benchmarks": [{"question": "员工数", "expected_sql": "SELECT COUNT(*) FROM hr.employees"}]},
            ["benchmarks", 0, "expected_sql"],
            "hr.employees",
        ),
        (
            {
                "trusted_assets": [
                    {"name": "top_n", "description": "d", "parameters": [], "sql": "SELECT name FROM sales.customers LIMIT :n"}
                ]
            },
            ["trusted_assets", 0, "parameters"],
            "top_n",
        ),
        (
            {
                "trusted_assets": [
                    {
                        "name": "top_n",
                        "description": "d",
                        "parameters": [{"name": "n", "type": "integer"}],
                        "sql": "SELECT name FROM hr.employees LIMIT :n",
                    }
                ]
            },
            ["trusted_assets", 0, "sql"],
            "hr.employees",
        ),
        ({"id": "../evil"}, ["id"], ""),
        ({"id": "Sales"}, ["id"], ""),
    ],
)
def test_an_invalid_definition_is_refused_with_field_errors_and_nothing_is_written(
    builder, changes, loc, mention
):
    response = builder.client.post(
        "/api/v1/agent-definitions", json=agent_with(**changes), headers=ALICE
    )
    assert response.status_code == 422, response.text
    error = response.json()["error"]
    assert error["code"] == "VALIDATION_ERROR"
    assert loc in [d["loc"] for d in error["details"]]
    assert all(set(d) == {"loc", "message", "type"} for d in error["details"])
    if mention:
        assert any(mention in d["message"] for d in error["details"] if d["loc"] == loc)
    assert not (builder.agents_dir / "support").exists()
    assert not (builder.agents_dir.parent / "evil").exists()
    assert [a.id for a in builder.platform.registry.list()] == ["sales"]


def test_an_agent_can_be_edited_and_deleted(builder):
    create_support(builder)
    edited = agent_with(description="客户、工单与投诉")
    updated = builder.client.put("/api/v1/agent-definitions/support", json=edited, headers=ALICE)
    assert updated.status_code == 200
    assert updated.json()["description"] == "客户、工单与投诉"
    assert "客户、工单与投诉" in (builder.agents_dir / "support" / "agent.yaml").read_text(
        encoding="utf-8"
    )
    assert builder.platform.registry.get("support").description == "客户、工单与投诉"

    renamed = builder.client.put(
        "/api/v1/agent-definitions/support", json=agent_with(id="other"), headers=ALICE
    )
    assert renamed.status_code == 422
    assert renamed.json()["error"]["details"][0]["loc"] == ["id"]

    deleted = builder.client.delete("/api/v1/agent-definitions/support", headers=ALICE)
    assert deleted.status_code == 204
    assert not (builder.agents_dir / "support" / "agent.yaml").exists()
    assert builder.client.get("/api/v1/agent-definitions/support", headers=ALICE).status_code == 404
    assert [a.id for a in builder.platform.registry.list()] == ["sales"]
    assert builder.client.delete("/api/v1/agent-definitions/support", headers=ALICE).status_code == 404


def test_the_definition_routes_go_through_the_actions_and_are_audited(builder):
    create_support(builder)
    updated = builder.client.put(
        "/api/v1/agent-definitions/support", json=agent_with(description="改过"), headers=ALICE
    )
    assert updated.status_code == 200
    deleted = builder.client.delete("/api/v1/agent-definitions/support", headers=ALICE)
    assert deleted.status_code == 204

    entries = builder.platform.audit.query(limit=10)
    assert [(e["action"], e["result"], e["resource"]) for e in entries] == [
        ("agent.delete", "success", {"type": "agent", "id": "support"}),
        ("agent.save", "success", {"type": "agent", "id": "support"}),
        ("agent.save", "success", {"type": "agent", "id": "support"}),
    ]

    again = builder.client.delete("/api/v1/agent-definitions/support", headers=ALICE)
    assert again.status_code == 404
    refused = builder.platform.audit.query()[0]
    assert (refused["action"], refused["result"], refused["resource"]) == (
        "agent.delete",
        "failure",
        {"type": "agent", "id": "support"},
    )


def test_an_unknown_agent_is_not_found(builder):
    for method in ("get", "put", "delete"):
        response = getattr(builder.client, method)(
            "/api/v1/agent-definitions/ghost",
            **({"json": NEW_AGENT} if method == "put" else {}),
            headers=ALICE,
        )
        assert response.status_code == 404
        assert response.json()["error"]["code"] == "NOT_FOUND"


def test_a_draft_survives_a_reload_and_can_be_discarded(builder):
    partial = {"id": "support", "name": "客服", "description": "", "tables": ["sales.customers"]}
    saved = builder.client.put(
        "/api/v1/agent-definitions/support/draft", json={"definition": partial}, headers=ALICE
    )
    assert saved.status_code == 200
    assert saved.json()["draft"]["definition"] == partial

    reloaded = builder.build()
    with TestClient(reloaded) as client:
        draft = client.get("/api/v1/agent-definitions/support/draft", headers=ALICE).json()["draft"]
        assert draft["definition"] == partial
        assert client.get("/api/v1/agent-definitions/support/draft", headers=BOB).json()["draft"] is None

        assert client.delete("/api/v1/agent-definitions/support/draft", headers=ALICE).status_code == 204
        assert client.get("/api/v1/agent-definitions/support/draft", headers=ALICE).json()["draft"] is None

    missing = builder.client.put(
        "/api/v1/agent-definitions/support/draft", json={}, headers=ALICE
    )
    assert missing.status_code == 422
    unsafe = builder.client.put(
        "/api/v1/agent-definitions/Sales/draft", json={"definition": partial}, headers=ALICE
    )
    assert unsafe.status_code == 422
    assert unsafe.json()["error"]["details"][0]["loc"] == ["agent_id"]


# --- evaluations ------------------------------------------------------------------


class GatedModel(ScriptedChatModel):
    """Blocks every call until the gate opens."""

    gate: Any = None

    def _generate(self, messages, stop=None, run_manager=None, **kwargs):
        if self.gate is not None:
            self.gate.wait(timeout=15)
        return super()._generate(messages, stop, run_manager, **kwargs)


def replies_for(first: str, second: str) -> list[Any]:
    return [
        run_sql_call(first, "c1"),
        AIMessage(content="完成"),
        run_sql_call(second, "c2"),
        AIMessage(content="完成"),
    ]


def wait_for(client: TestClient, url: str, timeout: float = 15.0) -> dict[str, Any]:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        evaluation = client.get(url, headers=ALICE).json()["evaluation"]
        if evaluation["status"] != "running":
            return evaluation
        time.sleep(0.05)
    raise AssertionError("the evaluation is still running")


def test_an_evaluation_reports_accuracy_and_each_question(builder):
    create_support(builder)
    builder.models.append(ScriptedChatModel(replies=replies_for(COUNT, WRONG)))

    started = builder.client.post("/api/v1/agent-definitions/support/evaluations", headers=ALICE)
    assert started.status_code == 202
    evaluation_id = started.json()["evaluation"]["id"]

    evaluation = wait_for(
        builder.client, f"/api/v1/agent-definitions/support/evaluations/{evaluation_id}"
    )
    assert evaluation["agent_id"] == "support"
    assert evaluation["user_id"] == "alice"
    assert evaluation["status"] == "completed"
    assert (evaluation["total"], evaluation["passed"], evaluation["accuracy"]) == (2, 1, 0.5)

    first, second = evaluation["results"]
    assert first["question"] == "客户总数"
    assert first["passed"] is True
    assert first["detail"] == "result sets match"
    assert "COUNT" in first["generated_sql"]
    assert first["rows"] == first["expected_rows"]
    assert first["row_count"] == first["expected_row_count"] == 1

    assert second["question"] == "各地区客户数"
    assert second["passed"] is False
    assert second["detail"] == "result sets differ"
    assert "region = 'east'" in second["generated_sql"]
    assert second["rows"] != second["expected_rows"]
    assert second["expected_row_count"] == 4


def test_an_evaluation_keeps_going_when_a_question_fails(builder):
    create_support(builder)
    builder.models.append(
        ScriptedChatModel(replies=[RuntimeError("model down"), *replies_for(COUNT, BY_REGION)[2:]])
    )
    started = builder.client.post("/api/v1/agent-definitions/support/evaluations", headers=ALICE)
    evaluation = wait_for(
        builder.client,
        f"/api/v1/agent-definitions/support/evaluations/{started.json()['evaluation']['id']}",
    )
    assert evaluation["status"] == "completed"
    assert (evaluation["passed"], evaluation["accuracy"]) == (1, 0.5)
    failed, passed = evaluation["results"]
    assert failed["question"] == "客户总数"
    assert failed["passed"] is False
    assert failed["generated_sql"] is None
    assert "model down" in failed["error"]
    assert passed["question"] == "各地区客户数"
    assert passed["passed"] is True


def test_only_one_evaluation_runs_at_a_time(builder):
    create_support(builder)
    gate = threading.Event()
    builder.models.append(GatedModel(gate=gate, replies=replies_for(COUNT, BY_REGION)))

    first = builder.client.post("/api/v1/agent-definitions/support/evaluations", headers=ALICE)
    assert first.status_code == 202
    assert first.json()["evaluation"]["status"] == "running"
    second = builder.client.post("/api/v1/agent-definitions/support/evaluations", headers=ALICE)
    assert second.status_code == 409
    assert second.json()["error"]["code"] == "EVALUATION_RUNNING"

    gate.set()
    evaluation = wait_for(
        builder.client,
        f"/api/v1/agent-definitions/support/evaluations/{first.json()['evaluation']['id']}",
    )
    assert evaluation["accuracy"] == 1.0


def test_an_agent_without_benchmarks_cannot_be_evaluated(builder):
    no_benchmarks = builder.client.post(
        "/api/v1/agent-definitions", json=agent_with(id="plain", benchmarks=[]), headers=ALICE
    )
    assert no_benchmarks.status_code == 201
    response = builder.client.post("/api/v1/agent-definitions/plain/evaluations", headers=ALICE)
    assert response.status_code == 422
    assert response.json()["error"]["code"] == "NO_BENCHMARKS"


def test_evaluating_checks_the_agent_and_the_identity(builder):
    unknown = builder.client.post("/api/v1/agent-definitions/ghost/evaluations", headers=ALICE)
    assert unknown.status_code == 404
    forbidden = builder.client.post("/api/v1/agent-definitions/sales/evaluations", headers=DAVE)
    assert forbidden.status_code == 403
    assert builder.platform.store.list("evaluations") == []


def test_evaluation_history_survives_a_restart(builder):
    create_support(builder)
    builder.models.append(ScriptedChatModel(replies=replies_for(COUNT, WRONG)))
    started = builder.client.post("/api/v1/agent-definitions/support/evaluations", headers=ALICE)
    wait_for(
        builder.client,
        f"/api/v1/agent-definitions/support/evaluations/{started.json()['evaluation']['id']}",
    )

    restarted = builder.build()
    with TestClient(restarted) as client:
        history = client.get("/api/v1/agent-definitions/support/evaluations", headers=ALICE).json()
        assert [e["id"] for e in history["evaluations"]] == [started.json()["evaluation"]["id"]]
        assert history["evaluations"][0]["accuracy"] == 0.5
        assert history["evaluations"][0]["status"] == "completed"
        assert client.get("/api/v1/agent-definitions/sales/evaluations", headers=ALICE).json() == {
            "evaluations": []
        }
        missing = client.get(
            "/api/v1/agent-definitions/support/evaluations/ghost", headers=ALICE
        )
        assert missing.status_code == 404


def test_an_interrupted_evaluation_is_settled_when_it_is_read(builder):
    create_support(builder)
    builder.platform.store.put(
        "evaluations",
        "abc123",
        {
            "agent_id": "support",
            "user_id": "alice",
            "status": "running",
            "total": 2,
            "completed": 0,
            "passed": 0,
            "accuracy": 0.0,
            "results": [],
            "started_at": "2026-12-25T00:00:00.000000Z",
        },
    )
    read = builder.client.get("/api/v1/agent-definitions/support/evaluations/abc123", headers=ALICE)
    assert read.status_code == 200
    assert read.json()["evaluation"]["status"] == "failed"
    assert read.json()["evaluation"]["error"]


def test_an_evaluation_records_the_data_anchor(builder, monkeypatch):
    monkeypatch.setenv(AS_OF_ENV, DEMO_AS_OF.isoformat())
    create_support(builder)
    builder.models.append(ScriptedChatModel(replies=replies_for(COUNT, WRONG)))
    started = builder.client.post("/api/v1/agent-definitions/support/evaluations", headers=ALICE)
    assert started.status_code == 202
    assert started.json()["evaluation"]["as_of"] == "2026-12-24"
    evaluation = wait_for(
        builder.client,
        f"/api/v1/agent-definitions/support/evaluations/{started.json()['evaluation']['id']}",
    )
    assert evaluation["as_of"] == "2026-12-24"
    assert [check["pinned"] for check in evaluation["as_of_checks"]] == [True, True]
    history = builder.client.get(
        "/api/v1/agent-definitions/support/evaluations", headers=ALICE
    ).json()["evaluations"]
    assert history[0]["as_of"] == "2026-12-24"


def test_an_evaluation_records_a_model_query_with_current_date(builder, monkeypatch):
    monkeypatch.setenv(AS_OF_ENV, DEMO_AS_OF.isoformat())
    relative = (
        "SELECT COUNT(*) AS n FROM sales.orders "
        "WHERE order_date >= current_date - INTERVAL 30 DAY"
    )
    definition = agent_with(
        id="relative",
        tables=["sales.orders"],
        example_sql=[],
        trusted_assets=[],
        benchmarks=[{"question": "最近 30 天订单数", "expected_sql": relative}],
    )
    assert (
        builder.client.post("/api/v1/agent-definitions", json=definition, headers=ALICE).status_code
        == 201
    )
    builder.models.append(
        ScriptedChatModel(replies=[run_sql_call(relative), AIMessage(content="完成")])
    )
    started = builder.client.post("/api/v1/agent-definitions/relative/evaluations", headers=ALICE)
    evaluation = wait_for(
        builder.client,
        f"/api/v1/agent-definitions/relative/evaluations/{started.json()['evaluation']['id']}",
    )
    assert "current_date_in_model_sql" in evaluation["results"][0]["detail"]
    check = evaluation["as_of_checks"][0]
    assert check["pinned"] is False
    assert "current_date_in_model_sql" in check["reasons"]


def test_an_old_evaluation_without_as_of_summarizes_as_null(builder):
    builder.platform.store.put(
        "evaluations",
        "old1",
        {
            "agent_id": "sales",
            "user_id": "alice",
            "status": "completed",
            "total": 2,
            "completed": 2,
            "passed": 1,
            "accuracy": 0.5,
            "results": [],
            "started_at": "2026-12-25T00:00:00.000000Z",
            "finished_at": "2026-12-25T00:01:00.000000Z",
        },
    )
    history = builder.client.get(
        "/api/v1/agent-definitions/sales/evaluations", headers=ALICE
    ).json()["evaluations"]
    assert history[0]["as_of"] is None
    detail = builder.client.get(
        "/api/v1/agent-definitions/sales/evaluations/old1", headers=ALICE
    ).json()["evaluation"]
    assert detail["as_of"] is None
    # Reading an old record must not write an as_of back into it.
    assert "as_of" not in builder.platform.store.get("evaluations", "old1")
