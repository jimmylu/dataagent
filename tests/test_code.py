from __future__ import annotations

import json
import threading
from dataclasses import replace
from types import SimpleNamespace
from typing import Any

import pytest
from fastapi.testclient import TestClient
from langchain_core.messages import AIMessage
from pydantic import BaseModel

from genie.actions import Action, ActionContext, ActionRegistry, ActionResult
from genie.api.app import create_app
from genie.api.common import ApiError
from genie.workspace import ResourceRef
from tests.agents_dir import agents_dir_with_sales_only
from tests.fake_model import ScriptedChatModel
from tests.test_api_chat import Gate, GatedChatModel, frames, wait_until

ALICE = {"X-User-Id": "alice"}
BOB = {"X-User-Id": "bob"}
DAVE = {"X-User-Id": "dave"}
CODE = "/api/v1/code"


class Rename(BaseModel):
    title: str


class Target(BaseModel):
    id: str


class Retitle(BaseModel):
    id: str
    title: str


def register_page_actions(registry: ActionRegistry) -> None:
    def rename(params: Rename, ctx: ActionContext) -> ActionResult:
        if not ctx.permissions().allows("sales.orders"):
            raise ApiError(403, "FORBIDDEN", "no access to sales.orders")
        doc = ctx.write("dashboards", "d1", {"title": params.title})
        return ActionResult(
            data={"dashboard": doc},
            affected=[ResourceRef("dashboard", "d1")],
            summary=f"重命名为 {params.title}",
        )

    def delete(params: Target, ctx: ActionContext) -> ActionResult:
        ctx.remove("dashboards", params.id)
        return ActionResult(
            data={"deleted": params.id},
            affected=[ResourceRef("dashboard", params.id)],
            summary=f"删除 {params.id}",
        )

    def retitle(params: Retitle, ctx: ActionContext) -> ActionResult:
        doc = ctx.write("dashboards", params.id, {"title": params.title})
        return ActionResult(
            data={"dashboard": doc},
            affected=[ResourceRef("dashboard", params.id)],
            summary=f"重命名 {params.id} 为 {params.title}",
        )

    def boom(params: Rename, ctx: ActionContext) -> ActionResult:
        raise ApiError(403, "FORBIDDEN", "no access to sales.orders")

    def generate(params: Rename, ctx: ActionContext) -> ActionResult:
        return ActionResult(data={"sql": "SELECT 1", "explanation": "一行"}, summary="生成 SQL")

    def rows(params: Rename, ctx: ActionContext) -> ActionResult:
        return ActionResult(data={"rows": ["x" * 40_000]}, summary="返回很多行")

    registry.register(Action("sample.rename", "dashboards", "重命名仪表盘", Rename, rename))
    registry.register(
        Action("sample.delete", "dashboards", "删除仪表盘", Target, delete, destructive=True)
    )
    registry.register(Action("sample.retitle", "dashboards", "重命名指定的仪表盘", Retitle, retitle))
    registry.register(Action("sample.boom", "dashboards", "总是失败", Rename, boom))
    registry.register(Action("sample.generate", "sql", "生成 SQL", Rename, generate, mutates=False))
    registry.register(Action("sample.rows", "sql", "返回很多行", Rename, rows, mutates=False))


def call(name: str, args: dict[str, Any], call_id: str = "t1") -> AIMessage:
    return AIMessage(content="", tool_calls=[{"name": name, "args": args, "id": call_id}])


@pytest.fixture
def code(env):
    models: list[Any] = []
    made = {"n": 0}

    def factory(_settings):
        made["n"] += 1
        return models.pop(0)

    app = create_app(
        env.services,
        workspace_dir=env.workspace,
        web_dist=env.workspace / "no-dist",
        model_factory=factory,
        seed=False,
    )
    register_page_actions(app.state.platform.actions)
    with TestClient(app) as c:
        yield SimpleNamespace(c=c, models=models, platform=app.state.platform, made=made)


@pytest.fixture
def builder_code(env, tmp_path):
    """Genie Code over a private copy of the agents directory, so a deletion is harmless."""
    agents_dir = agents_dir_with_sales_only(tmp_path / "agents")
    services = replace(env.services, settings=replace(env.settings, agents_dir=agents_dir))
    models: list[Any] = []
    app = create_app(
        services,
        workspace_dir=env.workspace,
        web_dist=env.workspace / "no-dist",
        model_factory=lambda _settings: models.pop(0),
        seed=False,
    )
    with TestClient(app) as c:
        yield SimpleNamespace(
            c=c, models=models, platform=app.state.platform, made={"n": 0}, agents_dir=agents_dir
        )


def send(c, text, page="dashboards", headers=ALICE, **context):
    with c.stream(
        "POST", f"{CODE}/messages", json={"text": text, "context": {"page": page, **context}}, headers=headers
    ) as response:
        assert response.status_code == 200, response.read()
        return list(frames(response))


def turn(code, replies, text="请帮我处理", fresh=True, **kwargs):
    """Run one Genie Code turn with a scripted model and return (events, model)."""
    if fresh:
        code.platform.code.invalidate()
    model = replies if isinstance(replies, ScriptedChatModel) else ScriptedChatModel(replies=replies)
    code.models.append(model)
    return send(code.c, text, **kwargs), model


def queue(code, model):
    """Hand Genie Code the model its next turn will use, without sending anything."""
    code.platform.code.invalidate()
    code.models.append(model)
    return model


def conversation(code, headers=ALICE):
    response = code.c.get(f"{CODE}/conversation", headers=headers)
    assert response.status_code == 200
    return response.json()


def step_route(turn_id, step_id, action):
    return f"{CODE}/steps/{turn_id}/{step_id}/{action}"


def types(events):
    return [event for event, _ in events if event != "heartbeat"]


def steps_so_far(code):
    """Steps of the first turn as the conversation document holds them right now."""
    messages = conversation(code)["messages"]
    return messages[0]["steps"] if messages else []


# --- conversation and streaming --------------------------------------------------


def test_a_user_gets_one_conversation_when_two_requests_arrive_together(code):
    store = code.platform.store
    original = store.list
    guard, second, calls = threading.Lock(), threading.Event(), 0

    def list_twice(kind):
        """Both requests look for the conversation before either creates it."""
        nonlocal calls
        result = original(kind)
        if kind == "code":
            with guard:
                calls += 1
                n = calls
            if n == 1:
                second.wait(timeout=1)
            else:
                second.set()
        return result

    store.list = list_twice
    seen: list[dict[str, Any]] = []
    threads = [threading.Thread(target=lambda: seen.append(conversation(code))) for _ in range(2)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(timeout=5)
    assert len(seen) == 2
    assert len({doc["id"] for doc in seen}) == 1
    assert len(store.list("code")) == 1


def test_code_answers_and_persists_the_turn(code):
    events, _ = turn(code, [AIMessage(content="你好")], text="你好")
    assert types(events) == ["text", "done"]
    assert events[0][1]["text"] == "你好"
    assert events[-1][1]["status"] == "completed"

    (turn_doc,) = conversation(code)["messages"]
    assert turn_doc["id"] == events[0][1]["message_id"]
    assert turn_doc["text"] == "你好"
    assert turn_doc["page"] == "dashboards"
    assert turn_doc["user_id"] == "alice"
    assert turn_doc["status"] == "completed"
    assert turn_doc["steps"] == []
    assert [e["type"] for e in turn_doc["events"]] == ["text"]


def test_page_context_travels_with_each_message(code):
    _first, first_model = turn(
        code,
        [AIMessage(content="一")],
        text="第一句",
        title="销售总览",
        selection={"type": "dashboard", "id": "d1"},
        summary={"widgets": ["w1", "w2"]},
    )
    first_context = first_model.seen_contents[0][-2]
    assert "dashboards" in first_context
    assert "销售总览" in first_context
    assert "dashboard: d1" in first_context
    assert '"widgets"' in first_context

    _, second_model = turn(
        code, [AIMessage(content="二")], text="第二句", page="sql", summary={"sql": "SELECT 1"}
    )
    second_context = second_model.seen_contents[0][-2]
    assert "sql" in second_context and "SELECT 1" in second_context
    assert "销售总览" not in second_context
    assert "第一句" in second_model.seen_contents[0]  # the conversation carries on across pages

    assert [m["page"] for m in conversation(code)["messages"]] == ["dashboards", "sql"]


def test_the_page_context_is_a_system_message_and_the_user_message_holds_only_the_users_words(code):
    _, model = turn(
        code,
        [AIMessage(content="好的")],
        text="把选中的仪表盘改名",
        title="销售总览",
        selection={"type": "dashboard", "id": "d1"},
        summary={"widgets": ["w1", "w2"]},
    )
    sent = list(zip(model.seen_types[0], model.seen_contents[0], strict=True))

    # The agent's own prompt comes first, the page context sits right before the user's words.
    assert [kind for kind, _ in sent[-2:]] == ["system", "human"]
    context_prompt = sent[-2][1]
    assert "dashboards" in context_prompt
    assert "销售总览" in context_prompt
    assert "dashboard: d1" in context_prompt
    assert '"widgets"' in context_prompt

    (_, user_message), = [message for message in sent if message[0] == "human"]
    assert "把选中的仪表盘改名" in user_message
    for leaked in ("dashboards", "销售总览", "dashboard: d1", "widgets"):
        assert leaked not in user_message


def test_the_system_prompt_lists_the_actions_of_the_page_and_the_common_ones(code):
    _, model = turn(code, [AIMessage(content="ok")])
    prompt = model.seen_system_prompts[0]
    assert "sample__rename（重命名仪表盘）" in prompt
    assert "catalog__search" in prompt
    assert "本页面的动作" in prompt


def test_the_graph_is_compiled_once_per_page(code):
    turn(code, [AIMessage(content="一")])
    turn(code, [AIMessage(content="二")], fresh=False)
    assert code.made["n"] == 1
    turn(code, [AIMessage(content="三")], page="sql", fresh=False)
    assert code.made["n"] == 2
    code.platform.code.invalidate()
    turn(code, [AIMessage(content="四")], fresh=False)
    assert code.made["n"] == 3


def test_the_conversation_survives_reopening(code):
    turn(code, [call("sample__rename", {"title": "新"}), AIMessage(content="已改名")], text="改名")
    (turn_doc,) = conversation(code)["messages"]
    assert turn_doc["steps"][0]["action"] == "sample.rename"
    assert [e["type"] for e in turn_doc["events"]] == ["step", "step", "state_changed", "text"]

    _, model = turn(code, [AIMessage(content="好的")], text="再看看")
    contents = model.seen_contents[0]
    assert "改名" in contents and "已改名" in contents


def test_the_conversation_and_a_step_waiting_for_confirmation_survive_a_page_refresh(code):
    code.platform.store.put("dashboards", "d1", {"title": "旧"})
    turn(code, [AIMessage(content="好的")], text="先打个招呼")
    events, _ = turn(code, [call("sample__delete", {"id": "d1"}), AIMessage(content="请确认")], text="删掉它")
    turn_id = events[0][1]["message_id"]
    step = events[1][1]["step"]

    # the page is refreshed: the panel asks for the conversation again and gets all of it back
    messages = conversation(code)["messages"]
    assert [message["text"] for message in messages] == ["先打个招呼", "删掉它"]
    assert [message["page"] for message in messages] == ["dashboards", "dashboards"]
    assert [e["type"] for e in messages[0]["events"]] == ["text"]
    assert messages[0]["steps"] == []
    (waiting,) = messages[1]["steps"]
    assert waiting["id"] == step["id"]
    assert waiting["action"] == "sample.delete"
    assert waiting["status"] == "pending_confirmation"
    assert [e["type"] for e in messages[1]["events"]] == ["step", "step", "text"]
    assert code.platform.store.get("dashboards", "d1")["title"] == "旧"

    # the step is still waiting after the refresh, and can be confirmed then
    confirmed = code.c.post(step_route(turn_id, step["id"], "confirm"), headers=ALICE)
    assert confirmed.status_code == 200
    assert code.platform.store.get("dashboards", "d1") is None
    assert conversation(code)["messages"][1]["steps"][0]["status"] == "done"


def test_each_user_has_their_own_conversation(code):
    turn(code, [AIMessage(content="alice 的回答")], text="alice 的问题")
    assert conversation(code)["messages"][0]["text"] == "alice 的问题"
    assert conversation(code, headers=BOB)["messages"] == []


def test_requests_are_validated(code):
    c = code.c
    assert c.post(f"{CODE}/messages", json={"text": "x", "context": {"page": "nope"}}, headers=ALICE).status_code == 422
    assert c.post(f"{CODE}/messages", json={"text": "", "context": {"page": "chat"}}, headers=ALICE).status_code == 422
    assert c.post(f"{CODE}/messages", json={"text": "x"}, headers=ALICE).status_code == 422
    assert c.post(f"{CODE}/messages", json={"text": "x", "context": {"page": "chat"}}).status_code == 401
    assert c.get(f"{CODE}/conversation").status_code == 401


# --- actions -------------------------------------------------------------------


def test_code_runs_a_page_action_as_a_visible_step(code):
    code.platform.store.put("dashboards", "d1", {"title": "旧"})
    events, _ = turn(code, [call("sample__rename", {"title": "新名字"}), AIMessage(content="已重命名")])

    assert types(events) == ["step", "step", "state_changed", "text", "done"]
    started, finished = events[0][1]["step"], events[1][1]["step"]
    assert started["status"] == "running"
    assert started["action"] == "sample.rename"
    assert started["page"] == "dashboards"
    assert started["params"] == {"title": "新名字"}
    assert finished["id"] == started["id"]
    assert finished["status"] == "done"
    assert finished["summary"] == "重命名为 新名字"
    assert finished["error"] is None
    assert finished["affected"] == [{"type": "dashboard", "id": "d1"}]
    assert finished["undoable"] is True
    assert events[2][1]["resources"] == [{"type": "dashboard", "id": "d1"}]
    assert [data["seq"] for _, data in events] == [1, 2, 3, 4, 5]

    assert code.platform.store.get("dashboards", "d1")["title"] == "新名字"
    (entry,) = code.platform.audit.query()
    assert entry["actor"] == {"kind": "genie-code", "user_id": "alice"}
    assert entry["action"] == "sample.rename"
    assert entry["resource"] == {"type": "dashboard", "id": "d1"}
    assert entry["result"] == "success"
    assert conversation(code)["messages"][0]["steps"] == [finished]


def test_a_finished_step_carries_what_the_action_returned(code):
    """The page reads what an action produced (the generated SQL, say) from the step itself."""
    events, _ = turn(
        code, [call("sample__generate", {"title": "x"}), AIMessage(content="好了")], page="sql"
    )
    started, finished = events[0][1]["step"], events[1][1]["step"]
    assert started["result"] is None
    assert finished["result"] == {"sql": "SELECT 1", "explanation": "一行"}
    assert conversation(code)["messages"][0]["steps"][0]["result"] == finished["result"]


def test_a_step_leaves_out_a_result_that_is_too_large_to_keep(code):
    events, _ = turn(
        code, [call("sample__rows", {"title": "x"}), AIMessage(content="好了")], page="sql"
    )
    finished = events[1][1]["step"]
    assert finished["status"] == "done"
    assert finished["summary"] == "返回很多行"
    assert finished["result"] is None
    assert conversation(code)["messages"][0]["steps"][0]["result"] is None


def test_a_confirmed_step_carries_what_the_action_returned(code):
    code.platform.store.put("dashboards", "d1", {"title": "旧"})
    events, _ = turn(code, [call("sample__delete", {"id": "d1"}), AIMessage(content="请确认")])
    step = events[1][1]["step"]
    assert step["result"] is None
    turn_id = events[0][1]["message_id"]

    confirmed = code.c.post(step_route(turn_id, step["id"], "confirm"), headers=ALICE)
    assert confirmed.status_code == 200
    assert confirmed.json()["step"]["result"] == {"deleted": "d1"}


def test_code_cannot_run_another_pages_action(code):
    # agent.save is the Agent builder page's own action, not something the dashboards page offers
    events, model = turn(
        code, [call("agent__save", {"agent_id": "a1"}), AIMessage(content="这属于 Agent 构建页")]
    )
    assert types(events) == ["step", "text", "done"]
    step = events[0][1]["step"]
    assert step["status"] == "failed"
    assert step["action"] == "agent__save"
    assert "动作不可用" in step["error"]
    assert code.platform.store.get("drafts", "a1") is None
    (entry,) = code.platform.audit.query()
    assert entry["actor"] == {"kind": "genie-code", "user_id": "alice"}
    assert entry["result"] == "failure"
    # Genie Code can say which page owns it
    assert "agent__save" in model.seen_system_prompts[0]
    assert "Agent 构建器" in model.seen_system_prompts[0]


def test_code_can_use_common_read_only_actions_on_any_page(code):
    events, _ = turn(
        code, [call("catalog__search", {"query": "phone"}), AIMessage(content="找到了")], page="governance"
    )
    assert types(events) == ["step", "step", "text", "done"]
    step = events[1][1]["step"]
    assert step["action"] == "catalog.search"
    assert step["page"] == "common"
    assert step["status"] == "done"
    assert step["undoable"] is False


def test_a_failed_action_does_not_end_the_conversation(code):
    events, _ = turn(code, [call("sample__boom", {"title": "x"}), AIMessage(content="没有权限")])
    assert types(events) == ["step", "step", "text", "done"]
    assert events[1][1]["step"]["status"] == "failed"
    assert events[1][1]["step"]["error"] == "no access to sales.orders"
    assert events[-1][1]["status"] == "completed"
    assert code.platform.audit.query()[0]["result"] == "failure"

    events, _ = turn(code, [AIMessage(content="继续")], text="那继续吧")
    assert events[-1][1]["status"] == "completed"


def test_a_call_with_invalid_arguments_is_audited_as_a_failure(code):
    events, _ = turn(code, [call("dashboard__rename", {"title": "新"}), AIMessage(content="参数不对")])
    step = events[1][1]["step"]
    assert step["status"] == "failed"
    assert step["error"]
    assert code.platform.store.list("dashboards") == []

    (entry,) = code.platform.audit.query()
    assert entry["actor"] == {"kind": "genie-code", "user_id": "alice"}
    assert (entry["action"], entry["result"], entry["resource"]) == (
        "dashboard.rename",
        "failure",
        {"type": "dashboard", "id": None},
    )


def test_genie_code_acts_as_the_current_identity(code):
    events, _ = turn(
        code, [call("sample__rename", {"title": "新"}), AIMessage(content="没有权限")], headers=DAVE
    )
    assert events[1][1]["step"]["status"] == "failed"
    assert code.platform.store.get("dashboards", "d1") is None
    (entry,) = code.platform.audit.query()
    assert entry["actor"] == {"kind": "genie-code", "user_id": "dave"}
    assert entry["result"] == "failure"


# --- confirmation ----------------------------------------------------------------


def test_a_destructive_action_waits_for_confirmation(code):
    code.platform.store.put("dashboards", "d1", {"title": "旧"})
    events, _ = turn(code, [call("sample__delete", {"id": "d1"}), AIMessage(content="请确认")])

    assert types(events) == ["step", "step", "text", "done"]  # nothing changed yet
    step = events[1][1]["step"]
    assert step["status"] == "pending_confirmation"
    assert step["destructive"] is True
    assert step["undoable"] is False
    assert code.platform.store.get("dashboards", "d1")["title"] == "旧"
    assert code.platform.audit.query() == []

    turn_id = events[0][1]["message_id"]
    confirmed = code.c.post(step_route(turn_id, step["id"], "confirm"), headers=ALICE)
    assert confirmed.status_code == 200
    assert confirmed.json()["step"]["status"] == "done"
    assert confirmed.json()["changed"] == [{"type": "dashboard", "id": "d1"}]
    assert code.platform.store.get("dashboards", "d1") is None
    (entry,) = code.platform.audit.query()
    assert entry["actor"] == {"kind": "genie-code", "user_id": "alice"}
    assert entry["action"] == "sample.delete"
    assert entry["result"] == "success"
    assert conversation(code)["messages"][0]["steps"][0]["status"] == "done"


def test_genie_code_deletes_an_agent_after_confirmation(builder_code):
    events, _ = turn(
        builder_code,
        [call("agent__delete", {"agent_id": "sales"}), AIMessage(content="请确认")],
        page="agents",
    )
    assert types(events) == ["step", "step", "text", "done"]  # nothing changed yet
    step = events[1][1]["step"]
    assert step["status"] == "pending_confirmation"
    assert (builder_code.agents_dir / "sales" / "agent.yaml").exists()

    turn_id = events[0][1]["message_id"]
    confirmed = builder_code.c.post(step_route(turn_id, step["id"], "confirm"), headers=ALICE)
    assert confirmed.status_code == 200
    assert confirmed.json()["step"]["status"] == "done"
    assert not (builder_code.agents_dir / "sales" / "agent.yaml").exists()
    assert [a.id for a in builder_code.platform.registry.list()] == []
    (entry,) = builder_code.platform.audit.query()
    assert entry["actor"] == {"kind": "genie-code", "user_id": "alice"}
    assert (entry["action"], entry["result"], entry["resource"]) == (
        "agent.delete",
        "success",
        {"type": "agent", "id": "sales"},
    )


def test_cancelling_a_destructive_action_changes_nothing_and_tells_genie_code(code):
    code.platform.store.put("dashboards", "d1", {"title": "旧"})
    events, _ = turn(code, [call("sample__delete", {"id": "d1"}), AIMessage(content="请确认")])
    step = events[1][1]["step"]
    turn_id = events[0][1]["message_id"]

    cancelled = code.c.post(step_route(turn_id, step["id"], "cancel"), headers=ALICE)
    assert cancelled.status_code == 200
    assert cancelled.json()["step"]["status"] == "cancelled"
    assert cancelled.json()["changed"] == []
    assert code.platform.store.get("dashboards", "d1")["title"] == "旧"
    assert code.platform.audit.query() == []

    _, model = turn(code, [AIMessage(content="好的")], text="还继续吗")
    last = model.seen_contents[0][-1]
    assert "未执行" in last
    assert "sample.delete" in last


def test_resolving_a_step_that_is_not_pending_is_rejected(code):
    events, _ = turn(code, [call("sample__rename", {"title": "新"}), AIMessage(content="好了")])
    turn_id = events[0][1]["message_id"]
    step_id = events[1][1]["step"]["id"]

    for action in ("confirm", "cancel"):
        response = code.c.post(step_route(turn_id, step_id, action), headers=ALICE)
        assert response.status_code == 409, action
        assert response.json()["error"]["code"] == "NOT_PENDING"
    assert code.c.post(step_route(turn_id, "nope", "confirm"), headers=ALICE).status_code == 404
    assert code.c.post(step_route("nope", step_id, "confirm"), headers=ALICE).status_code == 404
    assert code.c.post(step_route(turn_id, step_id, "confirm"), headers=BOB).status_code == 404


def test_a_step_confirmed_while_the_turn_runs_stays_confirmed(code):
    """The turn goes on after a destructive step waits, so the user can decide while it runs."""
    code.platform.store.put("dashboards", "d1", {"title": "旧"})
    gate = Gate()
    queue(
        code,
        GatedChatModel(
            replies=[call("sample__delete", {"id": "d1"}), AIMessage(content="请确认")], gate=gate
        ),
    )
    thread, _collected, failure = start_in_background(code.c, "删除 d1")

    gate.release()  # first model call: the destructive step
    wait_until(
        lambda: steps_so_far(code) and steps_so_far(code)[0]["status"] == "pending_confirmation"
    )
    step = steps_so_far(code)[0]
    turn_id = conversation(code)["messages"][0]["id"]
    confirmed = code.c.post(step_route(turn_id, step["id"], "confirm"), headers=ALICE)
    assert confirmed.status_code == 200
    assert code.platform.store.get("dashboards", "d1") is None

    gate.release()  # the turn finishes
    thread.join(timeout=10)
    assert failure == []
    assert steps_so_far(code)[0]["status"] == "done"

    again = code.c.post(step_route(turn_id, step["id"], "confirm"), headers=ALICE)
    assert again.status_code == 409
    assert code.platform.audit.query()[0]["action"] == "sample.delete"
    assert len(code.platform.audit.query()) == 1


def test_a_step_undone_while_the_turn_runs_stays_undone(code):
    code.platform.store.put("dashboards", "d1", {"title": "旧"})
    gate = Gate()
    queue(
        code,
        GatedChatModel(
            replies=[call("sample__rename", {"title": "新"}), AIMessage(content="好了")], gate=gate
        ),
    )
    thread, _collected, failure = start_in_background(code.c, "改名")

    gate.release()  # first model call: the rename
    wait_until(lambda: steps_so_far(code) and steps_so_far(code)[0]["status"] == "done")
    step = steps_so_far(code)[0]
    turn_id = conversation(code)["messages"][0]["id"]
    undone = code.c.post(step_route(turn_id, step["id"], "undo"), headers=ALICE)
    assert undone.status_code == 200

    gate.release()  # the turn finishes
    thread.join(timeout=10)
    assert failure == []
    assert steps_so_far(code)[0]["status"] == "undone"
    assert code.platform.store.get("dashboards", "d1")["title"] == "旧"


# --- undo ------------------------------------------------------------------------


def test_undo_restores_the_version_before_the_step(code):
    code.platform.store.put("dashboards", "d1", {"title": "旧"})
    events, _ = turn(code, [call("sample__rename", {"title": "新"}), AIMessage(content="好了")])
    step = events[1][1]["step"]
    turn_id = events[0][1]["message_id"]

    undone = code.c.post(step_route(turn_id, step["id"], "undo"), headers=ALICE)
    assert undone.status_code == 200
    assert undone.json()["step"]["status"] == "undone"
    assert undone.json()["step"]["undoable"] is False
    assert undone.json()["changed"] == [{"type": "dashboard", "id": "d1"}]
    assert code.platform.store.get("dashboards", "d1")["title"] == "旧"
    assert conversation(code)["messages"][0]["steps"][0]["status"] == "undone"

    again = code.c.post(step_route(turn_id, step["id"], "undo"), headers=ALICE)
    assert again.status_code == 409
    assert again.json()["error"]["code"] == "NOT_UNDOABLE"


def test_undo_is_refused_when_a_later_step_changed_the_same_resource(code):
    code.platform.store.put("dashboards", "d1", {"title": "旧"})
    first, _ = turn(code, [call("sample__rename", {"title": "新"}), AIMessage(content="好了")], text="第一次")
    second, _ = turn(code, [call("sample__rename", {"title": "更新"}), AIMessage(content="又好了")], text="第二次")
    first_step = first[1][1]["step"]
    second_step = second[1][1]["step"]

    refused = code.c.post(step_route(first[0][1]["message_id"], first_step["id"], "undo"), headers=ALICE)
    assert refused.status_code == 409
    assert refused.json()["error"]["code"] == "NOT_UNDOABLE"
    assert code.platform.store.get("dashboards", "d1")["title"] == "更新"
    # The later change keeps its revision, and the step it superseded offers no undo.
    assert code.platform.revisions.restorable("dashboards", "d1", second_step["id"]) is True
    (first_doc, second_doc) = conversation(code)["messages"]
    assert first_doc["steps"][0]["status"] == "done"
    assert first_doc["steps"][0]["undoable"] is False
    assert second_doc["steps"][0]["undoable"] is True

    # Undoing the later step first leaves the earlier one undoable again.
    undone = code.c.post(step_route(second[0][1]["message_id"], second_step["id"], "undo"), headers=ALICE)
    assert undone.status_code == 200
    assert code.platform.store.get("dashboards", "d1")["title"] == "新"
    (first_doc, _) = conversation(code)["messages"]
    assert first_doc["steps"][0]["undoable"] is True


def test_undo_restores_nothing_when_another_step_of_the_turn_cannot_be_undone(code):
    code.platform.store.put("dashboards", "d1", {"title": "旧一"})
    code.platform.store.put("dashboards", "d2", {"title": "旧二"})
    events, _ = turn(
        code,
        [
            call("sample__rename", {"title": "新一"}),
            call("sample__retitle", {"id": "d2", "title": "新二"}, call_id="t2"),
            AIMessage(content="好了"),
        ],
    )
    turn_id = events[0][1]["message_id"]
    first_step, second_step = conversation(code)["messages"][0]["steps"]
    assert [step["undoable"] for step in (first_step, second_step)] == [True, True]

    # A later turn changes d1 again: the first step of the first turn can no longer be undone.
    turn(code, [call("sample__rename", {"title": "最新"}), AIMessage(content="又好了")], text="再改一次")

    refused = code.c.post(step_route(turn_id, second_step["id"], "undo"), headers=ALICE)
    assert refused.status_code == 409
    assert refused.json()["error"]["code"] == "NOT_UNDOABLE"
    assert refused.json()["error"]["message"]
    assert code.platform.store.get("dashboards", "d1")["title"] == "最新"
    assert code.platform.store.get("dashboards", "d2")["title"] == "新二"
    steps = conversation(code)["messages"][0]["steps"]
    assert [step["status"] for step in steps] == ["done", "done"]
    assert [step["undoable"] for step in steps] == [False, False]


def test_a_step_that_changed_nothing_offers_no_undo(code):
    events, _ = turn(code, [call("catalog__search", {"query": "phone"}), AIMessage(content="找到了")])
    step = events[1][1]["step"]
    response = code.c.post(step_route(events[0][1]["message_id"], step["id"], "undo"), headers=ALICE)
    assert response.status_code == 409
    assert response.json()["error"]["code"] == "NOT_UNDOABLE"


# --- stopping --------------------------------------------------------------------


def start_in_background(c, text, headers=ALICE):
    collected: list[tuple[str, Any]] = []
    failure: list[BaseException] = []

    def read() -> None:
        try:
            with c.stream(
                "POST", f"{CODE}/messages", json={"text": text, "context": {"page": "dashboards"}}, headers=headers
            ) as response:
                collected.extend(frames(response))
        except BaseException as exc:  # noqa: BLE001 - reported to the main thread
            failure.append(exc)

    thread = threading.Thread(target=read)
    thread.start()
    return thread, collected, failure


def test_stop_keeps_finished_steps_and_cancels_the_rest(code):
    code.platform.store.put("dashboards", "d1", {"title": "旧"})
    gate = Gate()
    queue(
        code,
        GatedChatModel(
            replies=[call("sample__rename", {"title": "新"}, "t1"), call("sample__rename", {"title": "再改"}, "t2")],
            gate=gate,
        ),
    )
    thread, collected, failure = start_in_background(code.c, "改名两次")

    gate.release()  # first model call: rename
    wait_until(lambda: len(steps_so_far(code)) == 1)  # the turn may not have started yet
    wait_until(lambda: steps_so_far(code)[0]["status"] == "done")
    turn_id = collected[0][1]["message_id"]

    stopped = code.c.post(f"{CODE}/stop", json={"turn_id": turn_id}, headers=ALICE)
    assert stopped.status_code == 202
    assert stopped.json() == {"status": "stopping"}

    gate.release()  # second model call returns; its action is never run
    thread.join(timeout=10)
    assert failure == []
    assert types(collected) == ["step", "step", "state_changed", "step", "done"]
    assert collected[3][1]["step"]["status"] == "cancelled"
    assert collected[-1][1]["status"] == "stopped"

    (turn_doc,) = conversation(code)["messages"]
    assert turn_doc["status"] == "stopped"
    assert [s["status"] for s in turn_doc["steps"]] == ["done", "cancelled"]
    assert code.platform.store.get("dashboards", "d1")["title"] == "新"


def test_stopping_when_nothing_runs_reports_the_turn_status(code):
    events, _ = turn(code, [AIMessage(content="好了")])
    turn_id = events[0][1]["message_id"]
    stopped = code.c.post(f"{CODE}/stop", json={"turn_id": turn_id}, headers=ALICE)
    assert stopped.status_code == 200
    assert stopped.json() == {"status": "completed"}
    assert code.c.post(f"{CODE}/stop", json={"turn_id": "nope"}, headers=ALICE).status_code == 404
    assert code.c.post(f"{CODE}/stop", json={"turn_id": turn_id}, headers=BOB).status_code == 404


def test_only_one_turn_runs_at_a_time(code):
    gate = Gate()
    queue(code, GatedChatModel(replies=[AIMessage(content="好了")], gate=gate))
    thread, _collected, failure = start_in_background(code.c, "第一句")
    wait_until(lambda: code.platform.code.is_running())

    second = code.c.post(
        f"{CODE}/messages", json={"text": "第二句", "context": {"page": "dashboards"}}, headers=ALICE
    )
    assert second.status_code == 409
    assert second.json()["error"]["code"] == "TURN_RUNNING"

    turn_id = conversation(code)["messages"][0]["id"]
    code.c.post(f"{CODE}/stop", json={"turn_id": turn_id}, headers=ALICE)
    gate.release()
    thread.join(timeout=10)
    assert failure == []
    assert json.dumps(conversation(code)["messages"])  # readable, one turn
    assert len(conversation(code)["messages"]) == 1
