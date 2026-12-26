"""What can be done with a chat result: keep it on a dashboard, or ask what to ask next."""

from __future__ import annotations

from pydantic import BaseModel, Field

from genie.actions.keep_result import (
    AddToDashboard,
    CreateDashboard,
    add_result_to_dashboard,
    create_dashboard_from_result,
)
from genie.actions.llm import ask, parse_questions
from genie.actions.registry import (
    Action,
    ActionContext,
    ActionRegistry,
    ActionResult,
    ResourceTarget,
)

CHAT_PAGE = "chat"
FOLLOWUP_SYSTEM = (
    "你是数据分析助手。根据用户刚才的问题和查询结果，提出 3 个有价值的追问。"
    "只输出一个 JSON 数组，数组里是 3 个中文问句，不要解释。"
)


class SuggestFollowups(BaseModel):
    question: str = Field(min_length=1, max_length=4000)
    sql: str | None = None
    answer: str | None = None


def _add_to_dashboard(params: AddToDashboard, ctx: ActionContext) -> ActionResult:
    return add_result_to_dashboard(params, ctx, "问数结果")


def _create_dashboard(params: CreateDashboard, ctx: ActionContext) -> ActionResult:
    return create_dashboard_from_result(params, ctx, "问数结果")


def _suggest_followups(params: SuggestFollowups, ctx: ActionContext) -> ActionResult:
    reply = ask(
        ctx,
        FOLLOWUP_SYSTEM,
        f"问题：{params.question}\nSQL：{params.sql or '（无）'}\n回答：{params.answer or '（无）'}",
    )
    questions = parse_questions(reply)
    return ActionResult(data={"questions": questions}, summary=f"生成 {len(questions)} 个追问")


def register_chat_actions(registry: ActionRegistry) -> None:
    """What a person or Genie Code can do with the result of a question."""
    registry.register(
        Action(
            "chat.add_to_dashboard",
            CHAT_PAGE,
            "把一条问数结果加入已有仪表盘：标题、图表类型（table/bar/line/area/pie/metric）、只读 SQL 与字段映射",
            AddToDashboard,
            _add_to_dashboard,
            resource=ResourceTarget("dashboard", "dashboard_id"),
        )
    )
    registry.register(
        Action(
            "chat.create_dashboard",
            CHAT_PAGE,
            "新建一个仪表盘并把一条问数结果作为它的第一个组件",
            CreateDashboard,
            _create_dashboard,
        )
    )
    registry.register(
        Action(
            "chat.suggest_followups",
            CHAT_PAGE,
            "根据刚才的问题、SQL 与回答，生成 3 个可以接着问的问题",
            SuggestFollowups,
            _suggest_followups,
            mutates=False,
        )
    )
