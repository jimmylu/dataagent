from __future__ import annotations

import json
import threading
from datetime import UTC, datetime, timedelta

import pytest

from genie.workspace import InvalidResourceId, ResourceStore, Revisions


def clock():
    """A clock that advances one second per call, so stamps are ordered."""
    start = datetime(2026, 1, 1, tzinfo=UTC)
    step = iter(range(1000))
    return lambda: start + timedelta(seconds=next(step))


def test_directories_are_created_on_init(tmp_path):
    root = tmp_path / "workspace"
    ResourceStore(root)
    for kind in ("dashboards", "queries", "chats", "drafts", "evaluations", "code"):
        assert (root / kind).is_dir()


def test_put_then_get_returns_the_document_with_stamps(tmp_path):
    store = ResourceStore(tmp_path, now=clock())
    store.put("dashboards", "d1", {"title": "销售总览", "widgets": []})
    assert store.get("dashboards", "d1") == {
        "id": "d1",
        "title": "销售总览",
        "widgets": [],
        "created_at": "2026-01-01T00:00:00.000000Z",
        "updated_at": "2026-01-01T00:00:00.000000Z",
    }


def test_get_missing_resource_returns_none(tmp_path):
    assert ResourceStore(tmp_path).get("dashboards", "nope") is None


def test_put_overwrites_content_but_keeps_created_at(tmp_path):
    store = ResourceStore(tmp_path, now=clock())
    store.put("dashboards", "d1", {"title": "v1"})
    store.put("dashboards", "d1", {"title": "v2"})
    doc = store.get("dashboards", "d1")
    assert doc["title"] == "v2"
    assert doc["created_at"] == "2026-01-01T00:00:00.000000Z"
    assert doc["updated_at"] == "2026-01-01T00:00:01.000000Z"


def test_put_ignores_stamps_and_id_in_the_payload(tmp_path):
    store = ResourceStore(tmp_path, now=clock())
    doc = store.put("queries", "q1", {"id": "other", "created_at": "1999", "sql": "SELECT 1"})
    assert doc["id"] == "q1"
    assert doc["created_at"] == "2026-01-01T00:00:00.000000Z"


def test_list_returns_documents_newest_first(tmp_path):
    store = ResourceStore(tmp_path, now=clock())
    store.put("dashboards", "d1", {"title": "first"})
    store.put("dashboards", "d2", {"title": "second"})
    store.put("queries", "q1", {"sql": "SELECT 1"})
    assert [d["id"] for d in store.list("dashboards")] == ["d2", "d1"]
    assert store.list("queries")[0]["sql"] == "SELECT 1"


def test_list_of_unknown_kind_is_empty(tmp_path):
    assert ResourceStore(tmp_path).list("dashboards") == []


def test_delete_removes_the_resource_and_reports_whether_it_existed(tmp_path):
    store = ResourceStore(tmp_path)
    store.put("dashboards", "d1", {"title": "x"})
    assert store.delete("dashboards", "d1") is True
    assert store.get("dashboards", "d1") is None
    assert store.delete("dashboards", "d1") is False


def test_kinds_are_isolated(tmp_path):
    store = ResourceStore(tmp_path)
    store.put("dashboards", "same", {"kind": "dashboard"})
    store.put("queries", "same", {"kind": "query"})
    assert store.get("dashboards", "same")["kind"] == "dashboard"
    assert store.get("queries", "same")["kind"] == "query"


@pytest.mark.parametrize(
    "kind,id",
    [
        ("../outside", "d1"),
        ("dashboards", "../outside"),
        ("dashboards", "sub/dir"),
        ("dashboards", "/etc/passwd"),
        ("dashboards", ""),
        ("dashboards", "Upper"),
        ("dashboards", "with space"),
        ("dashboards", "a" * 65),
    ],
)
def test_rejects_identifiers_that_could_escape_the_directory(tmp_path, kind, id):
    store = ResourceStore(tmp_path)
    with pytest.raises(InvalidResourceId):
        store.put(kind, id, {"title": "x"})
    with pytest.raises(InvalidResourceId):
        store.get(kind, id)
    with pytest.raises(InvalidResourceId):
        store.delete(kind, id)
    assert not (tmp_path.parent / "outside.json").exists()


def test_put_rejects_payloads_that_are_not_json_objects(tmp_path):
    store = ResourceStore(tmp_path)
    with pytest.raises(TypeError):
        store.put("dashboards", "d1", ["not", "an", "object"])  # type: ignore[arg-type]


def test_failed_write_leaves_the_previous_file_intact(tmp_path):
    store = ResourceStore(tmp_path)
    store.put("dashboards", "d1", {"title": "good"})
    with pytest.raises(TypeError):
        store.put("dashboards", "d1", {"title": object()})
    assert store.get("dashboards", "d1")["title"] == "good"
    assert [p.name for p in (tmp_path / "dashboards").iterdir()] == ["d1.json"]


def test_concurrent_writes_leave_one_complete_document(tmp_path):
    store = ResourceStore(tmp_path)
    writers = 24
    barrier = threading.Barrier(writers)
    errors: list[BaseException] = []

    def write(i: int) -> None:
        try:
            barrier.wait()
            store.put("dashboards", "d1", {"writer": i, "blob": "x" * 20000})
        except BaseException as exc:  # noqa: BLE001 - reported to the main thread
            errors.append(exc)

    threads = [threading.Thread(target=write, args=(i,)) for i in range(writers)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()

    assert errors == []
    doc = store.get("dashboards", "d1")
    assert doc is not None
    assert doc["writer"] in range(writers)
    assert len(doc["blob"]) == 20000
    assert [p.name for p in (tmp_path / "dashboards").iterdir()] == ["d1.json"]


def test_readers_never_observe_a_partial_file(tmp_path):
    store = ResourceStore(tmp_path)
    store.put("dashboards", "d1", {"blob": "seed"})
    stop = threading.Event()
    failures: list[BaseException] = []
    reads = {"count": 0}

    def read() -> None:
        while not stop.is_set():
            try:
                raw = (tmp_path / "dashboards" / "d1.json").read_text(encoding="utf-8")
                json.loads(raw)
                reads["count"] += 1
            except BaseException as exc:  # noqa: BLE001 - reported to the main thread
                failures.append(exc)
                stop.set()

    reader = threading.Thread(target=read)
    reader.start()
    try:
        for i in range(200):
            store.put("dashboards", "d1", {"blob": str(i) * 5000})
    finally:
        stop.set()
        reader.join()

    assert failures == []
    assert reads["count"] > 0


def test_unknown_kind_is_rejected(tmp_path):
    store = ResourceStore(tmp_path)
    with pytest.raises(InvalidResourceId):
        store.list("not-a-kind")


# --- revisions -------------------------------------------------------------


def test_snapshot_records_the_previous_version(tmp_path):
    rev = Revisions(tmp_path, now=clock())
    doc = {"id": "d1", "title": "v1", "widgets": []}
    rev.snapshot("dashboards", "d1", doc, actor="alice")
    assert rev.list("dashboards", "d1") == [
        {
            "seq": 1,
            "ts": "2026-01-01T00:00:00.000000Z",
            "actor": "alice",
            "tag": None,
            "data": doc,
        }
    ]


def test_snapshot_does_not_alias_the_caller_dict(tmp_path):
    rev = Revisions(tmp_path)
    doc = {"title": "v1", "widgets": [{"id": "w1"}]}
    rev.snapshot("dashboards", "d1", doc, actor="alice")
    doc["widgets"].append({"id": "w2"})
    assert rev.list("dashboards", "d1")[0]["data"]["widgets"] == [{"id": "w1"}]


def test_list_returns_revisions_newest_first(tmp_path):
    rev = Revisions(tmp_path)
    for i in range(1, 4):
        rev.snapshot("dashboards", "d1", {"title": f"v{i}"}, actor="alice")
    assert [r["seq"] for r in rev.list("dashboards", "d1")] == [3, 2, 1]
    assert rev.list("dashboards", "d1")[0]["data"]["title"] == "v3"


def test_only_the_most_recent_revisions_are_kept(tmp_path):
    rev = Revisions(tmp_path, keep=3)
    for i in range(1, 6):
        rev.snapshot("dashboards", "d1", {"title": f"v{i}"}, actor="alice")
    assert [r["seq"] for r in rev.list("dashboards", "d1")] == [5, 4, 3]


def test_keep_must_be_positive(tmp_path):
    with pytest.raises(ValueError):
        Revisions(tmp_path, keep=0)


def test_pop_returns_the_latest_revision_and_removes_it(tmp_path):
    rev = Revisions(tmp_path)
    rev.snapshot("dashboards", "d1", {"title": "v1"}, actor="alice")
    rev.snapshot("dashboards", "d1", {"title": "v2"}, actor="genie-code")
    popped = rev.pop("dashboards", "d1")
    assert popped["data"] == {"title": "v2"}
    assert popped["actor"] == "genie-code"
    assert [r["seq"] for r in rev.list("dashboards", "d1")] == [1]


def test_pop_without_revisions_returns_none(tmp_path):
    assert Revisions(tmp_path).pop("dashboards", "d1") is None


def test_sequence_continues_after_pruning(tmp_path):
    rev = Revisions(tmp_path, keep=2)
    for i in range(1, 4):
        rev.snapshot("dashboards", "d1", {"title": f"v{i}"}, actor="alice")
    rev.pop("dashboards", "d1")
    rev.snapshot("dashboards", "d1", {"title": "v4"}, actor="alice")
    assert [r["seq"] for r in rev.list("dashboards", "d1")] == [4, 2]


def test_undo_restores_the_previous_version(tmp_path):
    store = ResourceStore(tmp_path, now=clock())
    rev = Revisions(tmp_path, now=clock())
    v1 = store.put("dashboards", "d1", {"title": "v1"})
    rev.snapshot("dashboards", "d1", v1, actor="alice")
    store.put("dashboards", "d1", {"title": "v2"})

    previous = rev.pop("dashboards", "d1")
    store.put("dashboards", "d1", previous["data"])

    doc = store.get("dashboards", "d1")
    assert doc["title"] == "v1"
    assert doc["created_at"] == v1["created_at"]
    assert rev.pop("dashboards", "d1") is None


def test_revisions_survive_a_new_instance(tmp_path):
    Revisions(tmp_path).snapshot("dashboards", "d1", {"title": "v1"}, actor="alice")
    assert len(Revisions(tmp_path).list("dashboards", "d1")) == 1


def test_revisions_are_isolated_per_resource(tmp_path):
    rev = Revisions(tmp_path)
    rev.snapshot("dashboards", "d1", {"title": "d1"}, actor="alice")
    rev.snapshot("dashboards", "d2", {"title": "d2"}, actor="alice")
    rev.snapshot("queries", "d1", {"title": "q"}, actor="alice")
    assert rev.pop("dashboards", "d1")["data"]["title"] == "d1"
    assert rev.pop("dashboards", "d2")["data"]["title"] == "d2"
    assert rev.pop("queries", "d1")["data"]["title"] == "q"


def test_revisions_reject_identifiers_that_could_escape_the_directory(tmp_path):
    rev = Revisions(tmp_path)
    with pytest.raises(InvalidResourceId):
        rev.snapshot("dashboards", "../outside", {"title": "x"}, actor="alice")
    with pytest.raises(InvalidResourceId):
        rev.list("../..", "d1")
    with pytest.raises(InvalidResourceId):
        rev.pop("dashboards", "a/b")


def test_concurrent_snapshots_get_distinct_sequence_numbers(tmp_path):
    rev = Revisions(tmp_path, keep=100)
    writers = 20
    barrier = threading.Barrier(writers)
    errors: list[BaseException] = []

    def snap(i: int) -> None:
        try:
            barrier.wait()
            rev.snapshot("dashboards", "d1", {"writer": i}, actor="alice")
        except BaseException as exc:  # noqa: BLE001 - reported to the main thread
            errors.append(exc)

    threads = [threading.Thread(target=snap, args=(i,)) for i in range(writers)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()

    assert errors == []
    revisions = rev.list("dashboards", "d1")
    assert sorted(r["seq"] for r in revisions) == list(range(1, writers + 1))
    assert sorted(r["data"]["writer"] for r in revisions) == list(range(writers))


# --- tagged revisions and restore ----------------------------------------------


def test_snapshot_records_its_tag(tmp_path):
    rev = Revisions(tmp_path)
    record = rev.snapshot("dashboards", "d1", {"title": "v1"}, actor="alice", tag="step-1")
    assert record["tag"] == "step-1"
    assert rev.list("dashboards", "d1")[0]["tag"] == "step-1"


def test_snapshot_of_an_absent_resource_is_recorded_as_none(tmp_path):
    rev = Revisions(tmp_path)
    rev.snapshot("dashboards", "d1", None, actor="alice", tag="s1")
    assert rev.list("dashboards", "d1")[0]["data"] is None


def test_restore_brings_back_the_version_a_change_replaced(tmp_path):
    store = ResourceStore(tmp_path)
    rev = Revisions(tmp_path)
    store.put("dashboards", "d1", {"title": "v1"})
    rev.snapshot("dashboards", "d1", store.get("dashboards", "d1"), actor="alice", tag="s1")
    store.put("dashboards", "d1", {"title": "v2"})

    assert rev.restore("dashboards", "d1", "s1", store) is True
    assert store.get("dashboards", "d1")["title"] == "v1"
    assert rev.list("dashboards", "d1") == []


def test_restore_of_a_creation_deletes_the_resource(tmp_path):
    store = ResourceStore(tmp_path)
    rev = Revisions(tmp_path)
    rev.snapshot("dashboards", "d1", None, actor="alice", tag="s1")
    store.put("dashboards", "d1", {"title": "new"})

    assert rev.restore("dashboards", "d1", "s1", store) is True
    assert store.get("dashboards", "d1") is None


def test_restore_of_a_deletion_brings_the_resource_back(tmp_path):
    store = ResourceStore(tmp_path)
    rev = Revisions(tmp_path)
    store.put("dashboards", "d1", {"title": "v1"})
    rev.snapshot("dashboards", "d1", store.get("dashboards", "d1"), actor="alice", tag="s1")
    store.delete("dashboards", "d1")

    assert rev.restore("dashboards", "d1", "s1", store) is True
    assert store.get("dashboards", "d1")["title"] == "v1"


def test_restore_without_a_matching_tag_changes_nothing(tmp_path):
    store = ResourceStore(tmp_path)
    rev = Revisions(tmp_path)
    store.put("dashboards", "d1", {"title": "v1"})
    rev.snapshot("dashboards", "d1", store.get("dashboards", "d1"), actor="alice", tag="s1")
    store.put("dashboards", "d1", {"title": "v2"})

    assert rev.restore("dashboards", "d1", "other", store) is False
    assert rev.restore("dashboards", "missing", "s1", store) is False
    assert store.get("dashboards", "d1")["title"] == "v2"
    assert len(rev.list("dashboards", "d1")) == 1


def test_restoring_a_change_that_is_not_the_latest_revision_is_refused(tmp_path):
    store = ResourceStore(tmp_path)
    rev = Revisions(tmp_path)
    store.put("dashboards", "d1", {"title": "v0"})
    rev.snapshot("dashboards", "d1", store.get("dashboards", "d1"), actor="alice", tag="s1")
    store.put("dashboards", "d1", {"title": "v1"})
    rev.snapshot("dashboards", "d1", store.get("dashboards", "d1"), actor="alice", tag="s2")
    store.put("dashboards", "d1", {"title": "v2"})

    assert rev.restorable("dashboards", "d1", "s1") is False
    assert rev.restore("dashboards", "d1", "s1", store) is False
    assert store.get("dashboards", "d1")["title"] == "v2"
    assert [record["tag"] for record in rev.list("dashboards", "d1")] == ["s2", "s1"]

    # Only the latest change can be undone, and undoing it makes the one before it the latest.
    assert rev.restorable("dashboards", "d1", "s2") is True
    assert rev.restore("dashboards", "d1", "s2", store) is True
    assert store.get("dashboards", "d1")["title"] == "v1"
    assert rev.restore("dashboards", "d1", "s1", store) is True
    assert store.get("dashboards", "d1")["title"] == "v0"
    assert rev.list("dashboards", "d1") == []


def test_restorable_reports_whether_a_change_can_still_be_undone(tmp_path):
    rev = Revisions(tmp_path)
    assert rev.restorable("dashboards", "missing", "s1") is False
    rev.snapshot("dashboards", "d1", {"title": "v1"}, actor="alice", tag="s1")
    assert rev.restorable("dashboards", "d1", "s1") is True
    assert rev.restorable("dashboards", "d1", "other") is False
