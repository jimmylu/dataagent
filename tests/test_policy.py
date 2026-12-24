import pytest

from genie.policy.identity import UnknownUser
from genie.policy.store import PolicyStore

YAML = """
users:
  alice: {groups: [sales_all]}
  bob: {groups: [sales_east]}
  carol: {groups: [sales_east, vip]}
groups:
  sales_all:
    tables: [sales.*]
  sales_east:
    tables: [sales.orders, sales.customers, sales.products]
    row_filters:
      - {table: sales.customers, sql: "region = 'east'"}
      - {table: sales.orders, sql: "customer_id IN (SELECT id FROM sales.customers WHERE region = 'east')"}
    column_masks:
      - {table: sales.customers, column: phone, sql: "'***'"}
  vip:
    tables: [sales.customers]
    row_filters:
      - {table: sales.customers, sql: "tier = 'A'"}
"""


@pytest.fixture
def store(tmp_path):
    p = tmp_path / "users.yaml"
    p.write_text(YAML, encoding="utf-8")
    return PolicyStore.from_file(p)


def test_unknown_user(store):
    with pytest.raises(UnknownUser):
        store.user("mallory")


def test_alice_sees_all_sales(store):
    perms = store.permissions(store.user("alice"))
    assert perms.allows("sales.orders")
    assert not perms.allows("hr.salaries")
    assert perms.row_filters == {}
    assert perms.column_masks == {}


def test_bob_is_filtered_and_masked(store):
    perms = store.permissions(store.user("bob"))
    assert perms.allows("sales.orders")
    assert "region = 'east'" in perms.row_filters["sales.customers"]
    assert perms.column_masks[("sales.customers", "phone")] == "'***'"


def test_two_groups_union_rows(store):
    perms = store.permissions(store.user("carol"))
    f = perms.row_filters["sales.customers"]
    assert "region = 'east'" in f and "tier = 'A'" in f and " OR " in f


def test_shipped_policy_file_loads():
    store = PolicyStore.from_file("config/users.yaml")
    assert store.user("alice").groups == ("sales_all",)
    assert store.permissions(store.user("bob")).column_masks[("sales.customers", "phone")]
