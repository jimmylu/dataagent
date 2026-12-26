from __future__ import annotations

from typing import Any

from genie.workspace.store import stamp, utcnow, write_atomic

MARKER = ".seeded"
SYSTEM = "system"
SAMPLE_DASHBOARD_ID = "sample-sales-overview"

REGION_FILTER: dict[str, Any] = {
    "name": "region",
    "label": "大区",
    "type": "text",
    "options": ["east", "west", "north", "south"],
    "default": None,
}

_ORDERS_FOR_REGION = (
    "FROM sales.orders o JOIN sales.customers c ON c.id = o.customer_id WHERE c.region = $region"
)

SAMPLE_WIDGETS: list[dict[str, Any]] = [
    {
        "id": "orders",
        "title": "订单数",
        "type": "metric",
        "sql": f"SELECT COUNT(*) AS n {_ORDERS_FOR_REGION}",
        "mapping": {"value": "n"},
        "layout": {"x": 0, "y": 0, "w": 3, "h": 2},
    },
    {
        "id": "customers",
        "title": "客户数",
        "type": "metric",
        "sql": "SELECT COUNT(*) AS n FROM sales.customers WHERE region = $region",
        "mapping": {"value": "n"},
        "layout": {"x": 3, "y": 0, "w": 3, "h": 2},
    },
    {
        "id": "revenue",
        "title": "订单金额",
        "type": "metric",
        "sql": f"SELECT SUM(o.amount) AS total {_ORDERS_FOR_REGION}",
        "mapping": {"value": "total"},
        "layout": {"x": 6, "y": 0, "w": 3, "h": 2},
    },
    {
        "id": "average",
        "title": "客单价",
        "type": "metric",
        "sql": f"SELECT AVG(o.amount) AS avg_amount {_ORDERS_FOR_REGION}",
        "mapping": {"value": "avg_amount"},
        "layout": {"x": 9, "y": 0, "w": 3, "h": 2},
    },
    {
        "id": "by-region",
        "title": "各区客户数",
        "type": "bar",
        "sql": "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1 ORDER BY 1",
        "mapping": {"x": "region", "y": "n"},
        "layout": {"x": 0, "y": 2, "w": 6, "h": 4},
    },
    {
        "id": "monthly",
        "title": "月度订单金额",
        "type": "line",
        "sql": (
            "SELECT strftime(order_date, '%Y-%m') AS month, SUM(amount) AS amount "
            "FROM sales.orders GROUP BY 1 ORDER BY 1"
        ),
        "mapping": {"x": "month", "y": "amount"},
        "layout": {"x": 6, "y": 2, "w": 6, "h": 4},
    },
    {
        "id": "categories",
        "title": "品类销售额",
        "type": "pie",
        "sql": "SELECT p.category, SUM(o.amount) AS amount FROM sales.orders o "
        "JOIN sales.products p ON p.id = o.product_id GROUP BY 1 ORDER BY 2 DESC",
        "mapping": {"category": "category", "value": "amount"},
        "layout": {"x": 0, "y": 6, "w": 6, "h": 4},
    },
    {
        "id": "recent",
        "title": "最近订单",
        "type": "table",
        "sql": (
            "SELECT o.id, c.name AS customer, p.name AS product, o.amount, o.order_date "
            "FROM sales.orders o JOIN sales.customers c ON c.id = o.customer_id "
            "JOIN sales.products p ON p.id = o.product_id ORDER BY o.order_date DESC, o.id DESC LIMIT 20"
        ),
        "mapping": {},
        "layout": {"x": 6, "y": 6, "w": 6, "h": 4},
    },
]

SAMPLE_QUERIES: list[tuple[str, str, str]] = [
    (
        "sample-by-region",
        "各区客户数",
        "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1 ORDER BY 1",
    ),
    (
        "sample-recent-orders",
        "近 30 天订单",
        (
            "SELECT id, customer_id, amount, order_date FROM sales.orders "
            "WHERE order_date >= (SELECT MAX(order_date) FROM sales.orders) - INTERVAL 30 DAY "
            "ORDER BY order_date DESC, id DESC"
        ),
    ),
    (
        "sample-top-customers",
        "客户消费排行",
        (
            "SELECT c.name, SUM(o.amount) AS total FROM sales.orders o "
            "JOIN sales.customers c ON c.id = o.customer_id GROUP BY 1 ORDER BY 2 DESC LIMIT 10"
        ),
    ),
]


def seed_workspace(platform: Any) -> bool:
    """Write the sample dashboard and queries the first time a workspace is used.

    Returns whether anything was written. A workspace that already holds
    dashboards or queries is in use and is left alone, and a sample the user
    deleted stays deleted.
    """
    marker = platform.store.root / MARKER
    if marker.exists():
        return False
    if platform.store.list("dashboards") or platform.store.list("queries"):
        write_atomic(marker, stamp(utcnow()))
        return False
    platform.store.put(
        "dashboards",
        SAMPLE_DASHBOARD_ID,
        {
            "title": "销售总览",
            "owner": SYSTEM,
            "widgets": SAMPLE_WIDGETS,
            "filters": [REGION_FILTER],
        },
    )
    for query_id, name, sql in SAMPLE_QUERIES:
        platform.store.put("queries", query_id, {"name": name, "sql": sql, "owner": SYSTEM})
    write_atomic(marker, stamp(utcnow()))
    return True
