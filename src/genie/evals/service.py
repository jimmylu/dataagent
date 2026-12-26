from __future__ import annotations

import threading
import uuid
from typing import Any

from genie.agents.definition import AgentDefinition
from genie.api.errors import ApiError
from genie.backends.seed import resolve_as_of
from genie.evals.runner import BenchmarkResult, audit_current_dates, benchmark_runner
from genie.policy.identity import Actor
from genie.workspace.store import InvalidResourceId, stamp, utcnow

INTERRUPTED = "评测中断：服务重启时该评测仍在运行"


class EvaluationService:
    """Benchmark runs of an agent, one at a time per agent, kept in the workspace.

    A run happens in a worker thread and is written after every question, so a
    page can show it while it runs and its history survives a restart.
    """

    def __init__(self, platform: Any) -> None:
        self._platform = platform
        self._lock = threading.Lock()
        self._running: dict[str, str] = {}  # agent id -> evaluation id with a live worker

    def start(self, actor: Actor, agent_id: str) -> dict[str, Any]:
        try:
            agent = self._platform.registry.get(agent_id)
        except KeyError:
            raise ApiError(404, "NOT_FOUND", f"unknown agent: {agent_id}") from None
        permissions = self._platform.permissions(actor)
        if not any(permissions.allows(table) for table in agent.tables):
            raise ApiError(403, "FORBIDDEN", "当前身份无权访问该 agent，无法运行评测")
        if not agent.benchmarks:
            raise ApiError(422, "NO_BENCHMARKS", "该 agent 没有基准题，请先添加基准题")

        with self._lock:
            self._settle(agent_id)
            if agent_id in self._running:
                raise ApiError(409, "EVALUATION_RUNNING", "该 agent 已有评测在进行中")
            doc = self._platform.store.put(
                "evaluations",
                uuid.uuid4().hex,
                {
                    "agent_id": agent_id,
                    "agent_name": agent.name,
                    "user_id": actor.user_id,
                    "status": "running",
                    "total": len(agent.benchmarks),
                    "completed": 0,
                    "passed": 0,
                    "accuracy": 0.0,
                    "results": [],
                    "error": None,
                    "as_of": resolve_as_of().isoformat(),
                    "as_of_checks": [],
                    "started_at": stamp(utcnow()),
                    "finished_at": None,
                },
            )
            self._running[agent_id] = doc["id"]
        threading.Thread(
            target=self._run, args=(agent, actor.user_id, doc), name=f"eval-{agent_id}", daemon=True
        ).start()
        return doc

    def list(self, agent_id: str) -> list[dict[str, Any]]:
        with self._lock:
            self._settle(agent_id)
        return [
            self._summary(doc)
            for doc in self._platform.store.list("evaluations")
            if doc.get("agent_id") == agent_id
        ]

    def get(self, agent_id: str, evaluation_id: str) -> dict[str, Any]:
        with self._lock:
            doc = self._settled(self._load(agent_id, evaluation_id))
            # Old records predate as_of: expose it as null without rewriting the record.
            return doc if "as_of" in doc else {**doc, "as_of": None}

    # --- internals ---------------------------------------------------------

    def _load(self, agent_id: str, evaluation_id: str) -> dict[str, Any]:
        try:
            doc = self._platform.store.get("evaluations", evaluation_id)
        except InvalidResourceId:
            doc = None
        if doc is None or doc.get("agent_id") != agent_id:
            raise ApiError(404, "NOT_FOUND", f"unknown evaluation: {evaluation_id}")
        return doc

    def _settled(self, doc: dict[str, Any]) -> dict[str, Any]:
        """A run still marked running with no worker behind it died with its process."""
        if doc["status"] == "running" and self._running.get(doc["agent_id"]) != doc["id"]:
            doc = self._platform.store.put(
                "evaluations",
                doc["id"],
                {**doc, "status": "failed", "error": INTERRUPTED, "finished_at": stamp(utcnow())},
            )
        return doc

    def _settle(self, agent_id: str) -> None:
        for doc in self._platform.store.list("evaluations"):
            if doc.get("agent_id") == agent_id and doc["status"] == "running":
                self._settled(doc)

    @staticmethod
    def _summary(doc: dict[str, Any]) -> dict[str, Any]:
        keys = (
            "id",
            "agent_id",
            "agent_name",
            "user_id",
            "status",
            "total",
            "completed",
            "passed",
            "accuracy",
            "error",
            "as_of",
            "started_at",
            "finished_at",
        )
        return {key: doc.get(key) for key in keys}

    def _run(self, agent: AgentDefinition, user_id: str, doc: dict[str, Any]) -> None:
        platform = self._platform
        status, error = "completed", None
        try:
            run_one = benchmark_runner(
                agent,
                platform.services,
                platform.make_model(platform.services.settings),
                user_id,
                as_of=doc.get("as_of"),
            )
            results: list[dict[str, Any]] = []
            checks = list(doc.get("as_of_checks", []))
            for index, benchmark in enumerate(agent.benchmarks):
                try:
                    result = run_one(index, benchmark)
                except Exception as exc:  # noqa: BLE001 - one failed question must not stop the run
                    result = BenchmarkResult(
                        benchmark.question, False, None, f"error: {exc}", error=str(exc)
                    )
                results.append(result.as_dict())
                findings = audit_current_dates(
                    benchmark.expected_sql, result.generated_sql, doc.get("as_of")
                )
                checks.append(
                    {
                        "question": benchmark.question,
                        "pinned": not findings,
                        "reasons": sorted({str(finding["reason"]) for finding in findings}),
                        "findings": findings,
                    }
                )
                passed = sum(r["passed"] for r in results)
                doc = platform.store.put(
                    "evaluations",
                    doc["id"],
                    {
                        **doc,
                        "results": results,
                        "completed": len(results),
                        "passed": passed,
                        "accuracy": passed / len(agent.benchmarks),
                        "as_of_checks": checks,
                    },
                )
        except Exception as exc:  # noqa: BLE001 - a run that cannot start is a failed run
            status, error = "failed", str(exc)
        with self._lock:
            self._running.pop(agent.id, None)
            platform.store.put(
                "evaluations",
                doc["id"],
                {**doc, "status": status, "error": error, "finished_at": stamp(utcnow())},
            )
