import io

from rich.console import Console

from genie.session.events import (
    AgentSelected,
    DelegationFailed,
    SqlCall,
    SqlResult,
    TextDelta,
)
from genie.session.render import Renderer

SQL = "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"
ORDERS_SQL = "SELECT COUNT(*) AS total FROM sales.orders"


def make_renderer(**kwargs):
    buf = io.StringIO()
    console = Console(file=buf, width=120, force_terminal=False, no_color=True)
    return Renderer(console=console, **kwargs), buf


def result(region="east", n=52):
    return SqlResult(sql=SQL, columns=("region", "n"), rows=({"region": region, "n": n},))


def test_text_is_streamed_without_line_breaks():
    r, buf = make_renderer()
    r.handle(TextDelta("各地区"))
    r.handle(TextDelta("客户数"))
    assert buf.getvalue() == "各地区客户数"
    r.turn_end()
    assert buf.getvalue() == "各地区客户数\n"


def test_agent_selected_is_shown_with_id_and_name():
    r, buf = make_renderer()
    r.handle(AgentSelected(agent_id="sales", name="销售分析"))
    out = buf.getvalue()
    assert "sales" in out and "销售分析" in out


def test_failed_delegation_is_explained():
    r, buf = make_renderer()
    r.handle(DelegationFailed(agent_id="nope"))
    out = buf.getvalue()
    assert "无法委派" in out and "nope" in out
    assert "命中" not in out


def test_sql_call_shows_the_sql():
    r, buf = make_renderer()
    r.handle(SqlCall(tool="run_sql", sql=SQL))
    assert SQL in buf.getvalue()


def test_trusted_asset_call_shows_name_and_params():
    r, buf = make_renderer()
    r.handle(SqlCall(tool="run_trusted_asset", asset="top_customers", params={"n": 3}))
    out = buf.getvalue()
    assert "top_customers" in out and "n=3" in out


def test_trusted_asset_call_shows_its_sql():
    r, buf = make_renderer()
    r.handle(
        SqlCall(tool="run_trusted_asset", sql=SQL, asset="top_customers", params={"n": 3})
    )
    out = buf.getvalue()
    assert "top_customers" in out and "n=3" in out and SQL in out


def test_sql_result_renders_a_table():
    r, buf = make_renderer()
    r.handle(
        SqlResult(
            sql=SQL,
            columns=("region", "n"),
            rows=({"region": "east", "n": 52}, {"region": "west", "n": 55}),
        )
    )
    out = buf.getvalue()
    for expected in ("region", "n", "east", "52", "west", "55"):
        assert expected in out


def test_sql_error_shows_the_message_and_no_table():
    r, buf = make_renderer()
    r.handle(
        SqlResult(
            sql="SELECT * FROM hr.salaries",
            columns=(),
            rows=(),
            error="ERROR: table hr.salaries is not available",
        )
    )
    out = buf.getvalue()
    assert "hr.salaries is not available" in out
    assert "┏" not in out


def test_each_query_in_a_turn_is_shown():
    r, buf = make_renderer()
    r.handle(SqlCall(tool="run_sql", sql=SQL))
    r.handle(result())
    r.handle(SqlCall(tool="run_sql", sql=ORDERS_SQL))
    r.handle(SqlResult(sql=ORDERS_SQL, columns=("total",), rows=({"total": 800},)))
    out = buf.getvalue()
    assert SQL in out and ORDERS_SQL in out
    assert "52" in out and "800" in out


def test_non_text_event_after_text_starts_on_a_new_line():
    r, buf = make_renderer()
    r.handle(TextDelta("部分回答"))
    r.handle(SqlCall(tool="run_sql", sql=SQL))
    assert buf.getvalue().startswith("部分回答\n")


def test_large_result_is_capped_with_a_row_count():
    rows = tuple({"id": i} for i in range(50))
    r, buf = make_renderer(max_rows=20)
    r.handle(SqlResult(sql="SELECT id FROM t", columns=("id",), rows=rows))
    out = buf.getvalue()
    assert "共 50 行" in out and "前 20 行" in out
    assert "49" not in out


def test_output_has_no_ansi_escapes():
    r, buf = make_renderer()
    r.handle(AgentSelected(agent_id="sales", name="销售分析"))
    r.handle(SqlCall(tool="run_sql", sql=SQL))
    r.handle(result())
    r.handle(TextDelta("完成"))
    r.turn_end()
    assert "\x1b[" not in buf.getvalue()


def test_cancelled_and_error_messages():
    r, buf = make_renderer()
    r.cancelled()
    assert "取消" in buf.getvalue()

    r, buf = make_renderer()
    r.error("模型连接失败")
    assert "模型连接失败" in buf.getvalue()


def test_info_is_printed_on_its_own_line():
    r, buf = make_renderer()
    r.info("已清除上下文")
    assert buf.getvalue().rstrip("\n") == "已清除上下文"
