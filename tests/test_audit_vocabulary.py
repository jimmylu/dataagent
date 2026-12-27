"""校验审计词表与错误码映射（只读校验，不改产品代码）。

被校验的文件：
- ``config/audit/event-vocabulary.json``：受控词表（outcome / error_class / event_type / invariants）。
- ``config/audit/code-mapping.md``：现有错误码 → ``(outcome, error_class)`` 的映射表。

校验项：
1. 词表里所有键与值都不含 ``forbidden_substrings``（大小写不敏感）。
2. ``invariants`` 引用的 outcome / error_class / event_type 分类都存在，且 INV-01—INV-15 齐全；
   INV-11 / INV-12 / INV-14 / INV-15 另有结构断言。
3. ``code-mapping.md`` 的映射表里出现的每个 ``error_class``（与 ``error_code``）都在词表里。
4. 映射表里每条 ``(outcome, error_class)`` 组合满足 invariants 1—6。
5. INV-11：``not_found`` 只出现在 ``rejected`` + ``state``；INV-12：``unclassified`` 只出现在
   「无码错误面」，每行带 ``error_code_raw`` 原文或 ``summary_ref`` 引用，``outcome`` 属于 INV-06 的
   ``allowed_outcomes``；INV-14：``lossy_code`` 只出现在「有码但原因被折叠或丢弃」，``plan_not_licensed``
   只出现在「Reason 词表」与 ``READ_BLOCKED`` 行，且 ``policy_blocked`` / ``read_blocked`` 不再被映射。
6. 附带：每条映射带 ``文件:行号``；「建议后端拆码」里的码不会同时被无条件映射；源码里出现的码都在文档里。
7. P7：§4.7 的 ``CONFLICT`` 行只允许 ``(rejected, state)`` + ``conflict`` / ``invalid_state``；
   同一表达式混装的 ``CONFLICT`` 发出点只在「有码但原因被折叠或丢弃」里。

只依赖标准库。仓库的 ``tests/conftest.py`` 会导入产品代码，所以在没有项目环境时用
``python3 tests/test_audit_vocabulary.py`` 直接跑（文件末尾有等价入口）。
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
VOCABULARY = ROOT / "config" / "audit" / "event-vocabulary.json"
MAPPING = ROOT / "config" / "audit" / "code-mapping.md"
SECTION_6_HEADING = "## 6."
NOCODE_HEADING = "### 6.1 无码错误面"
PENDING_SPLIT_HEADING = "### 6.2 建议后端拆码"
LOSSY_HEADING = "### 4.2 有码但原因被折叠或丢弃"
CONFLICT_HEADING = "### 4.7 CONFLICT 按发出点"
REASON_HEADING = "### 4.3 Reason 词表（编译器）"
REASON_VARIANTS = 14
EMPTY = {"", "—"}

# INV-01—INV-04 的语义（测试自己也要核对一遍，免得词表被改坏后测试跟着通过）。
EXPECTED_OUTCOME_CLASS = {
    "denied": {"authz"},
    "unauthenticated": {"authn"},
    "rejected": {"validation", "state"},
    "failed": {"execution"},
    "timeout": {"execution"},
    "cancelled": {"execution"},
}
EXPECTED_INVARIANT_IDS = [f"INV-{number:02d}" for number in range(1, 16)]


def _load_vocabulary() -> dict[str, Any]:
    return json.loads(VOCABULARY.read_text(encoding="utf-8"))


def _invariant(vocabulary: dict[str, Any], invariant_id: str) -> dict[str, Any]:
    for invariant in vocabulary["invariants"]:
        if invariant["id"] == invariant_id:
            return invariant
    raise AssertionError(f"词表里没有 {invariant_id}")


def _classes(value: Any) -> set[str]:
    """``error_class`` 字段可以是单个分类，也可以是分类数组。"""
    return set(value) if isinstance(value, list) else {value}


def _walk_strings(node: Any, path: str = "") -> list[tuple[str, str]]:
    """Every (path, string) in the document, keys included."""
    found: list[tuple[str, str]] = []
    if isinstance(node, dict):
        for key, value in node.items():
            found.append((f"{path}.{key}", key))
            found.extend(_walk_strings(value, f"{path}.{key}"))
    elif isinstance(node, list):
        for index, value in enumerate(node):
            found.extend(_walk_strings(value, f"{path}[{index}]"))
    elif isinstance(node, str):
        found.append((path, node))
    return found


def _cells(line: str) -> list[str]:
    return [cell.strip() for cell in line.strip().strip("|").split("|")]


def _tables(text: str) -> list[tuple[list[str], list[list[str]]]]:
    """Markdown tables as (header cells, data rows)."""
    tables: list[tuple[list[str], list[list[str]]]] = []
    lines = text.splitlines()
    index = 0
    while index < len(lines):
        line = lines[index]
        following = lines[index + 1].strip() if index + 1 < len(lines) else ""
        if line.startswith("|") and re.fullmatch(r"\|[\s:|-]+\|", following):
            header = _cells(line)
            rows: list[list[str]] = []
            cursor = index + 2
            while cursor < len(lines) and lines[cursor].startswith("|"):
                rows.append(_cells(lines[cursor]))
                cursor += 1
            tables.append((header, rows))
            index = cursor
            continue
        index += 1
    return tables


def _section(text: str, heading: str) -> str:
    """The body of one heading, up to the next heading of the same or a higher level."""
    assert text.count(heading) == 1, f"code-mapping.md 里应当恰有一个「{heading}」小节"
    level = len(heading) - len(heading.lstrip("#"))
    rest = text.split(heading, 1)[1]
    end = len(rest)
    for match in re.finditer(r"^(#{1,6}) .*$", rest, re.MULTILINE):
        if len(match.group(1)) <= level:
            end = match.start()
            break
    return rest[:end]


def _mapping_rows() -> list[list[str]]:
    text = MAPPING.read_text(encoding="utf-8")
    heading = re.search(r"^## 6\. .*$", text, re.MULTILINE)
    assert heading, f"code-mapping.md 里应当有一个「{SECTION_6_HEADING}」小节"
    mapped = text[: heading.start()]
    rows: list[list[str]] = []
    for header, data in _tables(mapped):
        if len(header) >= 5 and header[2] == "outcome" and header[3] == "error_class":
            rows.extend(row for row in data if len(row) >= 5)
    return rows


def _nocode_rows() -> list[list[str]]:
    text = MAPPING.read_text(encoding="utf-8")
    rows: list[list[str]] = []
    for header, data in _tables(_section(text, NOCODE_HEADING)):
        if len(header) >= 5 and header[2] == "outcome" and header[3] == "error_class":
            rows.extend(row for row in data if len(row) >= 5)
    return rows


def _section_rows(heading: str) -> list[list[str]]:
    """Rows of every ``(现有码, 位置, outcome, error_class, error_code, …)`` table under one heading."""
    text = MAPPING.read_text(encoding="utf-8")
    rows: list[list[str]] = []
    for header, data in _tables(_section(text, heading)):
        if len(header) >= 5 and header[2] == "outcome" and header[3] == "error_class":
            rows.extend(row for row in data if len(row) >= 5)
    return rows


def _pending_split_rows() -> list[list[str]]:
    text = MAPPING.read_text(encoding="utf-8")
    rows: list[list[str]] = []
    for _header, data in _tables(_section(text, PENDING_SPLIT_HEADING)):
        rows.extend(row for row in data if len(row) >= 4)
    return rows


def _code(cell: str) -> str:
    """The first backticked identifier in a cell (``码``（补充说明）→ ``码``)."""
    match = re.search(r"`([^`]+)`", cell)
    if match:
        return match.group(1)
    return cell.strip().split(" ")[0]


def test_vocabulary_has_no_forbidden_substrings() -> None:
    vocabulary = _load_vocabulary()
    forbidden = [item.lower() for item in vocabulary["forbidden_substrings"]]
    assert forbidden, "forbidden_substrings 不能为空"
    offenders = [
        (path, value, needle)
        for path, value in _walk_strings(vocabulary)
        if not path.startswith(".forbidden_substrings")
        for needle in forbidden
        if needle in value.lower()
    ]
    assert not offenders, f"词表里出现禁用子串：{offenders}"


def test_invariant_references_exist() -> None:
    vocabulary = _load_vocabulary()
    outcomes = set(vocabulary["outcome"])
    classes = set(vocabulary["error_class"])
    categories = set(vocabulary["event_type"])
    invariants = vocabulary["invariants"]
    ids = [invariant["id"] for invariant in invariants]
    assert ids == EXPECTED_INVARIANT_IDS, f"invariants 应为 {EXPECTED_INVARIANT_IDS}，实际 {ids}"

    for invariant in invariants:
        where = invariant["id"]
        assert invariant["statement"].strip(), f"{where} 缺可读语句"
        kind = invariant["kind"]
        if kind == "outcome_iff_error_class":
            assert set(invariant["outcomes"]) <= outcomes, f"{where} 引用了不存在的 outcome"
            assert _classes(invariant["error_class"]) <= classes, f"{where} 引用了不存在的 error_class"
        elif kind == "success_implies_empty":
            assert invariant["outcome"] in outcomes, f"{where} 引用了不存在的 outcome"
            assert invariant["fields"], f"{where} 没有指明字段"
        elif kind == "error_class_never_success":
            assert invariant["error_class"] in classes, f"{where} 引用了不存在的 error_class"
            assert invariant["counter"], f"{where} 没有指明计数器"
        elif kind == "lossy_code_only_in_lossy_list":
            assert invariant["error_class"] in classes, f"{where} 引用了不存在的 error_class"
            assert invariant["error_code"] in vocabulary["error_class"][invariant["error_class"]], (
                f"{where} 的 error_code 不在词表的 {invariant['error_class']} 里"
            )
            assert invariant["counter"], f"{where} 没有指明计数器"
        elif kind == "authz_only_subject_authorization":
            assert invariant["error_class"] in classes, f"{where} 引用了不存在的 error_class"
            assert "counter" not in invariant, f"{where} 不应带 counter"
        elif kind == "implies_field_equals":
            when = invariant["when"]
            if "event_category" in when:
                assert when["event_category"] in categories, f"{where} 引用了不存在的分类"
            assert "field" in when and ("prefix" in when or "equals" in when), f"{where} 的 when 不完整"
            assert "field" in invariant["then"], f"{where} 没有指明被约束的字段"
        elif kind == "implies_fields_equal":
            assert invariant["when"].get("field"), f"{where} 的 when 没有指明字段"
            assert invariant["then"] and all(
                isinstance(key, str) and key and isinstance(value, str) and value
                for key, value in invariant["then"].items()
            ), f"{where} 的 then 应为 字段 → 取值 的非空映射"
        else:
            for key in ("left", "right"):
                if key in invariant:
                    assert isinstance(invariant[key], str) and invariant[key], f"{where}.{key} 为空"

    # INV-01—INV-04 的语义要真的落在词表里，而不是只在测试里假设。
    declared = {
        outcome: _classes(invariant["error_class"])
        for invariant in invariants
        if invariant["kind"] == "outcome_iff_error_class"
        for outcome in invariant["outcomes"]
    }
    assert declared == EXPECTED_OUTCOME_CLASS, f"INV-01—INV-04 语义不符：{declared}"
    assert any(
        invariant["kind"] == "success_implies_empty" and invariant["outcome"] == "success"
        for invariant in invariants
    ), "缺 INV-05（success ⇒ error_class 为空）"
    assert any(
        invariant["kind"] == "error_class_never_success"
        and invariant["error_class"] == "unclassified"
        for invariant in invariants
    ), "缺 INV-06（unclassified ⇒ outcome != success）"

    inv09 = _invariant(vocabulary, "INV-09")
    assert "event_category" not in inv09["when"], "INV-09 不应再限定事件类别"
    assert inv09["when"]["prefix"] == "platform_" and inv09["then"]["equals"] is False, "INV-09 语义不符"
    inv13 = _invariant(vocabulary, "INV-13")
    assert inv13["kind"] == "implies_fields_equal", "INV-13 的 kind 不对"
    assert inv13["when"] == {"field": "authoritative", "equals": True}, "INV-13 的 when 不对"
    assert inv13["then"] == {"metric_source": "backend_published_model", "version_source": "backend"}, (
        "INV-13 的 then 不对"
    )


def test_invariant_11_is_structurally_valid() -> None:
    vocabulary = _load_vocabulary()
    invariant = _invariant(vocabulary, "INV-11")
    assert invariant["kind"] == "not_found_requires_absence", "INV-11 的 kind 不对"
    assert invariant["outcome"] == "rejected", "INV-11 应约束 outcome = rejected"
    assert invariant["error_class"] == "state", "INV-11 应约束 error_class = state"
    assert invariant["error_code"] in vocabulary["error_class"]["state"], "INV-11 的 error_code 不在 state 组里"
    ownership = invariant["ownership_failure"]
    assert ownership["outcome"] == "denied", "归属校验失败应记 denied"
    assert ownership["error_class"] == "authz", "归属校验失败应记 authz"
    assert ownership["even_if_response_status"] == 404, "INV-11 应写明对外响应仍可能是 404"
    # 映射表里 not_found 只能出现在 (rejected, state)。
    for row in _mapping_rows():
        code, location, outcome, error_class, error_code = row[:5]
        if error_code == "not_found":
            assert (outcome, error_class) == ("rejected", "state"), (
                f"INV-11 被违反：{code} @ {location} → ({outcome}, {error_class})"
            )


def test_invariant_12_is_structurally_valid() -> None:
    vocabulary = _load_vocabulary()
    invariant = _invariant(vocabulary, "INV-12")
    assert invariant["kind"] == "unclassified_only_in_nocode_list", "INV-12 的 kind 不对"
    assert invariant["error_class"] == "unclassified", "INV-12 应约束 error_class = unclassified"
    allowed_in = invariant["allowed_in"]
    assert allowed_in.endswith("code-mapping.md#无码错误面"), f"INV-12 的 allowed_in 不对：{allowed_in}"
    text = MAPPING.read_text(encoding="utf-8")
    assert NOCODE_HEADING in text, f"code-mapping.md 里没有「{NOCODE_HEADING}」小节"
    requires = invariant["requires"]
    assert requires and all(isinstance(item, str) and item for item in requires), "INV-12 的 requires 为空"
    # unclassified 不允许出现在映射表里。
    offenders = [f"{row[0]} @ {row[1]}" for row in _mapping_rows() if row[3] == "unclassified"]
    assert not offenders, f"INV-12 被违反：unclassified 出现在映射表里：{offenders}"
    # 「无码错误面」每行都必须是 unclassified，带位置、引用与补码要求。
    rows = _nocode_rows()
    assert rows, "「无码错误面」没有解析到表"
    pattern = re.compile(r"^[\w./-]+:\d+")
    allowed = _invariant(vocabulary, "INV-06")["allowed_outcomes"]
    assert allowed and "success" not in allowed, "INV-06 的 allowed_outcomes 不能含 success"
    for row in rows:
        surface, location, outcome, error_class = row[:4]
        reference, requirement = row[4], row[5] if len(row) > 5 else ""
        assert pattern.match(location), f"「{surface}」的位置 {location!r} 不是 文件:行号"
        outcomes = [item.strip() for item in outcome.split("/") if item.strip()]
        assert outcomes, f"「{surface}」的 outcome 不能为空（按来源填，见 §1 规则 3）"
        assert set(outcomes) <= set(allowed), (
            f"INV-06 被违反：「{surface}」的 outcome {outcome!r} 不在 allowed_outcomes {allowed} 里"
        )
        assert error_class == "unclassified", f"「{surface}」的 error_class 应为 unclassified"
        assert any(item in reference for item in requires), (
            f"「{surface}」缺 error_code 原文或 summary 引用：{reference!r}"
        )
        assert "必须补码" in requirement, f"「{surface}」缺「必须补码」要求"


def test_invariant_14_is_structurally_valid() -> None:
    vocabulary = _load_vocabulary()
    invariant = _invariant(vocabulary, "INV-14")
    assert invariant["kind"] == "lossy_code_only_in_lossy_list", "INV-14 的 kind 不对"
    assert invariant["error_class"] == "validation", "INV-14 应约束 error_class = validation"
    assert invariant["error_code"] == "lossy_code", "INV-14 应约束 error_code = lossy_code"
    assert invariant["error_code"] in vocabulary["error_class"]["validation"], "lossy_code 不在 validation 组里"
    allowed_in = invariant["allowed_in"]
    assert allowed_in.endswith("code-mapping.md#有码但原因被折叠或丢弃"), f"INV-14 的 allowed_in 不对：{allowed_in}"
    text = MAPPING.read_text(encoding="utf-8")
    assert LOSSY_HEADING in text, f"code-mapping.md 里没有「{LOSSY_HEADING}」小节"
    requires = invariant["requires"]
    assert requires and all(isinstance(item, str) and item for item in requires), "INV-14 的 requires 为空"
    assert invariant["counter"] == "events_lossy_code_total", "INV-14 的计数器不对"
    assert invariant["must_be_zero_after"], "INV-14 没有写明清零条件"

    location = re.compile(r"^[\w./-]+:\d+")
    lossy_rows = _section_rows(LOSSY_HEADING)
    assert lossy_rows, "「有码但原因被折叠或丢弃」没有解析到表"
    for row in lossy_rows:
        code, where, outcome, error_class, error_code = row[:5]
        assert re.search(r"`[^`]+`", code), f"lossy 清单每行必须带 error_code 原文：{code!r}"
        assert (outcome, error_class, error_code) == ("rejected", "validation", "lossy_code"), (
            f"lossy 清单行的映射不对：{code} @ {where} → ({outcome}, {error_class}, {error_code})"
        )
        assert location.match(where), f"{code} 的位置 {where!r} 不是 文件:行号"

    # lossy_code 不允许出现在清单以外。
    allowed = {(row[0], row[1]) for row in lossy_rows}
    offenders = [
        f"{row[0]} @ {row[1]}"
        for row in _mapping_rows()
        if row[4] == "lossy_code" and (row[0], row[1]) not in allowed
    ]
    assert not offenders, f"INV-14 被违反：lossy_code 出现在清单以外：{offenders}"


def test_plan_not_licensed_only_in_allowed_positions() -> None:
    vocabulary = _load_vocabulary()
    assert "plan_not_licensed" in vocabulary["error_class"]["validation"], "plan_not_licensed 不在 validation 组里"
    location = re.compile(r"^crates/metric-compiler/src/backend/mod\.rs:\d+$")
    reason_rows = _section_rows(REASON_HEADING)
    assert len(reason_rows) == REASON_VARIANTS, f"Reason 词表应逐个映射 {REASON_VARIANTS} 个变体，实际 {len(reason_rows)} 行"
    for row in reason_rows:
        variant, where, outcome, error_class, error_code = row[:5]
        note = row[5] if len(row) > 5 else ""
        assert (outcome, error_class) == ("rejected", "validation"), (
            f"Reason {variant} 应为 (rejected, validation)，实际 ({outcome}, {error_class})"
        )
        assert error_code in {"plan_not_licensed", "semantic_invalid"}, f"Reason {variant} 的 error_code 不对：{error_code}"
        assert location.match(where), f"Reason {variant} 的位置 {where!r} 应指向 backend/mod.rs 的变体定义行"
        assert "语义待 Rust 后端确认" in note, f"Reason {variant} 没有标「语义待 Rust 后端确认」"
    licensed = {row[0] for row in reason_rows if row[4] == "plan_not_licensed"}
    assert licensed == {"`PolicyBlocked`", "`ReadBlocked`"}, f"plan_not_licensed 的变体不对：{licensed}"

    allowed = {(row[0], row[1]) for row in reason_rows} | {("`READ_BLOCKED`", "crates/metric-doris/src/text.rs:23")}
    offenders = [
        f"{row[0]} @ {row[1]}"
        for row in _mapping_rows()
        if row[4] == "plan_not_licensed" and (row[0], row[1]) not in allowed
    ]
    assert not offenders, f"plan_not_licensed 出现在允许的位置以外：{offenders}"

    # 撤掉的 authz 映射：POLICY_BLOCKED 不再是 authz，read_blocked / policy_blocked 不再被任何行使用。
    stale = [f"{row[0]} @ {row[1]} → {row[4]}" for row in _mapping_rows() if row[4] in {"policy_blocked", "read_blocked"}]
    assert not stale, f"policy_blocked / read_blocked 仍被映射：{stale}"
    authz_policy = [f"{row[0]} @ {row[1]}" for row in _mapping_rows() if _code(row[0]) == "POLICY_BLOCKED" and row[3] == "authz"]
    assert not authz_policy, f"POLICY_BLOCKED 仍带 authz 映射：{authz_policy}"


def test_invariant_15_is_structurally_valid() -> None:
    vocabulary = _load_vocabulary()
    invariant = _invariant(vocabulary, "INV-15")
    assert invariant["kind"] == "authz_only_subject_authorization", "INV-15 的 kind 不对"
    assert invariant["error_class"] == "authz", "INV-15 应约束 error_class = authz"
    assert invariant["statement"].strip(), "INV-15 缺可读语句"
    assert "counter" not in invariant, "INV-15 不应带 counter"
    assert set(invariant) == {"id", "statement", "kind", "error_class"}, f"INV-15 的字段不对：{sorted(invariant)}"


def test_section_47_splits_conflict_and_invalid_state() -> None:
    """P7：前置状态记 invalid_state，并发 / 重放 / 插入冲突记 conflict，混装的发出点在 §4.2。"""
    vocabulary = _load_vocabulary()
    state_codes = set(vocabulary["error_class"]["state"])
    rows = _section_rows(CONFLICT_HEADING)
    assert rows, f"code-mapping.md 里没有「{CONFLICT_HEADING}」的表"
    for row in rows:
        code, location, outcome, error_class, error_code = row[:5]
        assert _code(code) == "CONFLICT", f"§4.7 只放 CONFLICT 的发出点：{code} @ {location}"
        assert (outcome, error_class) == ("rejected", "state"), (
            f"§4.7 的行应全部是 (rejected, state)：{code} @ {location} → ({outcome}, {error_class})"
        )
        assert error_code in {"conflict", "invalid_state"}, (
            f"§4.7 的 error_code 只能是 conflict / invalid_state：{code} @ {location} → {error_code}"
        )
        assert error_code in state_codes, f"{error_code} 不在词表的 state 组里"
    assert {row[4] for row in rows} == {"conflict", "invalid_state"}, "§4.7 应同时有 conflict 与 invalid_state 两类"

    mixed = [row for row in _section_rows(LOSSY_HEADING) if _code(row[0]) == "CONFLICT"]
    assert mixed, "混装的 CONFLICT 发出点应当出现在「有码但原因被折叠或丢弃」里"
    in_section = {(row[0], row[1]) for row in rows}
    for row in mixed:
        assert row[4] == "lossy_code", f"{row[0]} @ {row[1]} 应记 lossy_code"
        assert (row[0], row[1]) not in in_section, f"{row[0]} @ {row[1]} 同时出现在 §4.7 与 §4.2"


def test_mapping_error_classes_exist() -> None:
    vocabulary = _load_vocabulary()
    classes = vocabulary["error_class"]
    rows = _mapping_rows()
    assert rows, "code-mapping.md 里没有解析到映射表"
    for row in rows:
        code, _location, outcome, error_class, error_code = row[:5]
        assert outcome in vocabulary["outcome"], f"{code} 的 outcome {outcome!r} 不在词表里"
        if outcome == "success":
            assert error_class in EMPTY and error_code in EMPTY, f"{code} 是 success，error_class / error_code 应为空"
            continue
        assert error_class in classes, f"{code} 的 error_class {error_class!r} 不在词表里"
        if error_code not in EMPTY:
            assert error_code in classes[error_class], (
                f"{code} 的 error_code {error_code!r} 不在词表的 {error_class} 里"
            )


def test_mapping_rows_satisfy_invariants_1_to_6() -> None:
    vocabulary = _load_vocabulary()
    classes = set(vocabulary["error_class"])
    by_outcome = EXPECTED_OUTCOME_CLASS
    by_class: dict[str, set[str]] = {}
    for outcome, outcome_classes in by_outcome.items():
        for error_class in outcome_classes:
            by_class.setdefault(error_class, set()).add(outcome)
    rows = _mapping_rows()
    assert rows, "code-mapping.md 里没有解析到映射表"
    for row in rows:
        code, _location, outcome, error_class = row[:4]
        label = f"{code} @ {row[1]} → ({outcome}, {error_class})"
        # INV-05：success ⇒ error_class 为空。
        if outcome == "success":
            assert error_class in EMPTY, f"INV-05 被违反：{label}"
            continue
        # INV-06：unclassified ⇒ outcome != success（映射表里不允许 success，上一行已排除）。
        if error_class == "unclassified":
            assert outcome != "success", f"INV-06 被违反：{label}"
        # INV-01—INV-04：双向（⇔）。
        if outcome in by_outcome:
            assert error_class in by_outcome[outcome], f"INV-01—INV-04 被违反：{label}"
        if error_class in by_class:
            assert outcome in by_class[error_class], f"INV-01—INV-04 反向被违反：{label}"
        assert error_class in classes, f"{label} 的 error_class 不在词表里"


def test_mapping_rows_carry_file_and_line() -> None:
    pattern = re.compile(r"^[\w./-]+:\d+")
    for row in _mapping_rows():
        code, location = row[0], row[1].strip("`")
        assert pattern.match(location), f"{code} 的位置 {location!r} 不是 文件:行号"


def test_no_code_is_both_mapped_and_pending() -> None:
    """「建议后端拆码」里的码：要么标了「未映射」且确实不在映射表里，要么只在带拆码说明的条件下映射。"""
    mapped = [_mapping_rows()[index] for index in range(len(_mapping_rows()))]
    for row in _pending_split_rows():
        code, location, _status, suggestion = _code(row[0]), row[1], row[2], row[3]
        same_code = [item for item in mapped if _code(item[0]) == code]
        if _status.startswith("未映射") or suggestion.startswith("未映射"):
            assert not same_code, f"{code} 标了「未映射」却出现在映射表里：{location}"
        else:
            assert same_code, f"{code} 在「建议后端拆码」里，却没有对应的映射行：{location}"
            assert any("拆码" in item[5] for item in same_code if len(item) > 5), (
                f"{code} 已在映射表里，但映射行没有指出需要拆码：{location}"
            )


def test_every_code_in_the_sources_is_documented() -> None:
    """源码里字面量发出的码（平台与后端）都要在 code-mapping.md 里出现。"""
    documented = {_code(row[0]) for row in _mapping_rows()} | {
        _code(row[0]) for row in _pending_split_rows()
    }
    found: dict[str, str] = {}

    def note(code: str, where: str) -> None:
        found.setdefault(code, where)

    for path in sorted((ROOT / "src" / "genie").rglob("*.py")):
        text = path.read_text(encoding="utf-8")
        for match in re.finditer(r'ApiError\(\s*\d+\s*,\s*"([A-Z][A-Z0-9_]*)"', text):
            note(match.group(1), f"{path.relative_to(ROOT)}")
        for match in re.finditer(r'ActionError\(\s*"([A-Z][A-Z0-9_]*)"', text):
            note(match.group(1), f"{path.relative_to(ROOT)}")
        for match in re.finditer(r'"(INTERNAL_ERROR)"', text):
            note(match.group(1), f"{path.relative_to(ROOT)}")

    catalog = (ROOT / "crates" / "metric-api" / "src" / "catalog.rs").read_text(encoding="utf-8")
    for match in re.finditer(r'=> \(StatusCode::[A-Z_]+, "([A-Z][A-Z0-9_]*)"\)', catalog):
        note(match.group(1), "crates/metric-api/src/catalog.rs")

    query = (ROOT / "crates" / "metric-api" / "src" / "query.rs").read_text(encoding="utf-8")
    for match in re.finditer(r'"([A-Z][A-Z0-9_]{3,})"', query):
        note(match.group(1), "crates/metric-api/src/query.rs")

    doris = (ROOT / "crates" / "metric-doris" / "src" / "text.rs").read_text(encoding="utf-8")
    for match in re.finditer(r'"([A-Z][A-Z0-9_]{3,})"', doris):
        note(match.group(1), "crates/metric-doris/src/text.rs")

    missing = {code: where for code, where in found.items() if code not in documented}
    assert not missing, f"源码里这些码没有出现在 code-mapping.md：{missing}"


def _main() -> int:
    tests = [value for name, value in sorted(globals().items()) if name.startswith("test_")]
    failures = 0
    for test in tests:
        try:
            test()
        except AssertionError as exc:
            failures += 1
            print(f"FAIL {test.__name__}: {exc}")
        else:
            print(f"ok   {test.__name__}")
    print(f"{len(tests) - failures}/{len(tests)} passed")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(_main())
