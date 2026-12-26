from __future__ import annotations

import shutil
from dataclasses import replace
from types import SimpleNamespace

import pytest
from fastapi.testclient import TestClient

from genie.actions import ActionContext
from genie.api.app import create_app
from genie.api.common import ApiError
from genie.policy.identity import Actor

ALICE = {"X-User-Id": "alice"}
BOB = {"X-User-Id": "bob"}
CAROL = {"X-User-Id": "carol"}
DAVE = {"X-User-Id": "dave"}


@pytest.fixture
def governance(env, tmp_path):
    """The app over a private copy of the policy file."""
    users_file = tmp_path / "users.yaml"
    shutil.copy("config/users.yaml", users_file)
    services = replace(env.services, settings=replace(env.settings, users_file=users_file))

    def build() -> TestClient:
        return create_app(
            services, workspace_dir=env.workspace, web_dist=env.workspace / "no-dist",
            seed=False,
        )

    app = build()
    with TestClient(app) as client:
        yield SimpleNamespace(
            client=client, platform=app.state.platform, services=services, users_file=users_file, build=build
        )


def read_policy(governance) -> dict:
    """What the page shows: the demo notice and the document."""
    response = governance.client.get("/api/v1/policy", headers=ALICE)
    assert response.status_code == 200
    return response.json()


def save_policy(governance, policy: dict, headers=ALICE):
    return governance.client.put("/api/v1/policy", json=policy, headers=headers)


def regions_of_sample(governance, headers) -> list[str]:
    response = governance.client.get("/api/v1/catalog/tables/sales.customers/sample", headers=headers)
    assert response.status_code == 200, response.text
    return [row["region"] for row in response.json()["rows"]]


def test_the_policy_is_read_as_users_and_groups(governance):
    body = read_policy(governance)
    assert body["demo"] is True
    assert body["notice"]
    policy = body["policy"]
    assert policy["users"] == {
        "alice": {"groups": ["sales_all"]},
        "bob": {"groups": ["sales_east"]},
        "carol": {"groups": ["sales_east", "vip"]},
        "dave": {"groups": ["no_access"]},
    }
    assert policy["groups"]["sales_east"] == {
        "tables": ["sales.orders", "sales.customers", "sales.products"],
        "row_filters": [
            {"table": "sales.customers", "sql": "region = 'east'"},
            {
                "table": "sales.orders",
                "sql": "customer_id IN (SELECT id FROM sales.customers WHERE region = 'east')",
            },
        ],
        "column_masks": [{"table": "sales.customers", "column": "phone", "sql": "'***'"}],
    }
    assert policy["groups"]["no_access"] == {"tables": [], "row_filters": [], "column_masks": []}
    assert governance.client.get("/api/v1/policy").status_code == 401


def test_a_saved_policy_takes_effect_at_once(governance):
    assert set(regions_of_sample(governance, BOB)) == {"east"}
    policy = read_policy(governance)
    policy["policy"]["groups"]["sales_east"]["row_filters"] = [
        {"table": "sales.customers", "sql": "region = 'west'"},
        {"table": "sales.orders", "sql": "customer_id IN (SELECT id FROM sales.customers WHERE region = 'west')"},
    ]

    # what a read returns is what a save accepts
    saved = save_policy(governance, policy)
    assert saved.status_code == 200
    assert saved.json()["policy"]["groups"]["sales_east"]["row_filters"][0]["sql"] == "region = 'west'"
    assert "region = 'west'" in governance.users_file.read_text(encoding="utf-8")

    assert set(regions_of_sample(governance, BOB)) == {"west"}
    assert set(regions_of_sample(governance, ALICE)) == {"east", "west", "north", "south"}
    with TestClient(governance.build()) as restarted:
        sample = restarted.get("/api/v1/catalog/tables/sales.customers/sample", headers=BOB)
        assert {row["region"] for row in sample.json()["rows"]} == {"west"}


def test_users_and_groups_can_be_added_and_removed(governance):
    policy = read_policy(governance)["policy"]
    policy["groups"]["west_only"] = {
        "tables": ["sales.customers"],
        "row_filters": [{"table": "sales.customers", "sql": "region = 'west'"}],
        "column_masks": [],
    }
    policy["users"]["eve"] = {"groups": ["west_only"]}
    assert save_policy(governance, {"policy": policy}).status_code == 200

    eve = {"X-User-Id": "eve"}
    assert set(regions_of_sample(governance, eve)) == {"west"}
    assert governance.client.get("/api/v1/catalog/tables", headers=eve).status_code == 200

    policy["users"].pop("eve")
    policy["groups"].pop("west_only")
    assert save_policy(governance, {"policy": policy}).status_code == 200
    assert governance.client.get("/api/v1/catalog/tables", headers=eve).status_code == 401


@pytest.mark.parametrize(
    ("change", "loc", "mention"),
    [
        (lambda p: p["groups"]["x"].update(tables=["sales.ghosts"]), ["groups", "x", "tables", 0], "sales.ghosts"),
        (lambda p: p["groups"]["x"].update(tables=["hr.*"]), ["groups", "x", "tables", 0], "hr.*"),
        (
            lambda p: p["groups"]["x"].update(row_filters=[{"table": "sales.ghosts", "sql": "1 = 1"}]),
            ["groups", "x", "row_filters", 0, "table"],
            "sales.ghosts",
        ),
        (
            lambda p: p["groups"]["x"].update(row_filters=[{"table": "sales.customers", "sql": "region ="}]),
            ["groups", "x", "row_filters", 0, "sql"],
            "",
        ),
        (
            lambda p: p["groups"]["x"].update(row_filters=[{"table": "sales.customers", "sql": "DROP TABLE sales.customers"}]),
            ["groups", "x", "row_filters", 0, "sql"],
            "",
        ),
        (
            lambda p: p["groups"]["x"].update(
                column_masks=[{"table": "sales.ghosts", "column": "phone", "sql": "'***'"}]
            ),
            ["groups", "x", "column_masks", 0, "table"],
            "sales.ghosts",
        ),
        (
            lambda p: p["groups"]["x"].update(
                column_masks=[{"table": "sales.customers", "column": "email", "sql": "'***'"}]
            ),
            ["groups", "x", "column_masks", 0, "column"],
            "email",
        ),
        (
            lambda p: p["groups"]["x"].update(
                column_masks=[{"table": "sales.customers", "column": "phone", "sql": "DROP TABLE sales.customers"}]
            ),
            ["groups", "x", "column_masks", 0, "sql"],
            "",
        ),
        (lambda p: p["users"].update(eve={"groups": ["vips"]}), ["users", "eve", "groups", 0], "vips"),
        (lambda p: p["users"].update(Eve={"groups": []}), ["users", "Eve"], ""),
        (lambda p: p["users"].update(eve={"groups": "vip"}), ["users", "eve", "groups"], ""),
        (lambda p: p["groups"]["x"].update(bogus=[]), ["groups", "x", "bogus"], "bogus"),
        (lambda p: p.update(extra={}), ["extra"], "extra"),
    ],
)
def test_an_invalid_policy_is_refused_and_changes_nothing(governance, change, loc, mention):
    before = governance.users_file.read_text(encoding="utf-8")
    policy = read_policy(governance)["policy"]
    policy["groups"]["x"] = {"tables": ["sales.customers"], "row_filters": [], "column_masks": []}
    change(policy)

    response = save_policy(governance, {"policy": policy})
    assert response.status_code == 422, response.text
    error = response.json()["error"]
    assert error["code"] == "VALIDATION_ERROR"
    assert loc in [d["loc"] for d in error["details"]]
    assert all(set(d) == {"loc", "message", "type"} for d in error["details"])
    if mention:
        assert any(mention in d["message"] for d in error["details"] if d["loc"] == loc)

    assert governance.users_file.read_text(encoding="utf-8") == before
    assert set(regions_of_sample(governance, BOB)) == {"east"}
    assert "x" not in read_policy(governance)["policy"]["groups"]


def test_a_policy_that_is_not_an_object_is_refused(governance):
    bodies = ([], "policy", {}, {"policy": []}, {"users": []}, {"groups": {"x": "all"}}, {"policy": {}, "x": 1})
    for body in bodies:
        response = governance.client.put("/api/v1/policy", json=body, headers=ALICE)
        assert response.status_code == 422, body
        assert response.json()["error"]["code"] == "VALIDATION_ERROR"


def test_the_effect_preview_shows_filters_and_masks(governance):
    bob = governance.client.get(
        "/api/v1/policy/effect", params={"user_id": "bob", "table": "sales.customers"}, headers=ALICE
    )
    assert bob.status_code == 200
    assert bob.json() == {
        "user_id": "bob",
        "groups": ["sales_east"],
        "table": "sales.customers",
        "allowed": True,
        "row_filter": "(region = 'east')",
        "masked_columns": {"phone": "'***'"},
    }

    carol = governance.client.get(
        "/api/v1/policy/effect", params={"user_id": "carol", "table": "sales.customers"}, headers=ALICE
    ).json()
    assert carol["groups"] == ["sales_east", "vip"]
    assert carol["row_filter"] == "(region = 'east') OR (tier = 'A')"
    assert carol["masked_columns"] == {"phone": "'***'"}

    orders = governance.client.get(
        "/api/v1/policy/effect", params={"user_id": "carol", "table": "sales.orders"}, headers=ALICE
    ).json()
    assert "customer_id IN" in orders["row_filter"]
    assert orders["masked_columns"] == {}

    dave = governance.client.get(
        "/api/v1/policy/effect", params={"user_id": "dave", "table": "sales.customers"}, headers=ALICE
    ).json()
    assert dave["allowed"] is False
    assert dave["row_filter"] is None
    assert dave["masked_columns"] == {}

    unknown_user = governance.client.get(
        "/api/v1/policy/effect", params={"user_id": "eve", "table": "sales.customers"}, headers=ALICE
    )
    assert unknown_user.status_code == 404
    unknown_table = governance.client.get(
        "/api/v1/policy/effect", params={"user_id": "bob", "table": "sales.ghosts"}, headers=ALICE
    )
    assert unknown_table.status_code == 404


def test_saving_the_policy_is_audited(governance):
    policy = read_policy(governance)
    policy["policy"]["groups"]["sales_all"]["tables"] = ["sales.customers"]
    assert save_policy(governance, policy).status_code == 200
    policy["policy"]["groups"]["sales_all"]["tables"] = ["sales.ghosts"]
    assert save_policy(governance, policy).status_code == 422

    failed, succeeded = governance.platform.audit.query()  # newest first
    assert (succeeded["action"], succeeded["result"]) == ("policy.save", "success")
    assert succeeded["actor"] == {"kind": "user", "user_id": "alice"}
    assert succeeded["resource"] == {"type": "policy", "id": None}
    assert (failed["action"], failed["result"]) == ("policy.save", "failure")


def test_adding_a_username_that_already_exists_is_refused_with_409(governance):
    platform = governance.platform
    context = ActionContext(platform=platform, actor=Actor("alice"))
    added = platform.actions.invoke("policy.add_user", {"user_id": "eve", "groups": ["sales_east"]}, context)
    assert added.data["policy"]["users"]["eve"] == {"groups": ["sales_east"]}

    before = governance.users_file.read_text(encoding="utf-8")
    with pytest.raises(ApiError) as excinfo:
        platform.actions.invoke("policy.add_user", {"user_id": "eve", "groups": ["sales_all"]}, context)
    assert excinfo.value.status_code == 409
    assert excinfo.value.code == "USER_EXISTS"
    assert "eve" in excinfo.value.message

    # the user that already exists is left as it was, and the refusal is audited
    assert read_policy(governance)["policy"]["users"]["eve"] == {"groups": ["sales_east"]}
    assert governance.users_file.read_text(encoding="utf-8") == before
    refused, succeeded = platform.audit.query()  # newest first
    assert (refused["action"], refused["result"]) == ("policy.add_user", "failure")
    assert (succeeded["action"], succeeded["result"]) == ("policy.add_user", "success")
