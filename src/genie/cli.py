from __future__ import annotations

import json
from pathlib import Path

import typer
import uvicorn

from genie.agents.registry import AgentRegistry
from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import seed_demo_db
from genie.config.models import build_model
from genie.config.settings import Settings, load_settings
from genie.evals.runner import accuracy, report, run_benchmarks
from genie.policy.store import PolicyStore
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services

app = typer.Typer(help="Genie development CLI")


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


@app.command()
def seed() -> None:
    """Create the demo DuckDB database."""
    path = _settings().db_path
    seed_demo_db(path)
    typer.echo(f"seeded {path}")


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


@app.command()
def evaluate(
    agent_id: str,
    min_accuracy: float = typer.Option(
        0.0, "--min-accuracy", help="Exit with code 1 below this accuracy"
    ),
) -> None:
    """Run the agent's benchmarks and print accuracy."""
    services = _services()
    agent = _agent_or_exit(services, agent_id)
    results = run_benchmarks(agent, services, build_model(services.settings))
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
