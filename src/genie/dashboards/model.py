from __future__ import annotations

import re
from datetime import date
from typing import Any

import sqlglot
from sqlglot import exp

from genie.api.errors import ApiError
from genie.policy.sql_guard import DIALECT

WIDGET_TYPES = ("table", "bar", "line", "area", "pie", "metric")
REQUIRED_MAPPING: dict[str, tuple[str, ...]] = {
    "table": (),
    "bar": ("x", "y"),
    "line": ("x", "y"),
    "area": ("x", "y"),
    "pie": ("category", "value"),
    "metric": ("value",),
}
FILTER_TYPES = ("text", "number", "date")
GRID_COLUMNS = 12
DEFAULT_LAYOUT = {"x": 0, "w": 6, "h": 4}
MAX_WIDGETS = 50
MAX_FILTERS = 20
MAX_SQL_LENGTH = 100_000

_FILTER_NAME = re.compile(r"^[a-z][a-z0-9_]{0,63}$")
# What a filter parameter may appear in; without a value that whole condition goes.
_CONDITIONS = (
    exp.EQ,
    exp.NEQ,
    exp.GT,
    exp.GTE,
    exp.LT,
    exp.LTE,
    exp.Like,
    exp.ILike,
    exp.In,
    exp.Between,
    exp.Is,
)


def check_mapping(kind: str, mapping: dict[str, Any]) -> None:
    """A chart needs the fields it draws: a bar chart without an axis has nothing to show."""
    missing = [field for field in REQUIRED_MAPPING[kind] if not mapping.get(field)]
    if missing:
        raise ApiError(
            422,
            "INVALID_MAPPING",
            f"{kind} 组件缺少字段映射：{', '.join(missing)}",
            details={"missing": missing},
        )


def check_layout(box: dict[str, Any]) -> dict[str, int]:
    """One widget's box on the 12-column grid."""
    values = [box.get(key) for key in ("x", "y", "w", "h")]
    if not all(isinstance(v, int) and not isinstance(v, bool) for v in values):
        raise ApiError(422, "INVALID_LAYOUT", "布局的 x、y、w、h 必须是整数")
    x, y, w, h = values
    if x < 0 or y < 0 or w < 1 or h < 1 or x + w > GRID_COLUMNS:
        raise ApiError(
            422,
            "INVALID_LAYOUT",
            f"布局超出 {GRID_COLUMNS} 列网格：x={x}, y={y}, w={w}, h={h}",
        )
    return {"x": x, "y": y, "w": w, "h": h}


def next_layout(widgets: list[dict[str, Any]]) -> dict[str, int]:
    """Where a new widget goes when none was chosen: under everything already there."""
    bottom = max((widget["layout"]["y"] + widget["layout"]["h"] for widget in widgets), default=0)
    return {**DEFAULT_LAYOUT, "y": bottom}


def value_fits(kind: str, value: Any) -> bool:
    if kind == "text":
        return isinstance(value, str)
    if kind == "number":
        return isinstance(value, (int, float)) and not isinstance(value, bool)
    try:
        date.fromisoformat(value)
    except (TypeError, ValueError):
        return False
    return True


def check_filters(filters: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """Dashboard-wide filter parameters, in the shape they are stored in."""
    if len(filters) > MAX_FILTERS:
        raise ApiError(422, "INVALID_FILTER", f"筛选最多 {MAX_FILTERS} 个")
    seen: set[str] = set()
    cleaned: list[dict[str, Any]] = []
    for definition in filters:
        name, label, kind = (definition.get(key) for key in ("name", "label", "type"))
        if not isinstance(name, str) or not _FILTER_NAME.match(name):
            raise ApiError(
                422, "INVALID_FILTER", f"筛选参数名不合法：{name!r}（小写字母开头，可含数字和下划线）"
            )
        if name in seen:
            raise ApiError(422, "INVALID_FILTER", f"筛选参数重复：{name}")
        seen.add(name)
        if not isinstance(label, str) or not label.strip():
            raise ApiError(422, "INVALID_FILTER", f"筛选 {name} 缺少名称")
        if kind not in FILTER_TYPES:
            raise ApiError(422, "INVALID_FILTER", f"筛选 {name} 的类型未知：{kind!r}")
        options = definition.get("options")
        if options is not None and (
            not isinstance(options, list) or not all(isinstance(o, str) and o for o in options)
        ):
            raise ApiError(422, "INVALID_FILTER", f"筛选 {name} 的选项必须是非空字符串的列表")
        default = definition.get("default")
        if default is not None and not value_fits(kind, default):
            raise ApiError(422, "INVALID_FILTER", f"筛选 {name} 的默认值与类型 {kind} 不符")
        cleaned.append(
            {"name": name, "label": label, "type": kind, "options": options, "default": default}
        )
    return cleaned


def resolve(filters: list[dict[str, Any]], values: dict[str, Any]) -> dict[str, Any]:
    """The filters in effect: what the request sent, else each filter's default.

    A filter without a value is left out, which is what "cleared" means.
    """
    active: dict[str, Any] = {}
    for definition in filters:
        name, kind = definition["name"], definition["type"]
        value = values.get(name, definition.get("default"))
        if value is None or value == "":
            continue
        if not value_fits(kind, value):
            raise ApiError(422, "VALIDATION_ERROR", f"筛选 {name} 的值与类型 {kind} 不符：{value!r}")
        active[name] = value
    return active


def parameter_names(sql: str) -> set[str]:
    """The named parameters a widget query expects, e.g. ``$region``."""
    return {placeholder.name for placeholder in sqlglot.parse_one(sql, read=DIALECT).find_all(exp.Placeholder)}


def inject(sql: str, values: dict[str, Any]) -> str:
    """Bind the dashboard's filter values into a widget query.

    A parameter with a value becomes a literal; one without turns the condition
    it appears in into TRUE, so the widget shows unfiltered data. A parameter
    used outside a condition becomes NULL.
    """
    tree = sqlglot.parse_one(sql, read=DIALECT)
    for placeholder in list(tree.find_all(exp.Placeholder)):
        value = values.get(placeholder.name)
        if value is not None:
            placeholder.replace(exp.convert(value))
            continue
        condition = placeholder.parent
        while condition is not None and not isinstance(condition, _CONDITIONS):
            condition = condition.parent
        if condition is None:
            placeholder.replace(exp.Null())
        else:
            condition.replace(exp.true())
    return tree.sql(dialect=DIALECT)
