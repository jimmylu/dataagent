from __future__ import annotations

import json

import typer
import uvicorn

from genie.agents.definition import AgentDefinition
from genie.agents.registry import AgentRegistry
from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import parse_as_of, resolve_as_of, seed_demo_db
from genie.config.models import build_model
from genie.config.settings import Settings, load_settings
from genie.evals.runner import accuracy, report, run_benchmarks
from genie.policy.store import PolicyStore
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services
from genie.session.loop import Session, accessible_agents, run_session
from genie.session.render import Renderer
from genie.session.startup import DEFAULT_USER, StartupError, prepare_services

USER_HELP = f"会话身份（默认 {DEFAULT_USER}）"
app = typer.Typer(
    help="Genie：交互式问数与开发命令",
    invoke_without_command=True,
    no_args_is_help=False,
)


@app.callback(invoke_without_command=True)
def main(
    ctx: typer.Context,
    user: str = typer.Option(DEFAULT_USER, "--user", help=USER_HELP),
) -> None:
    """不带子命令时进入交互首页；`genie one` / `genie agent` 直达会话。"""
    ctx.obj = {"user": user}
    if ctx.invoked_subcommand is None:
        _home(ctx.obj["user"])


def _settings() -> Settings:
    try:
        return load_settings()
    except RuntimeError as exc:
        typer.echo(f"error: {exc}", err=True)
        raise typer.Exit(code=1)


def _services() -> Services:
    settings = _settings()
    if not settings.db_path.exists():
        typer.echo(
            f"error: database {settings.db_path} not found; run `genie seed` first", err=True
        )
        raise typer.Exit(code=1)
    backend = DuckDbBackend(settings.db_path, timeout_s=settings.query_timeout_s)
    return Services(
        settings=settings,
        backend=backend,
        catalog=backend.tables(),
        policy=PolicyStore.from_file(settings.users_file),
    )


def _registry(services: Services) -> AgentRegistry:
    return AgentRegistry.load(services.settings.agents_dir, services.catalog)


def _agent_or_exit(services: Services, agent_id: str):
    try:
        return _registry(services).get(agent_id)
    except KeyError:
        typer.echo(f"error: unknown agent {agent_id}", err=True)
        raise typer.Exit(code=1)


def _agent_label(agent: AgentDefinition) -> str:
    return f"{agent.name}（{agent.id}）\t{agent.description}"


def _session_services(user: str) -> tuple[Services, str]:
    try:
        return prepare_services(user_id=user)
    except StartupError as exc:
        typer.echo(f"error: {exc}", err=True)
        raise typer.Exit(code=1)


def _accessible(services: Services, user_id: str) -> list[AgentDefinition]:
    agents = accessible_agents(services, user_id)
    if not agents:
        typer.echo(f"error: 用户 {user_id} 没有可访问的 Genie Agent", err=True)
        raise typer.Exit(code=1)
    return agents


def _choose(prompt: str, options: list[str]) -> int | None:
    """Show numbered options; return the chosen index, or None when the user quits."""
    for number, option in enumerate(options, 1):
        typer.echo(f"  {number}) {option}")
    typer.echo("  q) 退出")
    while True:
        try:
            answer = typer.prompt(prompt, default="", show_default=False).strip().lower()
        except (typer.Abort, EOFError):
            return None  # Ctrl-C or Ctrl-D at the menu means leaving it
        if answer in ("q", "quit", "exit"):
            return None
        if answer.isdigit() and 1 <= int(answer) <= len(options):
            return int(answer) - 1
        typer.echo("无效的选择，请输入编号或 q 退出。")


def _enter(
    entry: str, services: Services, user_id: str, agent: AgentDefinition | None = None
) -> None:
    session = Session(
        entry=entry,
        services=services,
        model=build_model(services.settings),
        user_id=user_id,
        agent=agent,
    )
    raise typer.Exit(code=run_session(session, Renderer()))


def _enter_one(services: Services, user_id: str) -> None:
    _accessible(services, user_id)  # the router needs at least one agent
    _enter("one", services, user_id)


def _enter_agent(services: Services, user_id: str, agent: AgentDefinition) -> None:
    _enter("agent", services, user_id, agent)


def _home(user: str) -> None:
    services, user_id = _session_services(user)
    agents = accessible_agents(services, user_id)
    typer.echo(f"Genie · 用户 {user_id}")
    options = ["Genie One\t自动选择最合适的 Genie Agent"] + [
        _agent_label(agent) for agent in agents
    ]
    choice = _choose("请选择入口", options)
    if choice is None:
        typer.echo("已退出。")
        raise typer.Exit()
    if choice == 0:
        _enter_one(services, user_id)
    else:
        _enter_agent(services, user_id, agents[choice - 1])


def _user(ctx: typer.Context, user: str | None) -> str:
    """The identity for a subcommand: its own --user, else the one before the command."""
    return user or (ctx.obj or {}).get("user") or DEFAULT_USER


@app.command()
def one(
    ctx: typer.Context,
    user: str | None = typer.Option(None, "--user", help=USER_HELP),
) -> None:
    """直接进入 Genie One 会话。"""
    services, user_id = _session_services(_user(ctx, user))
    _enter_one(services, user_id)


@app.command()
def agent(
    ctx: typer.Context,
    user: str | None = typer.Option(None, "--user", help=USER_HELP),
) -> None:
    """直接进入 Genie Agent 会话。"""
    services, user_id = _session_services(_user(ctx, user))
    agents = _accessible(services, user_id)
    if len(agents) == 1:
        _enter_agent(services, user_id, agents[0])
        return
    choice = _choose("请选择 Genie Agent", [_agent_label(a) for a in agents])
    if choice is None:
        typer.echo("已退出。")
        raise typer.Exit()
    _enter_agent(services, user_id, agents[choice])


@app.command()
def seed(
    as_of: str | None = typer.Option(
        None,
        "--as-of",
        help="数据截止日期 YYYY-MM-DD；缺省取 GENIE_SEED_AS_OF，再缺省取今天",
    ),
) -> None:
    """Create the demo DuckDB database."""
    path = _settings().db_path
    try:
        anchor = resolve_as_of(parse_as_of(as_of) if as_of else None)
    except ValueError as exc:
        typer.echo(f"无效的日期：{exc}")
        raise typer.Exit(code=1) from exc
    seed_demo_db(path, today=anchor)
    typer.echo(f"seeded {path} (as of {anchor.isoformat()})")


@app.command("agents")
def list_agents() -> None:
    """List registered Genie Agents."""
    services = _services()
    for agent in _registry(services).list():
        typer.echo(f"{agent.id}\t{agent.name}\t{agent.description}")


@app.command()
def ask(
    agent_id: str,
    question: str,
    user: str = typer.Option("alice", "--user", help="User identity to run as"),
) -> None:
    """Run one Chat mode question in the terminal."""
    services = _services()
    agent = _agent_or_exit(services, agent_id)
    compiled = build_agent(agent, "chat", services, model=build_model(services.settings))
    ctx = GenieContext(agent_id=agent_id, user_id=user, mode="chat")
    out = compiled.invoke(
        {"messages": [{"role": "user", "content": question}]},
        {"configurable": {"thread_id": f"cli-{agent_id}"}},
        context=ctx,
    )
    typer.echo(out["messages"][-1].content)
    for artifact in ctx.artifacts:
        typer.echo(artifact.sql)
        typer.echo(json.dumps(artifact.rows[:20], ensure_ascii=False, default=str))


def _check_data_anchor(services: Services, as_of: object) -> None:
    """Refuse to evaluate unless the demo data ends on the requested anchor."""
    try:
        result = services.backend.execute("SELECT MAX(order_date) FROM sales.orders")
        actual = result.rows[0][0] if result.rows else None
    except Exception as exc:
        typer.echo(f"error: 无法读取数据锚点：{exc}；请先运行 `genie seed --as-of {as_of}`", err=True)
        raise typer.Exit(code=1) from exc
    if hasattr(actual, "date") and callable(actual.date):
        actual = actual.date()
    if actual != as_of:
        actual_text = actual.isoformat() if hasattr(actual, "isoformat") else str(actual)
        typer.echo(
            f"error: 数据锚点不一致：sales.orders 的 MAX(order_date) 是 {actual_text}，"
            f"期望 {as_of}；请先运行 `genie seed --as-of {as_of}`",
            err=True,
        )
        raise typer.Exit(code=1)


@app.command()
def evaluate(
    agent_id: str,
    min_accuracy: float = typer.Option(
        0.0, "--min-accuracy", help="Exit with code 1 below this accuracy"
    ),
    as_of: str | None = typer.Option(
        None,
        "--as-of",
        help="数据截止日期 YYYY-MM-DD；缺省取 GENIE_SEED_AS_OF，再缺省取今天",
    ),
) -> None:
    """Run the agent's benchmarks and print accuracy."""
    services = _services()
    agent = _agent_or_exit(services, agent_id)
    try:
        anchor = resolve_as_of(parse_as_of(as_of) if as_of else None)
    except ValueError as exc:
        typer.echo(f"无效的日期：{exc}", err=True)
        raise typer.Exit(code=1) from exc
    _check_data_anchor(services, anchor)
    results = run_benchmarks(
        agent, services, build_model(services.settings), as_of=anchor
    )
    typer.echo(report(results))
    if accuracy(results) < min_accuracy:
        raise typer.Exit(code=1)


@app.command()
def serve(host: str = "127.0.0.1", port: int = 8000) -> None:
    """Start the HTTP API."""
    from genie.api.app import create_app

    uvicorn.run(create_app(_services()), host=host, port=port)


if __name__ == "__main__":
    app()
