from __future__ import annotations

from rich.console import Console
from rich.syntax import Syntax
from rich.table import Table

from genie.session.events import (
    AgentSelected,
    DelegationFailed,
    SessionEvent,
    SqlCall,
    SqlResult,
    TextDelta,
)

DEFAULT_MAX_ROWS = 20


class Renderer:
    """Turns session events into terminal output.

    It touches nothing but the console, so it can be tested by feeding events
    and reading the captured text. Colors and styles come from rich and are
    dropped automatically when the console is not a terminal.
    """

    def __init__(
        self, console: Console | None = None, max_rows: int = DEFAULT_MAX_ROWS
    ) -> None:
        self.console = console or Console()
        self.max_rows = max_rows
        self._mid_text = False

    def handle(self, event: SessionEvent) -> None:
        if isinstance(event, TextDelta):
            self.console.print(
                event.text, end="", highlight=False, markup=False, soft_wrap=True
            )
            self._mid_text = True
        elif isinstance(event, AgentSelected):
            label = (
                f"{event.name}（{event.agent_id}）" if event.name else event.agent_id
            )
            self._line(f"→ 命中 agent：{label}", style="bold cyan")
        elif isinstance(event, DelegationFailed):
            self._line(
                f"无法委派给 agent {event.agent_id}：该 agent 不存在或当前用户无权访问。",
                style="bold yellow",
            )
        elif isinstance(event, SqlCall):
            self._render_call(event)
        elif isinstance(event, SqlResult):
            self._render_result(event)

    def turn_end(self) -> None:
        self._start_line()

    def cancelled(self) -> None:
        self._line("已取消本轮。", style="yellow")

    def error(self, message: str) -> None:
        self._line(f"错误：{message}", style="bold red")

    def info(self, message: str) -> None:
        self._line(message)

    def _start_line(self) -> None:
        if self._mid_text:
            self.console.print()
            self._mid_text = False

    def _line(self, text: str, style: str | None = None) -> None:
        self._start_line()
        self.console.print(text, style=style, highlight=False, markup=False)

    def _render_call(self, event: SqlCall) -> None:
        if event.tool == "run_trusted_asset":
            params = ", ".join(f"{k}={v}" for k, v in event.params.items())
            self._line(f"运行可信资产：{event.asset}（参数：{params}）", style="dim")
            if event.sql:
                self._print_sql(event.sql)
            return
        self._line("执行 SQL：", style="dim")
        self._print_sql(event.sql)

    def _print_sql(self, sql: str) -> None:
        self._start_line()
        self.console.print(
            Syntax(
                sql,
                "sql",
                theme="ansi_dark",
                background_color="default",
                word_wrap=True,
            )
        )

    def _render_result(self, event: SqlResult) -> None:
        if event.error:
            self._line(f"查询失败：{event.error}", style="bold red")
            return
        table = Table(show_header=True, header_style="bold")
        for column in event.columns:
            table.add_column(column)
        for row in event.rows[: self.max_rows]:
            table.add_row(*(str(row.get(column, "")) for column in event.columns))
        self._start_line()
        self.console.print(table)
        if len(event.rows) > self.max_rows:
            self._line(
                f"… 共 {len(event.rows)} 行，仅显示前 {self.max_rows} 行", style="dim"
            )
