import pytest

from genie.policy.sql_guard import SqlGuard, SqlGuardError
from genie.policy.store import Permissions

CATALOG = {
    "sales.customers": ["id", "name", "region", "phone", "tier"],
    "sales.orders": ["id", "customer_id", "amount", "discount", "order_date"],
}
BOB = Permissions(
    tables=frozenset({"sales.orders", "sales.customers"}),
    row_filters={
        "sales.customers": "region = 'east'",
        "sales.orders": "customer_id IN (SELECT id FROM sales.customers WHERE region = 'east')",
    },
    column_masks={("sales.customers", "phone"): "'***'"},
)


def guard(perms=BOB):
    return SqlGuard(
        catalog=CATALOG, permissions=perms, allowed_tables=set(CATALOG), max_rows=1000
    )


@pytest.mark.parametrize(
    "sql",
    [
        "DELETE FROM sales.orders",
        "UPDATE sales.orders SET amount = 0",
        "CREATE TABLE sales.x (a INT)",
        "ATTACH 'other.db'",
        "SELECT 1; SELECT 2",
        "SELECT * FROM hr.salaries",
        "SELECT * FROM orders",
        "SELECT * FROM sales.customers WHERE",
    ],
)
def test_rejects_non_select_or_unauthorized(sql):
    with pytest.raises(SqlGuardError):
        guard().rewrite(sql)


def test_rejects_table_the_user_may_not_read():
    perms = Permissions(tables=frozenset({"sales.orders"}))
    with pytest.raises(SqlGuardError, match="not authorized"):
        guard(perms).rewrite("SELECT * FROM sales.customers")


def test_row_filter_and_mask_on_join():
    out = guard().rewrite(
        "SELECT c.phone, o.amount FROM sales.orders o "
        "JOIN sales.customers c ON o.customer_id = c.id"
    )
    assert "region = 'east'" in out
    assert "'***' AS phone" in out
    assert "LIMIT 1000" in out


def test_row_filter_inside_cte():
    out = guard().rewrite("WITH r AS (SELECT * FROM sales.orders) SELECT COUNT(*) FROM r")
    assert "customer_id IN" in out


def test_unfiltered_user_gets_plain_subquery():
    out = guard(Permissions(tables=frozenset({"sales.*"}))).rewrite(
        "SELECT * FROM sales.customers"
    )
    assert "region = 'east'" not in out
    assert "'***'" not in out


def test_keeps_smaller_limit():
    out = guard().rewrite("SELECT * FROM sales.customers LIMIT 5")
    assert "LIMIT 5" in out


def test_caps_larger_limit():
    out = guard().rewrite("SELECT * FROM sales.customers LIMIT 5000")
    assert "LIMIT 1000" in out
    assert "5000" not in out
