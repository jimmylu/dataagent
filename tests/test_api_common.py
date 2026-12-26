from __future__ import annotations

import pytest
from fastapi import Depends
from fastapi.testclient import TestClient
from pydantic import BaseModel

from genie.api.app import create_app
from genie.api.common import ApiError, current_actor
from genie.policy.identity import Actor

ALICE = {"X-User-Id": "alice"}
BOB = {"X-User-Id": "bob"}
DAVE = {"X-User-Id": "dave"}


class Echo(BaseModel):
    text: str
    count: int


@pytest.fixture
def client(env, tmp_path):
    """The real app plus a few probe routes that exercise the shared API pieces."""
    app = create_app(env.services, workspace_dir=tmp_path / "workspace", web_dist=tmp_path / "no-dist", seed=False)

    @app.get("/api/v1/_probe/whoami")
    def whoami(actor: Actor = Depends(current_actor)):
        return {
            "user_id": actor.user_id,
            "kind": actor.kind,
            "groups": list(app.state.platform.user(actor).groups),
            "tables": sorted(app.state.platform.permissions(actor).tables),
        }

    @app.get("/api/v1/_probe/forbidden")
    def forbidden(actor: Actor = Depends(current_actor)):
        raise ApiError(403, "FORBIDDEN", "no access to sales.orders", details={"table": "sales.orders"})

    @app.get("/api/v1/_probe/boom")
    def boom():
        raise RuntimeError("secret table name leaked")

    @app.post("/api/v1/_probe/echo")
    def echo(body: Echo):
        return body.model_dump()

    @app.get("/api/v1/agents/_probe/boom")
    @app.get("/api/v1/one/_probe/boom")
    def legacy_boom():
        raise RuntimeError("secret table name leaked")

    return TestClient(app, raise_server_exceptions=False)


def test_header_identity_is_resolved_to_an_actor(client):
    body = client.get("/api/v1/_probe/whoami", headers=ALICE).json()
    assert body["user_id"] == "alice"
    assert body["kind"] == "user"
    assert body["groups"] == ["sales_all"]
    assert body["tables"] == ["sales.*"]


def test_a_different_identity_gets_its_own_permissions(client):
    body = client.get("/api/v1/_probe/whoami", headers=DAVE).json()
    assert body["user_id"] == "dave"
    assert body["tables"] == []


def test_unknown_user_is_401_with_the_unified_error_body(client):
    response = client.get("/api/v1/_probe/whoami", headers={"X-User-Id": "mallory"})
    assert response.status_code == 401
    assert response.json() == {
        "error": {"code": "UNKNOWN_USER", "message": "unknown user: mallory", "details": None}
    }


def test_missing_identity_header_is_401(client):
    response = client.get("/api/v1/_probe/whoami")
    assert response.status_code == 401
    assert response.json()["error"]["code"] == "MISSING_IDENTITY"


def test_forbidden_is_403_with_details(client):
    response = client.get("/api/v1/_probe/forbidden", headers=BOB)
    assert response.status_code == 403
    assert response.json() == {
        "error": {
            "code": "FORBIDDEN",
            "message": "no access to sales.orders",
            "details": {"table": "sales.orders"},
        }
    }


def test_invalid_body_is_422_with_the_unified_error_body(client):
    response = client.post("/api/v1/_probe/echo", json={"text": "x"}, headers=ALICE)
    assert response.status_code == 422
    error = response.json()["error"]
    assert error["code"] == "VALIDATION_ERROR"
    assert error["details"][0]["loc"] == ["body", "count"]


def test_unexpected_error_is_500_and_leaks_nothing(client):
    response = client.get("/api/v1/_probe/boom", headers=ALICE)
    assert response.status_code == 500
    assert response.json() == {
        "error": {"code": "INTERNAL_ERROR", "message": "internal server error", "details": None}
    }


def test_unknown_api_path_is_404_with_the_unified_error_body(client):
    response = client.get("/api/v1/nope", headers=ALICE)
    assert response.status_code == 404
    assert response.json()["error"]["code"] == "NOT_FOUND"


def test_existing_endpoints_keep_their_behaviour(client):
    assert client.get("/api/v1/agents", headers=ALICE).status_code == 200
    assert [a["id"] for a in client.get("/api/v1/agents", headers=ALICE).json()] == ["sales"]
    unknown = client.get("/api/v1/agents", headers={"X-User-Id": "mallory"})
    assert unknown.status_code == 401
    assert unknown.json()["error"]["code"] == "UNKNOWN_USER"
    assert client.get("/api/v1/agents").status_code == 422


# --- the interfaces that existed before the platform (agents, one) ---------------


def test_existing_endpoints_answer_api_errors_without_details(client):
    unknown = client.get("/api/v1/agents", headers={"X-User-Id": "mallory"})
    assert unknown.status_code == 401
    assert unknown.json() == {"error": {"code": "UNKNOWN_USER", "message": "unknown user"}}

    no_agent = client.post(
        "/api/v1/agents/nope/conversations", json={"question": "x"}, headers=ALICE
    )
    assert no_agent.status_code == 404
    assert no_agent.json() == {"error": {"code": "NOT_FOUND", "message": "unknown agent nope"}}


def test_existing_endpoints_leave_validation_and_http_errors_to_the_framework(client):
    missing = client.get("/api/v1/agents")
    assert missing.status_code == 422
    assert "error" not in missing.json()
    assert missing.json()["detail"][0]["loc"] == ["header", "x-user-id"]

    invalid = client.post("/api/v1/one/ask", json={}, headers=ALICE)
    assert invalid.status_code == 422
    assert "error" not in invalid.json()
    assert invalid.json()["detail"][0]["loc"] == ["body", "question"]

    wrong_method = client.post("/api/v1/agents", headers=ALICE)
    assert wrong_method.status_code == 405
    assert wrong_method.json() == {"detail": "Method Not Allowed"}


def test_existing_endpoints_leave_unexpected_errors_to_the_framework(client):
    for path in ("/api/v1/agents/_probe/boom", "/api/v1/one/_probe/boom"):
        response = client.get(path, headers=ALICE)
        assert response.status_code == 500
        assert response.headers["content-type"].startswith("text/plain")
        assert response.text == "Internal Server Error"
        assert "secret" not in response.text


def test_platform_endpoints_keep_the_unified_error_body(client):
    for path in ("/api/v1/agent-definitions", "/api/v1/agent-definitions/sales"):
        unknown = client.get(path, headers={"X-User-Id": "mallory"})
        assert unknown.status_code == 401, path
        assert unknown.json() == {
            "error": {
                "code": "UNKNOWN_USER",
                "message": "unknown user: mallory",
                "details": None,
            }
        }

    wrong_method = client.delete("/api/v1/agent-definitions", headers=ALICE)
    assert wrong_method.status_code == 405
    assert wrong_method.json() == {
        "error": {"code": "METHOD_NOT_ALLOWED", "message": "Method Not Allowed", "details": None}
    }


# --- workspace location and the web frontend ------------------------------------

import dataclasses

from genie.config.settings import load_settings
from genie.runtime.services import Services


def services_with(env, **overrides):
    return Services(
        settings=dataclasses.replace(env.settings, **overrides),
        backend=env.backend,
        catalog=env.catalog,
        policy=env.policy,
    )


def test_workspace_defaults_to_workspace_under_the_project_root(tmp_path, monkeypatch):
    monkeypatch.setenv("MINIMAX_API_KEY", "test-key")
    monkeypatch.delenv("GENIE_WORKSPACE_DIR", raising=False)
    assert load_settings(tmp_path).workspace_dir == tmp_path / "workspace"


def test_workspace_dir_is_configurable_by_environment(tmp_path, monkeypatch):
    monkeypatch.setenv("MINIMAX_API_KEY", "test-key")
    monkeypatch.setenv("GENIE_WORKSPACE_DIR", str(tmp_path / "elsewhere"))
    assert load_settings(tmp_path).workspace_dir == tmp_path / "elsewhere"


def test_app_uses_the_configured_workspace_dir(env, tmp_path):
    services = services_with(env, workspace_dir=tmp_path / "configured")
    app = create_app(services, web_dist=tmp_path / "no-dist", seed=False)
    assert app.state.platform.store.root == tmp_path / "configured"
    assert app.state.platform.revisions.root == tmp_path / "configured"
    assert app.state.platform.audit.root == tmp_path / "configured"
    assert (tmp_path / "configured" / "dashboards").is_dir()


@pytest.fixture
def dist(tmp_path):
    (tmp_path / "dist" / "assets").mkdir(parents=True)
    (tmp_path / "dist" / "index.html").write_text("<!doctype html><title>Genie</title>", encoding="utf-8")
    (tmp_path / "dist" / "assets" / "app.js").write_text("console.log('genie')", encoding="utf-8")
    (tmp_path / "dist" / "favicon.svg").write_text("<svg/>", encoding="utf-8")
    return tmp_path / "dist"


@pytest.fixture
def web(env, dist):
    app = create_app(services_with(env, web_dist=dist), workspace_dir=env.workspace, web_dist=dist, seed=False)
    return TestClient(app, raise_server_exceptions=False)


def test_root_serves_the_built_frontend(web):
    response = web.get("/")
    assert response.status_code == 200
    assert response.headers["content-type"].startswith("text/html")
    assert "<title>Genie</title>" in response.text


def test_client_routes_fall_back_to_the_index(web):
    for path in ("/chat", "/dashboards/abc", "/sql?q=select+1"):
        response = web.get(path)
        assert response.status_code == 200, path
        assert "<title>Genie</title>" in response.text


def test_built_assets_and_root_files_are_served(web):
    assert web.get("/assets/app.js").text == "console.log('genie')"
    assert web.get("/favicon.svg").text == "<svg/>"
    assert web.get("/assets/missing.js").status_code == 404


def test_paths_outside_the_build_are_not_served(web, dist):
    (dist.parent / "secret.txt").write_text("secret", encoding="utf-8")
    for path in ("/../secret.txt", "/%2e%2e/secret.txt", "/assets/../../secret.txt"):
        response = web.get(path)
        assert "secret" not in response.text, path


def test_api_routes_and_errors_are_unchanged_by_the_frontend(web):
    assert [a["id"] for a in web.get("/api/v1/agents", headers=ALICE).json()] == ["sales"]
    unknown = web.get("/api/v1/nope", headers=ALICE)
    assert unknown.status_code == 404
    assert unknown.json()["error"]["code"] == "NOT_FOUND"
    assert web.post("/api/v1/nope", json={}, headers=ALICE).status_code == 404


def test_without_a_build_the_api_still_answers_and_says_why(env):
    no_dist = env.workspace / "no-such-dist"
    app = create_app(services_with(env, web_dist=no_dist), workspace_dir=env.workspace, web_dist=no_dist, seed=False)
    c = TestClient(app)
    response = c.get("/")
    assert response.status_code == 404
    assert response.json()["error"]["code"] == "NOT_FOUND"
    assert "web/dist" in response.json()["error"]["message"]
    assert c.get("/api/v1/agents", headers=ALICE).status_code == 200
