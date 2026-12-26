from __future__ import annotations

import json
import threading
import time
from types import SimpleNamespace
from typing import Any

import pytest
from fastapi.testclient import TestClient
from langchain_core.messages import AIMessage

from genie.api.app import create_app
from tests.fake_model import ScriptedChatModel
from tests.test_one import task_call
from tests.test_runtime import run_sql_call

ALICE = {"X-User-Id": "alice"}
BOB = {"X-User-Id": "bob"}
DAVE = {"X-User-Id": "dave"}
BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"
SESSIONS = "/api/v1/chat/sessions"


class Gate:
    """Lets a test decide when the next model call may proceed."""

    def __init__(self) -> None:
        self._sem = threading.Semaphore(0)

    def wait(self, timeout: float = 10.0) -> bool:
        return self._sem.acquire(timeout=timeout)

    def release(self) -> None:
        self._sem.release()


class GatedChatModel(ScriptedChatModel):
    gate: Any = None

    def _generate(self, messages, stop=None, run_manager=None, **kwargs):
        if self.gate is not None:
            self.gate.wait()
        return super()._generate(messages, stop, run_manager, **kwargs)


def make_app(env, models, workspace=None):
    return create_app(
        env.services,
        workspace_dir=workspace or env.workspace,
        web_dist=env.workspace / "no-dist",
        model_factory=lambda _settings: models.pop(0),
        seed=False,
    )


@pytest.fixture
def chat(env):
    models: list[Any] = []
    with TestClient(make_app(env, models)) as c:
        yield SimpleNamespace(c=c, models=models, env=env, app=c.app)


def frames(response):
    """Parse an SSE response into (event, data) pairs."""
    event: str | None = None
    data: list[str] = []
    for line in response.iter_lines():
        if line == "":
            if event is not None:
                yield event, json.loads("\n".join(data))
            event, data = None, []
        elif line.startswith("event:"):
            event = line[len("event:") :].strip()
        elif line.startswith("data:"):
            data.append(line[len("data:") :].lstrip())


def ask(c, session_id, question, headers=BOB):
    with c.stream(
        "POST", f"{SESSIONS}/{session_id}/messages", json={"question": question}, headers=headers
    ) as response:
        assert response.status_code == 200
        assert response.headers["content-type"].startswith("text/event-stream")
        return list(frames(response))


def create(c, entry="agent", agent_id="sales", mode="chat", headers=ALICE):
    body = {"entry": entry, "mode": mode}
    if agent_id is not None:
        body["agent_id"] = agent_id
    return c.post(SESSIONS, json=body, headers=headers)


def new_session(c, **kwargs):
    response = create(c, **kwargs)
    assert response.status_code == 201, response.text
    return response.json()["id"]


def wait_until(predicate, timeout=10.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if predicate():
            return
        time.sleep(0.02)
    raise AssertionError("condition was not met in time")


def types(events):
    return [event for event, _ in events if event != "heartbeat"]


# --- sessions ------------------------------------------------------------------


def test_create_list_rename_and_delete_a_session(chat):
    c = chat.c
    created = create(c).json()
    assert created["entry"] == "agent"
    assert created["agent_id"] == "sales"
    assert created["agent_name"] == "销售分析"
    assert created["mode"] == "chat"
    assert created["title"] == ""
    assert created["message_count"] == 0
    assert created["id"]

    listed = c.get(SESSIONS, headers=ALICE).json()
    assert [s["id"] for s in listed] == [created["id"]]

    renamed = c.patch(f"{SESSIONS}/{created['id']}", json={"title": "华东客户"}, headers=ALICE)
    assert renamed.status_code == 200
    assert renamed.json()["title"] == "华东客户"
    assert c.get(SESSIONS, headers=ALICE).json()[0]["title"] == "华东客户"

    detail = c.get(f"{SESSIONS}/{created['id']}", headers=ALICE).json()
    assert detail["messages"] == []
    assert detail["owner"] == "alice"

    assert c.delete(f"{SESSIONS}/{created['id']}", headers=ALICE).status_code == 204
    assert c.get(SESSIONS, headers=ALICE).json() == []
    assert c.get(f"{SESSIONS}/{created['id']}", headers=ALICE).status_code == 404


def test_sessions_are_listed_newest_first(chat):
    c = chat.c
    first = new_session(c)
    second = new_session(c)
    assert [s["id"] for s in c.get(SESSIONS, headers=ALICE).json()] == [second, first]
    c.patch(f"{SESSIONS}/{first}", json={"title": "touched"}, headers=ALICE)
    assert [s["id"] for s in c.get(SESSIONS, headers=ALICE).json()] == [first, second]


def test_a_session_is_private_to_its_owner(chat):
    c = chat.c
    session_id = new_session(c)
    assert c.get(SESSIONS, headers=BOB).json() == []
    assert c.get(f"{SESSIONS}/{session_id}", headers=BOB).status_code == 404
    assert c.patch(f"{SESSIONS}/{session_id}", json={"title": "x"}, headers=BOB).status_code == 404
    assert c.delete(f"{SESSIONS}/{session_id}", headers=BOB).status_code == 404
    assert c.post(f"{SESSIONS}/{session_id}/messages", json={"question": "q"}, headers=BOB).status_code == 404
    assert c.get(f"{SESSIONS}/{session_id}", headers=ALICE).status_code == 200


def test_one_session_needs_no_agent_id(chat):
    created = create(chat.c, entry="one", agent_id=None).json()
    assert created["entry"] == "one"
    assert created["agent_id"] is None


def test_unknown_or_inaccessible_entry_is_rejected(chat):
    c = chat.c
    unknown = create(c, agent_id="nope")
    assert unknown.status_code == 404
    assert unknown.json()["error"]["code"] == "NOT_FOUND"
    assert create(c, entry="agent", agent_id=None).status_code == 422
    assert create(c, agent_id="sales", headers=DAVE).status_code == 403
    one = create(c, entry="one", agent_id=None, headers=DAVE)
    assert one.status_code == 403
    assert one.json()["error"]["code"] == "FORBIDDEN"


def test_chat_endpoints_require_an_identity(chat):
    c = chat.c
    assert c.get(SESSIONS).status_code == 401
    assert c.post(SESSIONS, json={"entry": "one"}).status_code == 401
    assert c.get(f"{SESSIONS}/nope").status_code == 401


def test_unknown_session_is_404(chat):
    c = chat.c
    assert c.get(f"{SESSIONS}/nope", headers=ALICE).status_code == 404
    assert c.patch(f"{SESSIONS}/nope", json={"title": "x"}, headers=ALICE).status_code == 404
    assert c.delete(f"{SESSIONS}/nope", headers=ALICE).status_code == 404
    assert c.post(f"{SESSIONS}/nope/messages", json={"question": "q"}, headers=ALICE).status_code == 404


def test_mode_can_only_be_chat_or_agent(chat):
    c = chat.c
    session_id = new_session(c)
    assert c.patch(f"{SESSIONS}/{session_id}", json={"mode": "wizard"}, headers=ALICE).status_code == 422
    assert c.patch(f"{SESSIONS}/{session_id}", json={"title": ""}, headers=ALICE).status_code == 422


def test_suggestions_come_from_the_entry(chat):
    c = chat.c
    agent = c.get("/api/v1/chat/suggestions?entry=agent&agent_id=sales", headers=ALICE).json()
    assert "各地区的订单数" in agent["questions"]
    assert 1 <= len(agent["questions"]) <= 6
    one = c.get("/api/v1/chat/suggestions?entry=one", headers=ALICE).json()
    assert one["questions"] == agent["questions"]
    assert c.get("/api/v1/chat/suggestions?entry=agent&agent_id=sales", headers=DAVE).status_code == 403
    assert c.get("/api/v1/chat/suggestions?entry=agent&agent_id=nope", headers=ALICE).status_code == 404
    assert c.get("/api/v1/chat/suggestions?entry=one", headers=DAVE).status_code == 403


# --- turns ---------------------------------------------------------------------


def test_a_turn_after_switching_identity_runs_as_the_new_identity(chat):
    c, models = chat.c, chat.models
    question = "各地区客户数"

    # the question is asked as alice first: she sees every region
    models.append(ScriptedChatModel(replies=[run_sql_call(BY_REGION), AIMessage(content="四个地区")]))
    alice_session = new_session(c, headers=ALICE)
    alice_events = ask(c, alice_session, question, headers=ALICE)
    assert types(alice_events) == ["sql_call", "sql_result", "text", "done"]
    assert {row["region"] for row in alice_events[1][1]["rows"]} == {"east", "west", "north", "south"}

    # the identity is switched to bob, who asks the same question in a session of his own:
    # the turn runs under bob, so his row filter applies and the message says it ran as bob
    models.append(ScriptedChatModel(replies=[run_sql_call(BY_REGION), AIMessage(content="只有华东")]))
    bob_session = new_session(c, headers=BOB)
    bob_events = ask(c, bob_session, question, headers=BOB)
    assert types(bob_events) == ["sql_call", "sql_result", "text", "done"]
    assert bob_events[1][1]["rows"] == [{"region": "east", "n": 52}]

    bob_turn = c.get(f"{SESSIONS}/{bob_session}", headers=BOB).json()["messages"][0]
    assert bob_turn["user_id"] == "bob"
    alice_turn = c.get(f"{SESSIONS}/{alice_session}", headers=ALICE).json()["messages"][0]
    assert alice_turn["user_id"] == "alice"


def test_switching_back_to_chat_mode_applies_to_the_next_turn_and_keeps_context(chat):
    c, models = chat.c, chat.models
    session_id = new_session(c, headers=BOB, mode="agent")

    agent_model = ScriptedChatModel(replies=[AIMessage(content="agent 答案")])
    models.append(agent_model)
    ask(c, session_id, "问题一")
    assert "数据分析 agent" in agent_model.seen_system_prompts[0]

    switched = c.patch(f"{SESSIONS}/{session_id}", json={"mode": "chat"}, headers=BOB)
    assert switched.json()["mode"] == "chat"

    chat_model = ScriptedChatModel(replies=[AIMessage(content="chat 答案")])
    models.append(chat_model)
    ask(c, session_id, "问题二")

    # the turn ran under the Chat rules, and the conversation so far is still in front of the model
    assert "你是一个数据问数 agent" in chat_model.seen_system_prompts[0]
    assert "数据分析 agent" not in chat_model.seen_system_prompts[0]
    contents = chat_model.seen_contents[0]
    assert "问题一" in contents and "agent 答案" in contents


def test_agent_turn_streams_sql_call_result_and_text(chat):
    c, models = chat.c, chat.models
    models.append(ScriptedChatModel(replies=[run_sql_call(BY_REGION), AIMessage(content="共 52 个")]))
    session_id = new_session(c, headers=BOB)

    events = ask(c, session_id, "各地区客户数")
    assert types(events) == ["sql_call", "sql_result", "text", "done"]
    message_id = events[0][1]["message_id"]
    assert [data["seq"] for _, data in events] == [1, 2, 3, 4]
    assert all(data["message_id"] == message_id for _, data in events)

    call = events[0][1]
    assert call["type"] == "sql_call"
    assert call["tool"] == "run_sql"
    assert call["sql"] == BY_REGION

    result = events[1][1]
    assert result["type"] == "sql_result"
    assert result["sql"].startswith("SELECT")
    assert result["columns"] == ["region", "n"]
    assert result["rows"] == [{"region": "east", "n": 52}]  # bob only sees east
    assert result["row_count"] == 1
    assert result["truncated"] is False
    assert result["error"] is None

    assert events[2][1]["text"] == "共 52 个"
    assert events[3][1]["status"] == "completed"


def test_router_turn_reports_the_selected_agent_first(chat):
    c, models = chat.c, chat.models
    models.append(
        ScriptedChatModel(
            replies=[
                task_call(),
                run_sql_call(BY_REGION),
                AIMessage(content="子 agent 答案"),
                AIMessage(content="汇总答案"),
            ]
        )
    )
    session_id = new_session(c, entry="one", agent_id=None, headers=BOB)

    events = ask(c, session_id, "各地区客户数")
    assert types(events) == ["agent", "sql_call", "sql_result", "text", "text", "done"]
    assert events[0][1]["agent_id"] == "sales"
    assert events[0][1]["name"] == "销售分析"
    assert [d["text"] for e, d in events if e == "text"] == ["子 agent 答案", "汇总答案"]


def test_delegation_to_an_unknown_agent_fails_without_sql(chat):
    c, models = chat.c, chat.models
    models.append(
        ScriptedChatModel(replies=[task_call(subagent_type="nope"), AIMessage(content="抱歉")])
    )
    session_id = new_session(c, entry="one", agent_id=None, headers=BOB)

    events = ask(c, session_id, "各地区客户数")
    assert types(events) == ["delegation_failed", "text", "done"]
    assert events[0][1]["agent_id"] == "nope"


def test_a_rejected_query_shows_the_error_and_no_rows(chat):
    c, models = chat.c, chat.models
    models.append(
        ScriptedChatModel(replies=[run_sql_call("DELETE FROM sales.orders"), AIMessage(content="无法执行")])
    )
    session_id = new_session(c, headers=BOB)

    events = ask(c, session_id, "删掉订单")
    result = next(data for event, data in events if event == "sql_result")
    assert result["error"].startswith("ERROR")
    assert result["rows"] == []
    assert result["columns"] == []
    assert events[-1][1]["status"] == "completed"


def test_a_result_at_the_row_limit_is_marked_truncated(env, tmp_path):
    import dataclasses

    from genie.runtime.services import Services

    services = Services(
        settings=dataclasses.replace(env.settings, max_rows=10),
        backend=env.backend,
        catalog=env.catalog,
        policy=env.policy,
    )
    models: list[Any] = [
        ScriptedChatModel(replies=[run_sql_call("SELECT id FROM sales.orders"), AIMessage(content="好了")])
    ]
    app = create_app(
        services,
        workspace_dir=env.workspace,
        web_dist=env.workspace / "no-dist",
        model_factory=lambda _settings: models.pop(0),
        seed=False,
    )
    with TestClient(app) as c:
        session_id = new_session(c, headers=BOB)
        events = ask(c, session_id, "订单")
    result = next(data for event, data in events if event == "sql_result")
    assert result["row_count"] == 10
    assert result["truncated"] is True


def test_the_turn_is_persisted_with_its_events(chat):
    c, models = chat.c, chat.models
    models.append(ScriptedChatModel(replies=[run_sql_call(BY_REGION), AIMessage(content="共 52 个")]))
    session_id = new_session(c, headers=BOB)
    events = ask(c, session_id, "各地区客户数")

    session = c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()
    assert session["title"] == "各地区客户数"  # the first question names the session
    assert session["message_count"] == 1
    (turn,) = session["messages"]
    assert turn["id"] == events[0][1]["message_id"]
    assert turn["question"] == "各地区客户数"
    assert turn["user_id"] == "bob"  # the identity the turn ran under
    assert turn["status"] == "completed"
    assert turn["answer"] == "共 52 个"
    assert turn["error"] is None
    assert turn["created_at"] and turn["completed_at"]
    assert [e["type"] for e in turn["events"]] == ["sql_call", "sql_result", "text"]
    assert turn["events"] == [data for event, data in events if event != "done"]


def test_the_title_is_only_taken_from_the_first_question(chat):
    c, models = chat.c, chat.models
    session_id = new_session(c, headers=BOB)
    for question in ("问题一", "问题二"):
        models.append(ScriptedChatModel(replies=[AIMessage(content="答案")]))
        ask(c, session_id, question)
    session = c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()
    assert session["title"] == "问题一"
    assert [m["question"] for m in session["messages"]] == ["问题一", "问题二"]


def test_a_failed_turn_reports_the_error_and_the_session_survives(chat):
    c, models = chat.c, chat.models
    models.append(ScriptedChatModel(replies=[]))  # raises when it runs out of replies
    session_id = new_session(c, headers=BOB)

    events = ask(c, session_id, "会失败的问题")
    assert types(events) == ["error", "done"]
    assert "ran out of replies" in events[0][1]["message"]
    assert events[-1][1]["status"] == "failed"

    session = c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()
    assert session["messages"][0]["status"] == "failed"
    assert "ran out of replies" in session["messages"][0]["error"]

    models.append(ScriptedChatModel(replies=[AIMessage(content="恢复了")]))
    events = ask(c, session_id, "再问一次")
    assert events[-1][1]["status"] == "completed"
    assert c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()["message_count"] == 2


def test_an_empty_question_is_rejected(chat):
    c = chat.c
    session_id = new_session(c, headers=BOB)
    response = c.post(f"{SESSIONS}/{session_id}/messages", json={"question": ""}, headers=BOB)
    assert response.status_code == 422
    assert response.json()["error"]["code"] == "VALIDATION_ERROR"
    assert c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()["message_count"] == 0


def test_later_turns_carry_the_earlier_ones(chat):
    c, models = chat.c, chat.models
    session_id = new_session(c, headers=BOB)

    first = ScriptedChatModel(replies=[run_sql_call(BY_REGION), AIMessage(content="共 52 个")])
    models.append(first)
    ask(c, session_id, "各地区客户数")

    second = ScriptedChatModel(replies=[AIMessage(content="华东是 52 个")])
    models.append(second)
    events = ask(c, session_id, "其中华东呢")

    contents = second.seen_contents[0]
    assert "各地区客户数" in contents
    assert "共 52 个" in contents
    assert contents[-1] == "其中华东呢"
    assert events[-1][1]["status"] == "completed"


def test_history_is_bounded_to_the_most_recent_turns(chat, monkeypatch):
    from genie.chat import service

    monkeypatch.setattr(service, "HISTORY_TURNS", 2)
    c, models = chat.c, chat.models
    session_id = new_session(c, headers=BOB)
    asked = []
    for i in range(4):
        model = ScriptedChatModel(replies=[AIMessage(content=f"答案{i}")])
        models.append(model)
        asked.append(model)
        ask(c, session_id, f"问题{i}")

    contents = asked[3].seen_contents[0]
    assert "问题0" not in contents and "答案0" not in contents
    assert "问题1" in contents and "问题2" in contents
    assert c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()["message_count"] == 4


def test_a_mode_switch_applies_to_the_next_turn_and_keeps_context(chat):
    c, models = chat.c, chat.models
    session_id = new_session(c, headers=BOB)

    chat_model = ScriptedChatModel(replies=[AIMessage(content="chat 答案")])
    models.append(chat_model)
    ask(c, session_id, "问题一")

    switched = c.patch(f"{SESSIONS}/{session_id}", json={"mode": "agent"}, headers=BOB)
    assert switched.json()["mode"] == "agent"

    agent_model = ScriptedChatModel(replies=[AIMessage(content="agent 答案")])
    models.append(agent_model)
    ask(c, session_id, "问题二")

    assert agent_model.seen_system_prompts[0] != chat_model.seen_system_prompts[0]
    assert "数据分析 agent" in agent_model.seen_system_prompts[0]
    assert "问题一" in agent_model.seen_contents[0]
    assert "chat 答案" in agent_model.seen_contents[0]


def test_a_session_survives_a_restart(chat, env):
    c, models = chat.c, chat.models
    models.append(ScriptedChatModel(replies=[run_sql_call(BY_REGION), AIMessage(content="共 52 个")]))
    session_id = new_session(c, headers=BOB)
    ask(c, session_id, "各地区客户数")

    # a new process: fresh app, same workspace directory
    later = ScriptedChatModel(replies=[AIMessage(content="华东是 52 个")])
    with TestClient(make_app(env, [later])) as restarted:
        session = restarted.get(f"{SESSIONS}/{session_id}", headers=BOB).json()
        assert session["message_count"] == 1
        assert session["messages"][0]["answer"] == "共 52 个"
        assert [e["type"] for e in session["messages"][0]["events"]] == ["sql_call", "sql_result", "text"]

        events = ask(restarted, session_id, "其中华东呢")
        assert events[-1][1]["status"] == "completed"
        contents = later.seen_contents[0]
        assert "各地区客户数" in contents and "共 52 个" in contents


def test_a_turn_left_running_by_a_crash_is_settled_on_read(chat):
    c = chat.c
    session_id = new_session(c, headers=BOB)
    store = chat.app.state.platform.store
    doc = store.get("chats", session_id)
    doc["messages"].append(
        {
            "id": "m1",
            "question": "中断的问题",
            "user_id": "alice",
            "status": "running",
            "events": [],
            "answer": "",
            "error": None,
            "created_at": "2026-01-01T00:00:00.000000Z",
            "completed_at": None,
        }
    )
    store.put("chats", session_id, doc)

    session = c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()
    assert session["messages"][0]["status"] == "stopped"
    assert store.get("chats", session_id)["messages"][0]["status"] == "stopped"


# --- stopping ------------------------------------------------------------------


def start_turn_in_background(c, session_id, question, headers=BOB):
    collected: list[tuple[str, Any]] = []
    failure: list[BaseException] = []

    def read() -> None:
        try:
            with c.stream(
                "POST",
                f"{SESSIONS}/{session_id}/messages",
                json={"question": question},
                headers=headers,
            ) as response:
                collected.extend(frames(response))
        except BaseException as exc:  # noqa: BLE001 - reported to the main thread
            failure.append(exc)

    thread = threading.Thread(target=read)
    thread.start()
    return thread, collected, failure


def test_stop_ends_the_turn_and_keeps_what_was_streamed(chat):
    c, models = chat.c, chat.models
    gate = Gate()
    models.append(
        GatedChatModel(
            replies=[run_sql_call(BY_REGION), AIMessage(content="最终答案")], gate=gate
        )
    )
    session_id = new_session(c, headers=BOB)
    thread, collected, failure = start_turn_in_background(c, session_id, "各地区客户数")

    gate.release()  # first model call: asks for the query
    wait_until(lambda: any(event == "sql_result" for event, _ in collected))
    message_id = collected[0][1]["message_id"]

    stopped = c.post(f"{SESSIONS}/{session_id}/messages/{message_id}/stop", headers=BOB)
    assert stopped.status_code == 202
    assert stopped.json() == {"status": "stopping"}

    gate.release()  # second model call returns; the turn is abandoned before its text
    thread.join(timeout=10)
    assert failure == []
    assert types(collected) == ["sql_call", "sql_result", "done"]
    assert collected[-1][1]["status"] == "stopped"

    turn = c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()["messages"][0]
    assert turn["status"] == "stopped"
    assert turn["answer"] == ""
    assert [e["type"] for e in turn["events"]] == ["sql_call", "sql_result"]


def test_stopping_a_finished_turn_is_harmless(chat):
    c, models = chat.c, chat.models
    models.append(ScriptedChatModel(replies=[AIMessage(content="答案")]))
    session_id = new_session(c, headers=BOB)
    events = ask(c, session_id, "问题")
    message_id = events[0][1]["message_id"]

    stopped = c.post(f"{SESSIONS}/{session_id}/messages/{message_id}/stop", headers=BOB)
    assert stopped.status_code == 200
    assert stopped.json() == {"status": "completed"}
    assert c.post(f"{SESSIONS}/{session_id}/messages/nope/stop", headers=BOB).status_code == 404
    assert c.post(f"{SESSIONS}/{session_id}/messages/{message_id}/stop", headers=DAVE).status_code == 404


def test_only_one_turn_runs_at_a_time(chat):
    c, models = chat.c, chat.models
    gate = Gate()
    models.append(GatedChatModel(replies=[AIMessage(content="答案")], gate=gate))
    session_id = new_session(c, headers=BOB)
    thread, _collected, failure = start_turn_in_background(c, session_id, "问题一")
    wait_until(lambda: chat.app.state.platform.chat.is_running(session_id))

    second = c.post(f"{SESSIONS}/{session_id}/messages", json={"question": "问题二"}, headers=BOB)
    assert second.status_code == 409
    assert second.json()["error"]["code"] == "TURN_RUNNING"

    message_id = c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()["messages"][0]["id"]
    c.post(f"{SESSIONS}/{session_id}/messages/{message_id}/stop", headers=BOB)
    gate.release()
    thread.join(timeout=10)
    assert failure == []
    assert c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()["message_count"] == 1


def test_a_heartbeat_is_sent_while_the_model_is_working(chat, monkeypatch):
    from genie import streaming

    monkeypatch.setattr(streaming, "HEARTBEAT_SECONDS", 0.1)
    c, models = chat.c, chat.models
    gate = Gate()
    models.append(GatedChatModel(replies=[AIMessage(content="答案")], gate=gate))
    session_id = new_session(c, headers=BOB)
    thread, collected, failure = start_turn_in_background(c, session_id, "问题")

    wait_until(lambda: any(event == "heartbeat" for event, _ in collected))
    heartbeat = next(data for event, data in collected if event == "heartbeat")
    assert heartbeat["ts"]
    assert "seq" not in heartbeat

    gate.release()
    thread.join(timeout=10)
    assert failure == []
    assert types(collected) == ["text", "done"]
    assert [data["seq"] for event, data in collected if event != "heartbeat"] == [1, 2]


def test_heartbeats_continue_after_a_stop_while_the_model_call_is_still_running(chat, monkeypatch):
    """A stop is only honoured at the next event; until then the stream must stay alive.

    A client that sees no data for a while treats the connection as lost, so a
    long in-flight model call after a stop would otherwise end as a failure.
    """
    from genie import streaming

    monkeypatch.setattr(streaming, "HEARTBEAT_SECONDS", 0.1)
    c, models = chat.c, chat.models
    gate = Gate()
    models.append(GatedChatModel(replies=[AIMessage(content="答案")], gate=gate))
    session_id = new_session(c, headers=BOB)
    thread, collected, failure = start_turn_in_background(c, session_id, "问题")

    wait_until(lambda: any(event == "heartbeat" for event, _ in collected), timeout=3)
    message_id = c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()["messages"][0]["id"]
    stopped = c.post(f"{SESSIONS}/{session_id}/messages/{message_id}/stop", headers=BOB)
    assert stopped.status_code == 202
    before = sum(1 for event, _ in collected if event == "heartbeat")

    wait_until(
        lambda: sum(1 for event, _ in collected if event == "heartbeat") > before, timeout=3
    )

    gate.release()  # the in-flight model call returns; the turn is abandoned
    thread.join(timeout=10)
    assert failure == []
    assert types(collected) == ["done"]
    assert collected[-1][1]["status"] == "stopped"


# --- a real server: closing the connection ---------------------------------------

import socket

import httpx
import uvicorn


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


@pytest.fixture
def server(env):
    """The app behind a real uvicorn server, which reports client disconnects."""
    models: list[Any] = []
    config = uvicorn.Config(make_app(env, models), host="127.0.0.1", port=free_port(), log_level="warning")
    uvicorn_server = uvicorn.Server(config)
    thread = threading.Thread(target=uvicorn_server.run, daemon=True)
    thread.start()
    wait_until(lambda: uvicorn_server.started)
    try:
        yield SimpleNamespace(base=f"http://127.0.0.1:{config.port}", models=models)
    finally:
        uvicorn_server.should_exit = True
        thread.join(timeout=10)


def test_closing_the_connection_cancels_the_turn(server):
    gate = Gate()
    server.models.append(
        GatedChatModel(replies=[run_sql_call(BY_REGION), AIMessage(content="最终答案")], gate=gate)
    )
    with httpx.Client(base_url=server.base) as c:
        session_id = c.post(SESSIONS, json={"entry": "agent", "agent_id": "sales"}, headers=BOB).json()["id"]
        with c.stream(
            "POST", f"{SESSIONS}/{session_id}/messages", json={"question": "各地区客户数"}, headers=BOB
        ) as response:
            gate.release()  # first model call: asks for the query
            seen: list[str] = []
            for line in response.iter_lines():
                if line.startswith("event:"):
                    seen.append(line.split(":", 1)[1].strip())
                if "sql_result" in seen:
                    break  # leaving the block closes the connection
        time.sleep(0.6)  # let the server notice the disconnect before the model returns
        gate.release()
        wait_until(
            lambda: c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()["messages"][0]["status"]
            != "running"
        )
        turn = c.get(f"{SESSIONS}/{session_id}", headers=BOB).json()["messages"][0]

    assert turn["status"] == "stopped"
    assert [e["type"] for e in turn["events"]] == ["sql_call", "sql_result"]
