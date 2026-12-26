from __future__ import annotations

import os
import random
from datetime import date, datetime, timedelta
from pathlib import Path

import duckdb

REGIONS = ["east", "west", "north", "south"]
TIERS = ["A", "B", "C"]
CATEGORIES = ["饮料", "零食", "日用", "生鲜"]

AS_OF_ENV = "GENIE_SEED_AS_OF"
#: The anchor the shipped demo data was generated with; tests and end-to-end
#: runs pin it so that their data does not move with the day they run on.
DEMO_AS_OF = date(2026, 12, 24)


def parse_as_of(raw: str) -> date:
    """Parse an anchor in strict ``YYYY-MM-DD`` form.

    ``date.fromisoformat`` accepts compact and week dates (``20261224``,
    ``2026-W52-4``) on Python 3.11+, which contradicts the error message; so
    both the CLI option and the environment variable go through ``strptime``.
    """
    try:
        return datetime.strptime(raw, "%Y-%m-%d").date()
    except ValueError as exc:
        raise ValueError(f"must be a YYYY-MM-DD date, got {raw!r}") from exc


def resolve_as_of(today: date | None = None) -> date:
    """The date anchor the demo data ends on.

    An explicit ``today`` wins; then the ``GENIE_SEED_AS_OF`` environment
    variable (YYYY-MM-DD); with neither the anchor is the day of the run, which
    is what the product has always done.
    """
    if today is not None:
        return today
    raw = os.environ.get(AS_OF_ENV, "").strip()
    if not raw:
        return date.today()
    try:
        return parse_as_of(raw)
    except ValueError as exc:
        raise ValueError(f"{AS_OF_ENV} {exc}") from exc


def seed_demo_db(path: Path, today: date | None = None) -> None:
    """Create a small sales dataset.

    Deterministic apart from the date anchor, which defaults to today so that
    questions about "last month" always have data. Pass ``today`` (or set
    ``GENIE_SEED_AS_OF``) to pin it and get the same data on every run.
    """
    today = resolve_as_of(today)
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        path.unlink()
    rng = random.Random(42)
    con = duckdb.connect(str(path))
    try:
        con.execute("CREATE SCHEMA sales")
        con.execute("""
            CREATE TABLE sales.customers (
                id INTEGER, name VARCHAR, region VARCHAR, phone VARCHAR, tier VARCHAR
            )""")
        con.execute("""
            CREATE TABLE sales.products (
                id INTEGER, name VARCHAR, category VARCHAR, unit_price DOUBLE
            )""")
        con.execute("""
            CREATE TABLE sales.orders (
                id INTEGER, customer_id INTEGER, product_id INTEGER,
                amount DOUBLE, discount DOUBLE, order_date DATE
            )""")
        con.execute("COMMENT ON TABLE sales.customers IS '客户主数据，一行一个客户'")
        con.execute("COMMENT ON COLUMN sales.customers.region IS '所属大区：east/west/north/south'")
        con.execute("COMMENT ON COLUMN sales.customers.tier IS '客户等级：A 为大客户'")
        con.execute("COMMENT ON COLUMN sales.customers.phone IS '联系电话'")
        con.execute("COMMENT ON TABLE sales.products IS '商品主数据'")
        con.execute("COMMENT ON COLUMN sales.products.category IS '商品品类'")
        con.execute("COMMENT ON TABLE sales.orders IS '订单明细，一行一笔订单'")
        con.execute("COMMENT ON COLUMN sales.orders.amount IS '订单金额（元）'")
        con.execute("COMMENT ON COLUMN sales.orders.discount IS '折扣金额（元）'")
        con.execute("COMMENT ON COLUMN sales.orders.order_date IS '下单日期'")
        customers = [
            (
                i,
                f"客户{i:03d}",
                rng.choice(REGIONS),
                f"13{rng.randrange(10**9):09d}",
                rng.choice(TIERS),
            )
            for i in range(1, 201)
        ]
        products = [
            (i, f"商品{i:02d}", CATEGORIES[i % len(CATEGORIES)], round(rng.uniform(5, 200), 2))
            for i in range(1, 21)
        ]
        orders = []
        for i in range(1, 801):
            product = rng.choice(products)
            quantity = rng.randint(1, 5)
            amount = round(product[3] * quantity, 2)
            discount = round(amount * rng.choice([0, 0, 0.05, 0.1]), 2)
            day = today - timedelta(days=rng.randint(0, 179))
            orders.append((i, rng.randint(1, 200), product[0], amount, discount, day))
        con.executemany("INSERT INTO sales.customers VALUES (?, ?, ?, ?, ?)", customers)
        con.executemany("INSERT INTO sales.products VALUES (?, ?, ?, ?)", products)
        con.executemany("INSERT INTO sales.orders VALUES (?, ?, ?, ?, ?, ?)", orders)
    finally:
        con.close()
