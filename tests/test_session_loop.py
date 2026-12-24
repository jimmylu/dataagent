import io

from langchain_core.messages import AIMessage
from rich.console import Console

from genie.session.loop import Session, run_session
from genie.session.render import Renderer
from tests.fake_model import ScriptedChatModel
from tests.test_one import task_call
from tests.test_runtime import run_sql_call

BY_REGION = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"
ORDERS = "SELECT COUNT(*) AS total FROM sales.orders"


class FakeInput:
    """Stands in for input(): returns queued text, or raises a queued exception."""

    def __init__(self, items):
        self.items = list(items)
        self.calls = 0

    def __call__(self, prompt=""):
        self.calls += 1
        if not self.items:
            raise EOFError
        item = self.items.pop(0)
        if isinstance(item, BaseException):
            raise item
        return item


def run(env, inputs, replies, entry="agent", user_id="bob"):
    model = ScriptedChatModel(replies=replies)
    session = Session(
        entry=entry,
        services=env.services,
        model=model,
        user_id=user_id,
        agent=env.agent if entry == "agent" else None,
    )
    buf = io.StringIO()
    renderer = Renderer(
        console=Console(file=buf, width=120, force_terminal=False, no_color=True)
    )
    code = run_session(session, renderer, input_fn=FakeInput(inputs))
    return session, model, buf.getvalue(), code


# --- 3.1 会话状态与循环 ---


def test_second_question_sees_the_first_turn(env):
    _, model, out, code = run(
        env,
        ["各地区客户数", "那订单呢", "/exit"],
        [
            run_sql_call(BY_REGION),
            AIMessage(content="共 52 个"),
            run_sql_call(ORDERS),
            AIMessage(content="共 800 笔"),
        ],
    )
    assert code == 0
    second_turn = model.seen_contents[2]
    assert "各地区客户数" in second_turn
    assert "共 52 个" in second_turn
    assert "那订单呢" in second_turn
    assert "共 52 个" in out and "共 800 笔" in out


def test_exit_command_ends_with_success(env):
    _, model, _, code = run(
        env,
        ["各地区客户数", "/exit", "不应执行"],
        [run_sql_call(BY_REGION), AIMessage(content="ok")],
    )
    assert code == 0
    assert model.call_count == 2


def test_ctrl_d_ends_the_session(env):
    _, model, _, code = run(env, [EOFError()], [])
    assert code == 0
    assert model.call_count == 0


def test_ctrl_c_during_a_turn_cancels_and_continues(env):
    _, model, out, code = run(
        env,
        ["问题1", "问题2", "/exit"],
        [KeyboardInterrupt(), run_sql_call(BY_REGION), AIMessage(content="ok")],
    )
    assert code == 0
    assert "取消" in out
    assert "ok" in out
    assert "问题1" not in model.seen_contents[1]  # the cancelled turn left no trace


def test_ctrl_c_at_the_prompt_does_not_exit(env):
    inputs = FakeInput([KeyboardInterrupt(), "/exit"])
    model = ScriptedChatModel()
    session = Session(
        entry="agent",
        services=env.services,
        model=model,
        user_id="bob",
        agent=env.agent,
    )
    buf = io.StringIO()
    renderer = Renderer(
        console=Console(file=buf, width=120, force_terminal=False, no_color=True)
    )
    assert run_session(session, renderer, input_fn=inputs) == 0
    assert inputs.calls == 2


def test_failed_turn_reports_the_error_and_continues(env):
    _, model, out, code = run(
        env,
        ["问题1", "问题2", "/exit"],
        [RuntimeError("模型连接失败"), AIMessage(content="ok")],
    )
    assert code == 0
    assert "模型连接失败" in out
    assert "ok" in out
    assert "问题1" not in model.seen_contents[1]


def test_empty_input_is_ignored(env):
    _, model, _, code = run(env, ["", "   ", "/exit"], [])
    assert code == 0
    assert model.call_count == 0


def test_artifacts_are_cleared_between_turns(env):
    session, _, _, _ = run(
        env,
        ["问题1", "问题2", "/exit"],
        [
            run_sql_call(BY_REGION),
            AIMessage(content="ok"),
            run_sql_call(ORDERS),
            AIMessage(content="ok"),
        ],
    )
    assert len(session.context.artifacts) == 1


def test_one_session_reports_the_selected_agent(env):
    _, _, out, code = run(
        env,
        ["各地区客户数", "/exit"],
        [
            task_call(),
            run_sql_call(BY_REGION),
            AIMessage(content="子答案"),
            AIMessage(content="汇总"),
        ],
        entry="one",
    )
    assert code == 0
    assert "命中 agent" in out and "销售分析" in out
    assert "汇总" in out


# --- 3.2 会话内命令 ---


def test_help_lists_the_commands(env):
    _, model, out, _ = run(env, ["/help", "/exit"], [])
    for command in ("/help", "/exit", "/clear", "/mode", "/agents"):
        assert command in out
    assert model.call_count == 0


def test_clear_forgets_previous_turns(env):
    _, model, out, _ = run(
        env,
        ["问题1", "/clear", "问题2", "/exit"],
        [AIMessage(content="a1"), AIMessage(content="a2")],
    )
    assert "清除" in out
    assert "问题1" not in model.seen_contents[1]
    assert "问题2" in model.seen_contents[1]


def test_mode_switch_takes_effect_next_turn_and_keeps_context(env):
    _, model, _out, _ = run(
        env,
        ["问题1", "/mode agent", "问题2", "/exit"],
        [AIMessage(content="a1"), AIMessage(content="a2")],
    )
    assert "假设" not in model.seen_system_prompts[0]
    assert "假设" in model.seen_system_prompts[1]
    assert "问题1" in model.seen_contents[1]


def test_mode_without_argument_shows_the_current_mode(env):
    _, _, out, _ = run(env, ["/mode", "/exit"], [])
    assert "chat" in out


def test_mode_rejects_an_unknown_value(env):
    _, model, out, _ = run(env, ["/mode fast", "/exit"], [])
    assert "用法" in out and "chat" in out and "agent" in out
    assert model.call_count == 0


def test_mode_is_rejected_in_a_one_session(env):
    _, model, out, _ = run(env, ["/mode agent", "/exit"], [], entry="one")
    assert "Genie One" in out
    assert model.call_count == 0


def test_unknown_command_suggests_help(env):
    _, model, out, _ = run(env, ["/foo", "/exit"], [])
    assert "/foo" in out and "/help" in out
    assert model.call_count == 0


def test_agents_command_lists_accessible_agents(env):
    _, _, out, _ = run(env, ["/agents", "/exit"], [])
    assert "sales" in out and "销售分析" in out


def test_one_session_explains_a_failed_delegation(env):
    _, _, out, code = run(
        env,
        ["各地区客户数", "/exit"],
        [task_call(subagent_type="nope"), AIMessage(content="没有可用的 agent")],
        entry="one",
    )
    assert code == 0
    assert "无法委派" in out and "nope" in out
    assert "命中 agent" not in out
    assert "执行 SQL" not in out
