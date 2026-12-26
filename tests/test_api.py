import time
from contextlib import ExitStack

import pytest
from fastapi.testclient import TestClient
from langchain_core.messages import AIMessage

from genie.api.app import create_app
from tests.fake_model import ScriptedChatModel
from tests.test_runtime import run_sql_call

ALICE = {"X-User-Id": "alice"}
BOB = {"X-User-Id": "bob"}
DAVE = {"X-User-Id": "dave"}
BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"


@pytest.fixture
def api(env):
    """Factory for test clients.

    Each client is entered as a context manager so its event loop outlives the
    request that starts a background task; without that the loop is torn down
    between requests and the task never resumes.
    """
    with ExitStack() as stack:

        def make(replies):
            model = ScriptedChatModel(replies=replies)
            return stack.enter_context(
                TestClient(create_app(env.services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist", model_factory=lambda _settings: model, seed=False))
            )

        yield make


def start(c, question, headers):
    return c.post(
        "/api/v1/agents/sales/conversations", json={"question": question}, headers=headers
    )


def wait_for_message(c, started, headers, timeout=5.0):
    url = (
        f"/api/v1/agents/sales/conversations/{started['conversation_id']}"
        f"/messages/{started['message_id']}"
    )
    deadline = time.time() + timeout
    while time.time() < deadline:
        response = c.get(url, headers=headers)
        assert response.status_code == 200
        message = response.json()
        if message["status"] != "RUNNING":
            return message
        time.sleep(0.02)
    raise AssertionError("message stayed RUNNING")


def test_unknown_user_is_401(api):
    c = api([])
    response = c.get("/api/v1/agents", headers={"X-User-Id": "mallory"})
    assert response.status_code == 401
    assert response.json()["error"]["code"] == "UNKNOWN_USER"


def test_missing_user_header_is_422(api):
    c = api([])
    assert c.get("/api/v1/agents").status_code == 422


def test_agents_list_respects_access(api):
    c = api([])
    assert [a["id"] for a in c.get("/api/v1/agents", headers=ALICE).json()] == ["sales"]
    assert c.get("/api/v1/agents", headers=DAVE).json() == []


def test_user_without_table_access_is_403(api):
    c = api([])
    response = start(c, "有多少订单", DAVE)
    assert response.status_code == 403
    assert response.json()["error"]["code"] == "FORBIDDEN"


def test_unknown_agent_is_404(api):
    c = api([])
    response = c.post(
        "/api/v1/agents/nope/conversations", json={"question": "x"}, headers=ALICE
    )
    assert response.status_code == 404
    assert response.json()["error"]["code"] == "NOT_FOUND"


def test_chat_conversation_flow(api):
    c = api(
        [
            run_sql_call("SELECT COUNT(*) AS n FROM sales.orders"),
            AIMessage(content="共 800 笔"),
        ],
    )
    started = start(c, "有多少订单", ALICE)
    assert started.status_code == 200
    body = started.json()
    assert body["status"] == "RUNNING"
    message = wait_for_message(c, body, ALICE)
    assert message["status"] == "COMPLETED"
    assert message["text"] == "共 800 笔"
    assert message["rows"] == [{"n": 800}]
    assert message["sql"].startswith("SELECT")


def test_chat_applies_user_policy(api):
    c = api([run_sql_call(BY_REGION), AIMessage(content="done")])
    started = start(c, "各地区客户数", BOB)
    message = wait_for_message(c, started.json(), BOB)
    assert {r["region"] for r in message["rows"]} == {"east"}


def test_failed_run_is_reported(api):
    c = api([])  # the scripted model raises when it runs out of replies
    started = start(c, "有多少订单", ALICE)
    message = wait_for_message(c, started.json(), ALICE)
    assert message["status"] == "FAILED"
    assert message["error"]


def test_unknown_message_is_404(api):
    c = api([])
    response = c.get(
        "/api/v1/agents/sales/conversations/abc/messages/xyz", headers=ALICE
    )
    assert response.status_code == 404


def test_agent_mode_streams_events(api):
    c = api([run_sql_call(BY_REGION), AIMessage(content="报告")])
    with c.stream(
        "POST",
        "/api/v1/agents/sales/agent-mode",
        json={"question": "分析各地区"},
        headers=ALICE,
    ) as response:
        assert response.status_code == 200
        body = "".join(response.iter_text())
    assert "event: text" in body and "报告" in body
    assert "event: sql_result" in body and "east" in body
    assert body.rstrip().endswith("event: done\ndata: {}")


def test_agent_mode_forbidden_for_user_without_access(api):
    c = api([])
    response = c.post(
        "/api/v1/agents/sales/agent-mode", json={"question": "x"}, headers=DAVE
    )
    assert response.status_code == 403
