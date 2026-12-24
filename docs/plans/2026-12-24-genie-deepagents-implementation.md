# Genie 仿制项目骨架 Implementation Plan

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** 删除 Embabel 代码，用 Deep Agents 搭出 Genie Agents（做实）、Genie One（路由薄层）、Genie Code（占位）的项目骨架，端到端可跑通并通过验收标准。

**Architecture:** 每个 Genie Agent = `agents/<id>/agent.yaml` + 一个 `create_deep_agent` 编译出的 agent。语义层把数据库元数据与 knowledge store 拼成上下文注入系统提示；SQL 工具在执行前经过确定性的 guard（只读校验、表白名单、按用户注入行过滤与列掩码、LIMIT），再交给只读的 DuckDB 后端。Chat mode 与 Agent mode 共用定义、工具和 guard，只差提示词、轮数上限与是否流式。

**Tech Stack:** Python 3.14、uv、`deepagents==0.7.56`、`langchain` 1.7、`langgraph` 1.3、`langchain-openai`、`duckdb` 2.0、`sqlglot` 30、FastAPI、Pydantic 2、Typer、pytest。模型：MiniMax M4（OpenAI 兼容端点）。

设计文档：`docs/plans/2026-12-24-genie-deepagents-design.md`。

**已验证的 API 事实（实现时直接用）：**

- `create_deep_agent(model, tools, system_prompt, middleware, subagents, context_schema, checkpointer, name)`；`invoke(input, config, *, context=...)`；`stream(..., stream_mode="messages")` 产出 `(message, metadata)`。
- 工具用 `@tool` 装饰，参数 `runtime: ToolRuntime[GenieContext]` 可读 `runtime.context`。
- `ToolCallLimitMiddleware(tool_name=None, run_limit=N)` 来自 `langchain.agents.middleware`。
- 测试用假模型必须自己实现 `bind_tools`（`GenericFakeChatModel` 不支持，会抛 `NotImplementedError`）。
- DuckDB 元数据用 `duckdb_columns()`（含 `schema_name, table_name, column_name, data_type, comment`）和 `duckdb_tables()`（含 `comment`）；`information_schema.columns` 没有 `comment`。
- `duckdb.connect(path, read_only=True)` 拒绝写操作；连接有 `interrupt()`。
- sqlglot：`parse(sql, read="duckdb")` 返回语句列表；只读校验用 `isinstance(tree, exp.Query)`；把基表替换成带过滤的子查询可行（join、CTE、子查询都验证过）；`tree.args.get("limit")` 取现有 LIMIT。

**实现时需要先验证的三点（各配一个测试）：**

1. 自定义 `ExcludeTools` 中间件的位置能让模型只看到我们的三个工具。
2. 传入 `invoke` 的 context 对象与工具里 `runtime.context` 是同一个实例（API 靠它取回工具产出的 SQL）。
3. `CompiledSubAgent` 的字段形状（Genie One 用）。

---

### Task 0: 删除 Embabel 代码，初始化 Python 工程

**Files:**
- Delete: `pom.xml`, `mvnw`, `mvnw.cmd`, `.mvn/`, `src/`, `scripts/`, `.github/workflows/maven.yml`, `docs/llm-docs.md`, `docs/a2a.md`, `images/`, `.vscode/`, `README.md`, `vendor/embabel-agent/`, `target/`, `.idea/`, `spring-shell.log`
- Create: `pyproject.toml`, `.python-version`, `.env`, `.env.example`, `.gitignore`（重写）, `src/genie/__init__.py`

**Step 1: 迁移 API Key 到 `.env`（不要打印内容）**

```bash
key=$(sed -n 's/^embabel\.agent\.platform\.models\.openai\.api-key=//p' src/main/resources/secrets.properties)
test -n "$key" || { echo "key not found"; exit 1; }
printf 'MINIMAX_API_KEY=%s\nMINIMAX_BASE_URL=https://api.minimax.cn/v1\nGENIE_MODEL=MiniMax-M4\n' "$key" > .env
chmod 600 .env
rm src/main/resources/secrets.properties
```

**Step 2: 删除 Embabel 文件**

```bash
git rm -q -r pom.xml mvnw mvnw.cmd .mvn src scripts .github/workflows/maven.yml docs/llm-docs.md docs/a2a.md images .vscode README.md
rm -rf vendor/embabel-agent target .idea spring-shell.log
```

**Step 3: 写工程文件**

`pyproject.toml`：

```toml
[project]
name = "genie"
version = "0.1.0"
description = "Genie-like data agents built on Deep Agents"
requires-python = ">=3.14"
dependencies = [
    "deepagents==0.7.56",
    "langchain-openai>=1.8",
    "langgraph>=1.3",
    "duckdb>=2.0",
    "sqlglot>=30",
    "fastapi>=0.168",
    "uvicorn>=0.40",
    "pydantic>=2.14",
    "pyyaml>=6",
    "typer>=0.29",
    "python-dotenv>=1.1",
]

[dependency-groups]
dev = ["pytest>=9", "httpx>=0.28", "ruff>=0.14"]

[project.scripts]
genie = "genie.cli:app"

[build-system]
requires = ["hatchling"]
build-backend = "hatchling.build"

[tool.hatch.build.targets.wheel]
packages = ["src/genie"]

[tool.pytest.ini_options]
testpaths = ["tests"]
```

`.python-version`：`3.14`

`.env.example`：

```
MINIMAX_API_KEY=
MINIMAX_BASE_URL=https://api.minimax.cn/v1
GENIE_MODEL=MiniMax-M4
```

`.gitignore`：

```
/vendor/**
.idea/**
.claude
**/*.log

.venv/
__pycache__/
*.pyc
.pytest_cache/
.ruff_cache/
data/*.duckdb
.env
```

`src/genie/__init__.py`：空文件。

**Step 4: 安装并验证**

```bash
uv sync
uv run python -c "import genie, deepagents, duckdb, sqlglot; print('ok')"
```

Expected: 打印 `ok`。

**Step 5: Commit**

```bash
git add -A
git commit -m "chore: 移除 Embabel 工程，初始化 Deep Agents 版 Python 项目"
```

---

### Task 1: 配置与模型工厂

**Files:**
- Create: `src/genie/config/__init__.py`, `src/genie/config/settings.py`, `src/genie/config/models.py`
- Test: `tests/test_settings.py`

**Step 1: Write the failing test**

```python
# tests/test_settings.py
from pathlib import Path
from genie.config.settings import load_settings


def test_load_settings_reads_env(monkeypatch, tmp_path):
    monkeypatch.setenv("MINIMAX_API_KEY", "k")
    monkeypatch.setenv("MINIMAX_BASE_URL", "https://example.test/v1")
    monkeypatch.setenv("GENIE_MODEL", "some-model")
    s = load_settings(root=tmp_path)
    assert s.minimax_api_key == "k"
    assert s.model == "some-model"
    assert s.db_path == tmp_path / "data" / "demo.duckdb"
    assert s.agents_dir == tmp_path / "agents"
    assert s.users_file == tmp_path / "config" / "users.yaml"


def test_load_settings_requires_key(monkeypatch, tmp_path):
    monkeypatch.delenv("MINIMAX_API_KEY", raising=False)
    import pytest
    with pytest.raises(RuntimeError, match="MINIMAX_API_KEY"):
        load_settings(root=tmp_path)
```

**Step 2: Run test to verify it fails**

Run: `uv run pytest tests/test_settings.py -v`
Expected: FAIL（`ModuleNotFoundError: genie.config`）

**Step 3: Write minimal implementation**

```python
# src/genie/config/settings.py
from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path

from dotenv import load_dotenv


@dataclass(frozen=True)
class Settings:
    minimax_api_key: str
    minimax_base_url: str
    model: str
    db_path: Path
    agents_dir: Path
    users_file: Path
    max_rows: int = 1000
    query_timeout_s: float = 10.0
    chat_tool_limit: int = 4
    agent_mode_tool_limit: int = 20


def load_settings(root: Path | None = None) -> Settings:
    load_dotenv()
    root = root or Path.cwd()
    key = os.environ.get("MINIMAX_API_KEY")
    if not key:
        raise RuntimeError("MINIMAX_API_KEY is not set; copy .env.example to .env and fill it in")
    return Settings(
        minimax_api_key=key,
        minimax_base_url=os.environ.get("MINIMAX_BASE_URL", "https://api.minimax.cn/v1"),
        model=os.environ.get("GENIE_MODEL", "MiniMax-M4"),
        db_path=root / "data" / "demo.duckdb",
        agents_dir=root / "agents",
        users_file=root / "config" / "users.yaml",
    )
```

```python
# src/genie/config/models.py
from langchain_openai import ChatOpenAI

from genie.config.settings import Settings


def build_model(settings: Settings) -> ChatOpenAI:
    """MiniMax via its OpenAI-compatible endpoint.

    Do not pass temperature: MiniMax models fix it at 1.
    Do not use the "openai:" string prefix: it resolves to the OpenAI Responses API.
    """
    return ChatOpenAI(
        model=settings.model,
        base_url=settings.minimax_base_url,
        api_key=settings.minimax_api_key,
    )
```

`src/genie/config/__init__.py`：空文件。

**Step 4: Run test to verify it passes**

Run: `uv run pytest tests/test_settings.py -v`
Expected: PASS

**Step 5: Commit**

```bash
git add src/genie/config tests/test_settings.py pyproject.toml uv.lock
git commit -m "feat: 配置与模型工厂"
```

---

### Task 2: SQL 后端抽象、DuckDB 实现与演示数据

**Files:**
- Create: `src/genie/backends/__init__.py`, `src/genie/backends/base.py`, `src/genie/backends/duckdb_backend.py`, `src/genie/backends/seed.py`
- Test: `tests/test_backend.py`

**Step 1: Write the failing test**

```python
# tests/test_backend.py
import pytest
from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import seed_demo_db


@pytest.fixture
def backend(tmp_path):
    path = tmp_path / "demo.duckdb"
    seed_demo_db(path)
    return DuckDbBackend(path, timeout_s=5.0)


def test_seed_creates_three_tables(backend):
    tables = backend.tables()
    assert set(tables) == {"sales.customers", "sales.orders", "sales.products"}
    assert "region" in [c.name for c in tables["sales.customers"].columns]
    assert tables["sales.customers"].comment


def test_execute_returns_rows(backend):
    rs = backend.execute("SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1 ORDER BY 1")
    assert rs.columns == ["region", "n"]
    assert sum(r[1] for r in rs.rows) == 200


def test_read_only_connection_blocks_writes(backend):
    with pytest.raises(Exception):
        backend.execute("DELETE FROM sales.orders")


def test_timeout_interrupts(backend):
    slow = DuckDbBackend(backend.path, timeout_s=0.2)
    with pytest.raises(TimeoutError):
        slow.execute("SELECT COUNT(*) FROM range(100000000000)")
```

**Step 2: Run test to verify it fails**

Run: `uv run pytest tests/test_backend.py -v`
Expected: FAIL（模块不存在）

**Step 3: Write minimal implementation**

```python
# src/genie/backends/base.py
from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Protocol


@dataclass(frozen=True)
class ResultSet:
    columns: list[str]
    rows: list[tuple[Any, ...]]


@dataclass(frozen=True)
class ColumnMeta:
    name: str
    data_type: str
    comment: str | None = None


@dataclass(frozen=True)
class TableMeta:
    schema: str
    name: str
    comment: str | None
    columns: list[ColumnMeta] = field(default_factory=list)

    @property
    def fq_name(self) -> str:
        return f"{self.schema}.{self.name}"


class SqlBackend(Protocol):
    def execute(self, sql: str) -> ResultSet: ...
    def tables(self) -> dict[str, TableMeta]: ...
```

```python
# src/genie/backends/duckdb_backend.py
from __future__ import annotations

import threading
from pathlib import Path

import duckdb

from genie.backends.base import ColumnMeta, ResultSet, TableMeta

_COLUMNS_SQL = """
SELECT schema_name, table_name, column_name, data_type, comment
FROM duckdb_columns()
WHERE NOT internal AND schema_name NOT IN ('information_schema', 'pg_catalog')
ORDER BY schema_name, table_name, column_index
"""
_TABLES_SQL = """
SELECT schema_name, table_name, comment
FROM duckdb_tables()
WHERE NOT internal AND schema_name NOT IN ('information_schema', 'pg_catalog')
"""


class DuckDbBackend:
    """Read-only DuckDB executor with a per-statement timeout."""

    def __init__(self, path: Path, timeout_s: float = 10.0) -> None:
        self.path = Path(path)
        self.timeout_s = timeout_s

    def _connect(self) -> duckdb.DuckDBPyConnection:
        return duckdb.connect(str(self.path), read_only=True)

    def execute(self, sql: str) -> ResultSet:
        con = self._connect()
        error: list[BaseException] = []

        def run() -> None:
            try:
                con.execute(sql)
            except BaseException as exc:  # surfaced on the calling thread
                error.append(exc)

        worker = threading.Thread(target=run, daemon=True)
        worker.start()
        worker.join(self.timeout_s)
        if worker.is_alive():
            con.interrupt()
            worker.join(1.0)
            con.close()
            raise TimeoutError(f"query exceeded {self.timeout_s}s")
        try:
            if error:
                raise error[0]
            cur = con.execute(sql)
            rows = cur.fetchall()
            columns = [d[0] for d in cur.description]
            return ResultSet(columns=columns, rows=rows)
        finally:
            con.close()

    def tables(self) -> dict[str, TableMeta]:
        con = self._connect()
        try:
            tables: dict[str, TableMeta] = {}
            for schema, name, comment in con.execute(_TABLES_SQL).fetchall():
                t = TableMeta(schema=schema, name=name, comment=comment)
                tables[t.fq_name] = t
            for schema, name, column, dtype, comment in con.execute(_COLUMNS_SQL).fetchall():
                t = tables.get(f"{schema}.{name}")
                if t is not None:
                    t.columns.append(ColumnMeta(name=column, data_type=dtype, comment=comment))
            return tables
        finally:
            con.close()
```

Note: `execute` runs the statement twice (once in the worker, once on the calling thread) in the sketch above only because the cursor is needed after the join; fix this by capturing the cursor inside the worker: have `run()` store `con.execute(sql)` result columns/rows into a holder, then return them. Write it that way.

```python
# src/genie/backends/seed.py
from __future__ import annotations

import random
from datetime import date, timedelta
from pathlib import Path

import duckdb

REGIONS = ["east", "west", "north", "south"]
TIERS = ["A", "B", "C"]
CATEGORIES = ["饮料", "零食", "日用", "生鲜"]


def seed_demo_db(path: Path, today: date | None = None) -> None:
    """Create a small sales dataset. Deterministic apart from the date anchor."""
    today = today or date.today()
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
            (i, f"客户{i:03d}", rng.choice(REGIONS), f"13{rng.randrange(10**9):09d}", rng.choice(TIERS))
            for i in range(1, 201)
        ]
        products = [
            (i, f"商品{i:02d}", CATEGORIES[i % len(CATEGORIES)], round(rng.uniform(5, 200), 2))
            for i in range(1, 21)
        ]
        con.executemany("INSERT INTO sales.customers VALUES (?, ?, ?, ?, ?)", customers)
        con.executemany("INSERT INTO sales.products VALUES (?, ?, ?, ?)", products)
        orders = []
        for i in range(1, 801):
            product = rng.choice(products)
            qty = rng.randint(1, 5)
            amount = round(product[3] * qty, 2)
            discount = round(amount * rng.choice([0, 0, 0.05, 0.1]), 2)
            day = today - timedelta(days=rng.randint(0, 179))
            orders.append((i, rng.randint(1, 200), product[0], amount, discount, day))
        con.executemany("INSERT INTO sales.orders VALUES (?, ?, ?, ?, ?, ?)", orders)
    finally:
        con.close()
```

`src/genie/backends/__init__.py`：空文件。

**Step 4: Run test to verify it passes**

Run: `uv run pytest tests/test_backend.py -v`
Expected: PASS（4 个测试）

**Step 5: Commit**

```bash
git add src/genie/backends tests/test_backend.py
git commit -m "feat: SQL 后端抽象、DuckDB 只读实现与演示数据"
```

---

### Task 3: 身份与用户策略

**Files:**
- Create: `src/genie/policy/__init__.py`, `src/genie/policy/identity.py`, `src/genie/policy/store.py`
- Create: `config/users.yaml`
- Test: `tests/test_policy.py`

**Step 1: Write the failing test**

```python
# tests/test_policy.py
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
```

**Step 2: Run test to verify it fails**

Run: `uv run pytest tests/test_policy.py -v`
Expected: FAIL（模块不存在）

**Step 3: Write minimal implementation**

```python
# src/genie/policy/identity.py
from __future__ import annotations

from dataclasses import dataclass
from typing import Protocol


class UnknownUser(KeyError):
    pass


@dataclass(frozen=True)
class User:
    user_id: str
    groups: tuple[str, ...]


class IdentityResolver(Protocol):
    def resolve(self, user_id: str) -> User: ...
```

```python
# src/genie/policy/store.py
from __future__ import annotations

from dataclasses import dataclass, field
from fnmatch import fnmatch
from pathlib import Path

import yaml

from genie.policy.identity import UnknownUser, User


@dataclass(frozen=True)
class Permissions:
    tables: frozenset[str] = frozenset()
    row_filters: dict[str, str] = field(default_factory=dict)
    column_masks: dict[tuple[str, str], str] = field(default_factory=dict)

    def allows(self, table: str) -> bool:
        return any(fnmatch(table, pattern) for pattern in self.tables)


class PolicyStore:
    def __init__(self, data: dict) -> None:
        self._users = data.get("users", {})
        self._groups = data.get("groups", {})

    @classmethod
    def from_file(cls, path: Path) -> "PolicyStore":
        return cls(yaml.safe_load(Path(path).read_text(encoding="utf-8")) or {})

    def user(self, user_id: str) -> User:
        entry = self._users.get(user_id)
        if entry is None:
            raise UnknownUser(user_id)
        return User(user_id=user_id, groups=tuple(entry.get("groups", [])))

    def permissions(self, user: User) -> Permissions:
        tables: set[str] = set()
        filters: dict[str, list[str]] = {}
        masks: dict[tuple[str, str], str] = {}
        for group in user.groups:
            g = self._groups.get(group, {})
            tables.update(g.get("tables", []))
            for f in g.get("row_filters", []):
                filters.setdefault(f["table"], []).append(f["sql"])
            for m in g.get("column_masks", []):
                masks.setdefault((m["table"], m["column"]), m["sql"])
        return Permissions(
            tables=frozenset(tables),
            row_filters={t: " OR ".join(f"({s})" for s in parts) for t, parts in filters.items()},
            column_masks=masks,
        )
```

`config/users.yaml`：用测试里的同一份内容（`alice`、`bob`、`carol`）。

`src/genie/policy/__init__.py`：空文件。

**Step 4: Run test to verify it passes**

Run: `uv run pytest tests/test_policy.py -v`
Expected: PASS

**Step 5: Commit**

```bash
git add src/genie/policy config/users.yaml tests/test_policy.py
git commit -m "feat: 身份与用户策略"
```

---

### Task 4: SQL guard

**Files:**
- Create: `src/genie/policy/sql_guard.py`
- Test: `tests/test_sql_guard.py`

**Step 1: Write the failing test**

```python
# tests/test_sql_guard.py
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
    return SqlGuard(catalog=CATALOG, permissions=perms, allowed_tables=set(CATALOG), max_rows=1000)


@pytest.mark.parametrize("sql", [
    "DELETE FROM sales.orders",
    "UPDATE sales.orders SET amount = 0",
    "CREATE TABLE sales.x (a INT)",
    "ATTACH 'other.db'",
    "SELECT 1; SELECT 2",
    "SELECT * FROM hr.salaries",
    "SELECT * FROM orders",
])
def test_rejects_non_select_or_unauthorized(sql):
    with pytest.raises(SqlGuardError):
        guard().rewrite(sql)


def test_row_filter_and_mask_on_join():
    out = guard().rewrite("SELECT c.phone, o.amount FROM sales.orders o JOIN sales.customers c ON o.customer_id = c.id")
    assert "region = 'east'" in out
    assert "'***' AS phone" in out
    assert "LIMIT 1000" in out


def test_row_filter_inside_cte():
    out = guard().rewrite("WITH r AS (SELECT * FROM sales.orders) SELECT COUNT(*) FROM r")
    assert "customer_id IN" in out


def test_unfiltered_user_gets_plain_subquery():
    out = guard(Permissions(tables=frozenset({"sales.*"}))).rewrite("SELECT * FROM sales.customers")
    assert "region = 'east'" not in out
    assert "'***'" not in out


def test_keeps_smaller_limit():
    out = guard().rewrite("SELECT * FROM sales.customers LIMIT 5")
    assert "LIMIT 5" in out
```

**Step 2: Run test to verify it fails**

Run: `uv run pytest tests/test_sql_guard.py -v`
Expected: FAIL（模块不存在）

**Step 3: Write minimal implementation**

```python
# src/genie/policy/sql_guard.py
from __future__ import annotations

import sqlglot
from sqlglot import exp

DIALECT = "duckdb"


class SqlGuardError(ValueError):
    """Raised when a query is rejected; the message is safe to show the model."""


class SqlGuard:
    """Rewrites a read-only SELECT so row filters and column masks apply.

    Every base table is replaced by a subquery that selects the table's columns
    (masked where required) and applies the user's row filter. This holds for
    joins, CTEs and subqueries alike.
    """

    def __init__(self, catalog: dict[str, list[str]], permissions, allowed_tables: set[str], max_rows: int = 1000) -> None:
        self.catalog = catalog
        self.permissions = permissions
        self.allowed_tables = allowed_tables
        self.max_rows = max_rows

    def rewrite(self, sql: str) -> str:
        statements = sqlglot.parse(sql, read=DIALECT)
        if len(statements) != 1:
            raise SqlGuardError("only a single statement is allowed")
        tree = statements[0]
        if not isinstance(tree, exp.Query):
            raise SqlGuardError(f"only SELECT queries are allowed, got {type(tree).__name__}")
        self._apply(tree, depth=0)
        limit = tree.args.get("limit")
        if limit is None or int(limit.expression.this) > self.max_rows:
            tree = tree.limit(self.max_rows)
        return tree.sql(dialect=DIALECT)

    def _apply(self, node: exp.Expression, depth: int) -> None:
        cte_names = {c.alias_or_name for c in node.find_all(exp.CTE)}
        for table in list(node.find_all(exp.Table)):
            if table.name in cte_names and not table.db:
                continue
            fq = f"{table.db}.{table.name}" if table.db else table.name
            if fq not in self.allowed_tables:
                raise SqlGuardError(f"table {fq} is not available; use a schema-qualified table from the agent's list")
            if not self.permissions.allows(fq):
                raise SqlGuardError(f"table {fq} is not authorized for this user")
            columns = self.catalog.get(fq)
            if columns is None:
                raise SqlGuardError(f"unknown table {fq}")
            select = exp.select(*[
                exp.alias_(sqlglot.parse_one(self.permissions.column_masks[(fq, c)], read=DIALECT), c)
                if (fq, c) in self.permissions.column_masks else exp.column(c)
                for c in columns
            ]).from_(table.copy())
            predicate_sql = self.permissions.row_filters.get(fq)
            if predicate_sql and depth < 2:
                predicate = sqlglot.parse_one(predicate_sql, read=DIALECT)
                self._apply(predicate, depth + 1)
                select = select.where(predicate)
            table.replace(exp.Subquery(this=select, alias=exp.TableAlias(this=exp.to_identifier(table.alias_or_name))))
```

**Step 4: Run test to verify it passes**

Run: `uv run pytest tests/test_sql_guard.py -v`
Expected: PASS（11 个用例）

**Step 5: Commit**

```bash
git add src/genie/policy/sql_guard.py tests/test_sql_guard.py
git commit -m "feat: SQL guard（只读校验、表授权、行过滤与列掩码注入）"
```

---

### Task 5: Agent 定义、语义层与注册表

**Files:**
- Create: `src/genie/agents/__init__.py`, `src/genie/agents/definition.py`, `src/genie/agents/registry.py`, `src/genie/semantic/__init__.py`, `src/genie/semantic/context.py`
- Create: `agents/sales/agent.yaml`
- Test: `tests/test_semantic.py`

**Step 1: Write the failing test**

```python
# tests/test_semantic.py
import pytest
from genie.agents.definition import load_agent
from genie.agents.registry import AgentRegistry
from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import seed_demo_db
from genie.semantic.context import select_context


@pytest.fixture
def catalog(tmp_path):
    path = tmp_path / "demo.duckdb"
    seed_demo_db(path)
    return DuckDbBackend(path).tables()


def test_load_agent_validates_tables(tmp_path, catalog):
    (tmp_path / "agent.yaml").write_text("""
id: sales
name: 销售
description: 销售域
tables: [sales.orders, sales.nope]
""", encoding="utf-8")
    with pytest.raises(ValueError, match="sales.nope"):
        load_agent(tmp_path / "agent.yaml", catalog)


def test_context_selects_relevant_tables_and_examples(catalog):
    agent = load_agent("agents/sales/agent.yaml", catalog)
    block = select_context(agent, catalog, "最近 30 天各品类的销售额")
    assert "sales.products" in block
    assert "sales.orders" in block
    assert "category" in block


def test_registry_lists_agents():
    registry = AgentRegistry.load("agents")
    assert [a.id for a in registry.list()] == ["sales"]
```

**Step 2: Run test to verify it fails**

Run: `uv run pytest tests/test_semantic.py -v`
Expected: FAIL（模块不存在）

**Step 3: Write minimal implementation**

```python
# src/genie/agents/definition.py
from __future__ import annotations

from pathlib import Path

import yaml
from pydantic import BaseModel, Field

from genie.backends.base import TableMeta


class Join(BaseModel):
    left: str
    right: str


class KnowledgeStore(BaseModel):
    synonyms: dict[str, str] = Field(default_factory=dict)
    joins: list[Join] = Field(default_factory=list)
    sql_expressions: dict[str, str] = Field(default_factory=dict)
    column_values: dict[str, list[str]] = Field(default_factory=dict)


class ExampleSql(BaseModel):
    question: str
    sql: str


class TrustedAssetParam(BaseModel):
    name: str
    type: str
    required: bool = True


class TrustedAsset(BaseModel):
    name: str
    description: str
    parameters: list[TrustedAssetParam] = Field(default_factory=list)
    sql: str


class Benchmark(BaseModel):
    question: str
    expected_sql: str | None = None


class AgentDefinition(BaseModel):
    id: str
    name: str
    description: str
    tables: list[str]
    knowledge_store: KnowledgeStore = Field(default_factory=KnowledgeStore)
    instructions: str = ""
    example_sql: list[ExampleSql] = Field(default_factory=list)
    trusted_assets: list[TrustedAsset] = Field(default_factory=list)
    benchmarks: list[Benchmark] = Field(default_factory=list)


def load_agent(path: Path, catalog: dict[str, TableMeta]) -> AgentDefinition:
    data = yaml.safe_load(Path(path).read_text(encoding="utf-8"))
    agent = AgentDefinition.model_validate(data)
    missing = [t for t in agent.tables if t not in catalog]
    if missing:
        raise ValueError(f"agent {agent.id}: tables not found in the database: {missing}")
    for asset in agent.trusted_assets:
        declared = {p.name for p in asset.parameters}
        used = {p.strip(":") for p in asset.sql.split() if p.startswith(":")}
        if declared != used:
            raise ValueError(f"trusted asset {asset.name}: parameters {declared} do not match placeholders {used}")
    return agent
```

```python
# src/genie/semantic/context.py
from __future__ import annotations

import re

from genie.agents.definition import AgentDefinition
from genie.backends.base import TableMeta

MAX_TABLES = 8


def _tokens(text: str) -> set[str]:
    words = set(re.findall(r"[a-z0-9_]+", text.lower()))
    cjk = re.findall(r"[一-鿿]", text)
    return words | set(cjk) | {a + b for a, b in zip(cjk, cjk[1:])}


def select_context(agent: AgentDefinition, catalog: dict[str, TableMeta], question: str, max_tables: int = MAX_TABLES) -> str:
    """Pick the tables, columns and examples most related to the question."""
    q = _tokens(question)
    scored: list[tuple[int, str]] = []
    for name in agent.tables:
        meta = catalog[name]
        haystack = " ".join([name, meta.comment or "", *[f"{c.name} {c.comment or ''}" for c in meta.columns]])
        synonyms = " ".join(k for k in agent.knowledge_store.synonyms if k in question)
        scored.append((len(q & _tokens(haystack + " " + synonyms)), name))
    scored.sort(key=lambda s: (-s[0], s[1]))
    chosen = [name for _, name in scored[:max_tables]]
    lines = ["## 可用的表"]
    for name in chosen:
        meta = catalog[name]
        cols = ", ".join(f"{c.name} ({c.data_type}{'，' + c.comment if c.comment else ''})" for c in meta.columns)
        lines.append(f"- {name}：{meta.comment or ''}；列：{cols}")
    ks = agent.knowledge_store
    if ks.joins:
        lines.append("## 表间关系\n" + "\n".join(f"- {j.left} = {j.right}" for j in ks.joins))
    if ks.synonyms:
        lines.append("## 业务词\n" + "\n".join(f"- {k}：{v}" for k, v in ks.synonyms.items()))
    if ks.sql_expressions:
        lines.append("## 指标定义\n" + "\n".join(f"- {k}：{v}" for k, v in ks.sql_expressions.items()))
    if ks.column_values:
        lines.append("## 取值字典\n" + "\n".join(f"- {k}：{', '.join(v)}" for k, v in ks.column_values.items()))
    examples = sorted(agent.example_sql, key=lambda e: -len(q & _tokens(e.question)))[:3]
    if examples:
        lines.append("## 示例 SQL\n" + "\n\n".join(f"问题：{e.question}\n```sql\n{e.sql}\n```" for e in examples))
    if agent.trusted_assets:
        lines.append("## 可信资产\n" + "\n".join(f"- {a.name}：{a.description}" for a in agent.trusted_assets))
    if agent.instructions:
        lines.append("## 业务规则\n" + agent.instructions.strip())
    return "\n".join(lines)
```

```python
# src/genie/agents/registry.py
from __future__ import annotations

from pathlib import Path

from genie.agents.definition import AgentDefinition, load_agent
from genie.backends.base import TableMeta


class AgentRegistry:
    def __init__(self, agents: dict[str, AgentDefinition]) -> None:
        self._agents = agents

    @classmethod
    def load(cls, agents_dir: Path, catalog: dict[str, TableMeta] | None = None) -> "AgentRegistry":
        agents = {}
        for path in sorted(Path(agents_dir).glob("*/agent.yaml")):
            agent = load_agent(path, catalog or {})
            agents[agent.id] = agent
        return cls(agents)

    def list(self) -> list[AgentDefinition]:
        return list(self._agents.values())

    def get(self, agent_id: str) -> AgentDefinition:
        return self._agents[agent_id]
```

`agents/sales/agent.yaml`：按设计文档第 2 节的结构填写，tables 为三张 sales 表，knowledge_store 含同义词（大客户、华东）、join（orders.customer_id = customers.id、orders.product_id = products.id）、sql_expressions（净销售额）、column_values（region、tier、category）；instructions 写「金额一律指净销售额」「时间默认按自然月，数据截至今天」；example_sql 放 3 条；trusted_assets 放 `top_customers`（参数 n）；benchmarks 放 8 条带 `expected_sql` 的题（见 Task 11）。

`src/genie/agents/__init__.py`、`src/genie/semantic/__init__.py`：空文件。

Note: `test_registry_lists_agents` 在没有数据库时调用 `AgentRegistry.load("agents")`，此时 catalog 为空，表校验会跳过（空字典时 `t not in catalog` 会报错）。把 registry 的 `load` 改成：`AgentRegistry.load(agents_dir, catalog)` 必传 catalog，测试里传 `{}` 并让 `load_agent` 仅在 `catalog` 非空时校验表。

**Step 4: Run test to verify it passes**

Run: `uv run pytest tests/test_semantic.py -v`
Expected: PASS

**Step 5: Commit**

```bash
git add src/genie/agents src/genie/semantic agents/sales tests/test_semantic.py
git commit -m "feat: agent 定义、语义层上下文筛选与注册表"
```

---

### Task 6: SQL 工具

**Files:**
- Create: `src/genie/runtime/__init__.py`, `src/genie/runtime/context.py`, `src/genie/tools/__init__.py`, `src/genie/tools/sql_tools.py`
- Test: `tests/test_tools.py`

**Step 1: Write the failing test**

```python
# tests/test_tools.py
import json
from dataclasses import dataclass, field

import pytest
from genie.agents.definition import load_agent
from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import seed_demo_db
from genie.policy.store import PolicyStore
from genie.runtime.context import GenieContext
from genie.tools.sql_tools import build_tools
from langchain.tools import ToolRuntime


@pytest.fixture
def env(tmp_path):
    path = tmp_path / "demo.duckdb"
    seed_demo_db(path)
    backend = DuckDbBackend(path)
    catalog = backend.tables()
    agent = load_agent("agents/sales/agent.yaml", catalog)
    policy = PolicyStore.from_file("config/users.yaml")
    return backend, catalog, agent, policy


def call(tool, context, **kwargs):
    runtime = ToolRuntime(context=context, state={}, tool_call_id="t", config={}, store=None, stream_writer=None, tools=[])
    return tool.func(runtime=runtime, **kwargs)


def test_run_sql_applies_user_policy(env):
    backend, catalog, agent, policy = env
    tools = {t.name: t for t in build_tools(agent, catalog, backend, policy)}
    ctx = GenieContext(agent_id="sales", user_id="bob", mode="chat")
    out = json.loads(call(tools["run_sql"], ctx, sql="SELECT region, phone FROM sales.customers"))
    assert {r["region"] for r in out["rows"]} == {"east"}
    assert {r["phone"] for r in out["rows"]} == {"***"}
    assert ctx.artifacts[-1].sql.startswith("SELECT")


def test_run_sql_rejects_unauthorized_table(env):
    backend, catalog, agent, policy = env
    tools = {t.name: t for t in build_tools(agent, catalog, backend, policy)}
    ctx = GenieContext(agent_id="sales", user_id="bob", mode="chat")
    out = call(tools["run_sql"], ctx, sql="SELECT * FROM sales.customers JOIN hr.salaries ON 1=1")
    assert "not available" in out or "not authorized" in out


def test_describe_table(env):
    backend, catalog, agent, policy = env
    tools = {t.name: t for t in build_tools(agent, catalog, backend, policy)}
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    assert "region" in call(tools["describe_table"], ctx, table="sales.customers")


def test_trusted_asset(env):
    backend, catalog, agent, policy = env
    tools = {t.name: t for t in build_tools(agent, catalog, backend, policy)}
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = json.loads(call(tools["run_trusted_asset"], ctx, name="top_customers", params={"n": 3}))
    assert len(out["rows"]) == 3
```

**Step 2: Run test to verify it fails**

Run: `uv run pytest tests/test_tools.py -v`
Expected: FAIL（模块不存在）。如果 `ToolRuntime` 的构造字段与这里不同，按实际签名调整测试里的构造方式（也可用 `agent.invoke` 的集成测试代替）。

**Step 3: Write minimal implementation**

```python
# src/genie/runtime/context.py
from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any


@dataclass(frozen=True)
class SqlArtifact:
    sql: str
    columns: list[str]
    rows: list[dict[str, Any]]


@dataclass
class GenieContext:
    """Per-invocation context. The API reads `artifacts` after the run."""

    agent_id: str
    user_id: str
    mode: str
    artifacts: list[SqlArtifact] = field(default_factory=list)
```

```python
# src/genie/tools/sql_tools.py
from __future__ import annotations

import json
from typing import Any

import sqlglot
from langchain.tools import ToolRuntime, tool
from sqlglot import exp

from genie.agents.definition import AgentDefinition
from genie.backends.base import SqlBackend, TableMeta
from genie.policy.identity import UnknownUser
from genie.policy.sql_guard import SqlGuard, SqlGuardError
from genie.policy.store import PolicyStore
from genie.runtime.context import GenieContext, SqlArtifact

MAX_ROWS = 1000


def _guard(agent: AgentDefinition, catalog: dict[str, TableMeta], policy: PolicyStore, user_id: str) -> SqlGuard:
    user = policy.user(user_id)
    return SqlGuard(
        catalog={name: [c.name for c in meta.columns] for name, meta in catalog.items()},
        permissions=policy.permissions(user),
        allowed_tables=set(agent.tables),
        max_rows=MAX_ROWS,
    )


def _run(guard: SqlGuard, backend: SqlBackend, sql: str, context: GenieContext) -> str:
    try:
        rewritten = guard.rewrite(sql)
    except SqlGuardError as exc:
        return f"ERROR: {exc}"
    try:
        result = backend.execute(rewritten)
    except TimeoutError as exc:
        return f"ERROR: {exc}"
    except Exception as exc:  # database errors are shown to the model so it can fix the SQL
        return f"ERROR: database rejected the query: {exc}"
    rows = [dict(zip(result.columns, row)) for row in result.rows]
    context.artifacts.append(SqlArtifact(sql=rewritten, columns=result.columns, rows=rows))
    return json.dumps({"sql": rewritten, "columns": result.columns, "rows": rows, "row_count": len(rows)}, ensure_ascii=False, default=str)


def build_tools(agent: AgentDefinition, catalog: dict[str, TableMeta], backend: SqlBackend, policy: PolicyStore) -> list:
    @tool
    def describe_table(table: str, runtime: ToolRuntime[GenieContext]) -> str:
        """Return columns, types and comments of one table. Use a schema-qualified name."""
        meta = catalog.get(table)
        if meta is None or table not in agent.tables:
            return f"ERROR: unknown table {table}; available: {', '.join(agent.tables)}"
        return "\n".join(f"{c.name}\t{c.data_type}\t{c.comment or ''}" for c in meta.columns)

    @tool
    def run_sql(sql: str, runtime: ToolRuntime[GenieContext]) -> str:
        """Execute one read-only SELECT and return the rows. Always schema-qualify table names."""
        try:
            guard = _guard(agent, catalog, policy, runtime.context.user_id)
        except UnknownUser:
            return "ERROR: unknown user"
        return _run(guard, backend, sql, runtime.context)

    @tool
    def run_trusted_asset(name: str, params: dict[str, Any], runtime: ToolRuntime[GenieContext]) -> str:
        """Run a verified, parameterized query by its name."""
        asset = next((a for a in agent.trusted_assets if a.name == name), None)
        if asset is None:
            return f"ERROR: unknown trusted asset {name}"
        tree = sqlglot.parse_one(asset.sql, read="duckdb")
        declared = {p.name for p in asset.parameters}
        if set(params) - declared:
            return f"ERROR: unknown parameters {sorted(set(params) - declared)}"
        for placeholder in list(tree.find_all(exp.Placeholder)):
            key = placeholder.name
            if key not in params:
                return f"ERROR: missing parameter {key}"
            placeholder.replace(exp.convert(params[key]))
        try:
            guard = _guard(agent, catalog, policy, runtime.context.user_id)
        except UnknownUser:
            return "ERROR: unknown user"
        return _run(guard, backend, tree.sql(dialect="duckdb"), runtime.context)

    return [describe_table, run_sql, run_trusted_asset]
```

`src/genie/runtime/__init__.py`、`src/genie/tools/__init__.py`：空文件。

**Step 4: Run test to verify it passes**

Run: `uv run pytest tests/test_tools.py -v`
Expected: PASS

**Step 5: Commit**

```bash
git add src/genie/runtime src/genie/tools tests/test_tools.py
git commit -m "feat: SQL 工具（describe_table、run_sql、run_trusted_asset）"
```

---

### Task 7: 运行时装配与两种模式

**Files:**
- Create: `src/genie/runtime/prompts.py`, `src/genie/runtime/builder.py`, `src/genie/runtime/services.py`
- Create: `tests/fake_model.py`, `tests/test_runtime.py`

**Step 1: Write the failing test**

```python
# tests/fake_model.py
from typing import Any

from langchain_core.language_models import BaseChatModel
from langchain_core.messages import AIMessage
from langchain_core.outputs import ChatGeneration, ChatResult


class ScriptedChatModel(BaseChatModel):
    """Replays a fixed list of AIMessages and records the tools it was bound to."""

    replies: list[AIMessage] = []
    seen_tools: list[list[str]] = []

    def _generate(self, messages, stop=None, run_manager=None, **kwargs) -> ChatResult:
        return ChatResult(generations=[ChatGeneration(message=self.replies.pop(0))])

    def bind_tools(self, tools, **kwargs):
        self.seen_tools.append([getattr(t, "name", str(t)) for t in tools])
        return self

    @property
    def _llm_type(self) -> str:
        return "scripted"
```

```python
# tests/test_runtime.py
import json
from langchain_core.messages import AIMessage
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from tests.fake_model import ScriptedChatModel


def test_chat_mode_runs_sql_and_returns_answer(env):
    model = ScriptedChatModel(replies=[
        AIMessage(content="", tool_calls=[{"name": "run_sql", "args": {"sql": "SELECT region, COUNT(*) AS n FROM sales.customers GROUP BY 1"}, "id": "c1"}]),
        AIMessage(content="查询完成"),
    ])
    agent = build_agent(env.agent, "chat", env.services, model=model)
    ctx = GenieContext(agent_id="sales", user_id="alice", mode="chat")
    out = agent.invoke({"messages": [{"role": "user", "content": "各地区客户数"}]}, {"configurable": {"thread_id": "t1"}}, context=ctx)
    assert out["messages"][-1].content == "查询完成"
    assert ctx.artifacts and ctx.artifacts[0].columns == ["region", "n"]


def test_model_only_sees_genie_tools(env):
    model = ScriptedChatModel(replies=[AIMessage(content="ok")])
    agent = build_agent(env.agent, "chat", env.services, model=model)
    agent.invoke({"messages": [{"role": "user", "content": "hi"}]}, {"configurable": {"thread_id": "t2"}}, context=GenieContext("sales", "alice", "chat"))
    assert model.seen_tools[0] == ["describe_table", "run_sql", "run_trusted_asset"]


def test_agent_mode_uses_research_prompt(env):
    model = ScriptedChatModel(replies=[AIMessage(content="报告")])
    agent = build_agent(env.agent, "agent", env.services, model=model)
    out = agent.invoke({"messages": [{"role": "user", "content": "为什么华东销售额下降"}]}, {"configurable": {"thread_id": "t3"}}, context=GenieContext("sales", "alice", "agent"))
    system = out["messages"][0].content
    assert "研究" in system and "假设" in system
```

`tests/conftest.py` 提供 `env` fixture（backend、catalog、agent、policy、services），与 Task 6 的 `env` 相同，外加 `Services` 实例。

**Step 2: Run test to verify it fails**

Run: `uv run pytest tests/test_runtime.py -v`
Expected: FAIL（模块不存在）

**Step 3: Write minimal implementation**

```python
# src/genie/runtime/services.py
from __future__ import annotations

from dataclasses import dataclass

from genie.backends.base import SqlBackend, TableMeta
from genie.config.settings import Settings
from genie.policy.store import PolicyStore


@dataclass
class Services:
    settings: Settings
    backend: SqlBackend
    catalog: dict[str, TableMeta]
    policy: PolicyStore
```

```python
# src/genie/runtime/prompts.py
from genie.agents.definition import AgentDefinition

CHAT_RULES = """
你是一个数据问数 agent。规则：
1. 先根据上下文想清楚，再写一条只读的 SELECT；表名必须带 schema。
2. 用 run_sql 执行；出错时根据错误信息修正后重试。
3. 最终回答给出 SQL 和结果表，不要解读结果，也不要给建议。
4. 问题有歧义时先向用户反问，不要猜。
"""

AGENT_MODE_RULES = """
你是一个数据分析 agent，采用研究方式回答复杂问题：
1. 把问题拆成子问题，提出假设。
2. 跑多条 SQL 收集证据，根据结果迭代。
3. 最后输出报告：结论、支撑的 SQL 与表、图表或表格。
4. 表名必须带 schema；只允许只读查询。
"""


def system_prompt(agent: AgentDefinition, mode: str, context_block: str) -> str:
    rules = AGENT_MODE_RULES if mode == "agent" else CHAT_RULES
    return f"你是「{agent.name}」。{agent.description}\n\n{rules}\n\n{context_block}"
```

```python
# src/genie/runtime/builder.py
from __future__ import annotations

from typing import Any, Callable

from deepagents import create_deep_agent
from langchain.agents.middleware import ToolCallLimitMiddleware
from langchain.agents.middleware.types import AgentMiddleware, ModelRequest, ModelResponse
from langchain_core.language_models import BaseChatModel

from genie.agents.definition import AgentDefinition
from genie.runtime.context import GenieContext
from genie.runtime.prompts import system_prompt
from genie.runtime.services import Services
from genie.semantic.context import select_context
from genie.tools.sql_tools import build_tools

BUILTIN_FILE_TOOLS = ["ls", "read_file", "write_file", "edit_file", "glob", "grep", "execute"]


class ExcludeTools(AgentMiddleware):
    """Hide Deep Agents' built-in file and shell tools from the model."""

    def __init__(self, names: list[str]) -> None:
        self.names = set(names)

    def wrap_model_call(self, request: ModelRequest, handler: Callable[[ModelRequest], ModelResponse]) -> ModelResponse:
        kept = [t for t in request.tools if getattr(t, "name", None) not in self.names]
        return handler(request.override(tools=kept))


def build_agent(agent: AgentDefinition, mode: str, services: Services, model: BaseChatModel, checkpointer: Any = None):
    if mode not in ("chat", "agent"):
        raise ValueError(f"unknown mode {mode}")
    limit = services.settings.chat_tool_limit if mode == "chat" else services.settings.agent_mode_tool_limit
    prompt = system_prompt(agent, mode, select_context(agent, services.catalog, question=""))
    return create_deep_agent(
        model=model,
        tools=build_tools(agent, services.catalog, services.backend, services.policy),
        system_prompt=prompt,
        context_schema=GenieContext,
        checkpointer=checkpointer,
        middleware=[ExcludeTools(BUILTIN_FILE_TOOLS), ToolCallLimitMiddleware(run_limit=limit)],
        name=f"{agent.id}-{mode}",
    )
```

Note: `select_context` needs the question to rank tables; the agent is compiled once and reused across questions, so the first version compiles with an empty question, which makes it include all tables (≤ 8). Per-question ranking can be added later by rebuilding the prompt per turn via middleware. Record this as a known simplification.

**Step 4: Run test to verify it passes**

Run: `uv run pytest tests/test_runtime.py -v`
Expected: PASS。若 `test_model_only_sees_genie_tools` 失败，说明 `ExcludeTools` 在中间件栈里的位置早于文件工具注入，调整顺序或改用 deepagents 的公开排除机制。

**Step 5: Commit**

```bash
git add src/genie/runtime tests
git commit -m "feat: deep agent 装配与 Chat/Agent 两种模式"
```

---

### Task 8: 评测运行器

**Files:**
- Create: `src/genie/evals/__init__.py`, `src/genie/evals/runner.py`
- Test: `tests/test_evals.py`

**Step 1: Write the failing test**

```python
# tests/test_evals.py
from genie.evals.runner import compare_results


def test_compare_ignores_row_order_and_column_names():
    assert compare_results((["a", "b"], [(1, 2), (3, 4)]), (["x", "y"], [(3, 4), (1, 2)]))


def test_compare_detects_difference():
    assert not compare_results((["a"], [(1,)]), (["a"], [(2,)]))
```

**Step 2: Run test to verify it fails**

Run: `uv run pytest tests/test_evals.py -v`
Expected: FAIL

**Step 3: Write minimal implementation**

```python
# src/genie/evals/runner.py
from __future__ import annotations

import json
from dataclasses import asdict, dataclass

from langchain_core.language_models import BaseChatModel
from langchain_core.messages import AIMessage

from genie.agents.definition import AgentDefinition
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services
from genie.tools.sql_tools import _guard


@dataclass
class BenchmarkResult:
    question: str
    passed: bool
    generated_sql: str | None
    detail: str


def compare_results(actual: tuple[list[str], list[tuple]], expected: tuple[list[str], list[tuple]]) -> bool:
    """Same rows, ignoring row order and column names."""
    return sorted(map(repr, actual[1])) == sorted(map(repr, expected[1]))


def run_benchmarks(agent: AgentDefinition, services: Services, model: BaseChatModel, user_id: str = "alice") -> list[BenchmarkResult]:
    results: list[BenchmarkResult] = []
    guard = _guard(agent, services.catalog, services.policy, user_id)
    for i, bench in enumerate(agent.benchmarks):
        compiled = build_agent(agent, "chat", services, model=model)
        ctx = GenieContext(agent_id=agent.id, user_id=user_id, mode="chat")
        compiled.invoke({"messages": [{"role": "user", "content": bench.question}]}, {"configurable": {"thread_id": f"eval-{i}"}}, context=ctx)
        if not ctx.artifacts:
            results.append(BenchmarkResult(bench.question, False, None, "no SQL was executed"))
            continue
        actual = ctx.artifacts[-1]
        if bench.expected_sql is None:
            results.append(BenchmarkResult(bench.question, False, actual.sql, "no expected_sql; LLM judge not configured"))
            continue
        expected = services.backend.execute(guard.rewrite(bench.expected_sql))
        passed = compare_results((actual.columns, [tuple(r.values()) for r in actual.rows]), (expected.columns, expected.rows))
        results.append(BenchmarkResult(bench.question, passed, actual.sql, "result sets match" if passed else "result sets differ"))
    return results


def report(results: list[BenchmarkResult]) -> str:
    accuracy = sum(r.passed for r in results) / len(results) if results else 0.0
    lines = [f"{'PASS' if r.passed else 'FAIL'}  {r.question}  ({r.detail})" for r in results]
    lines.append(f"accuracy: {accuracy:.0%} ({sum(r.passed for r in results)}/{len(results)})")
    return "\n".join(lines)
```

LLM judge：没有 `expected_sql` 的题留到后续；第一版 benchmark 全部带 `expected_sql`。

**Step 4: Run test to verify it passes**

Run: `uv run pytest tests/test_evals.py -v`
Expected: PASS

**Step 5: Commit**

```bash
git add src/genie/evals tests/test_evals.py
git commit -m "feat: benchmark 评测运行器"
```

---

### Task 9: CLI

**Files:**
- Create: `src/genie/cli.py`
- Test: `tests/test_cli.py`

**Step 1: Write the failing test**

```python
# tests/test_cli.py
from typer.testing import CliRunner
from genie.cli import app

runner = CliRunner()


def test_agents_command_lists_sales(monkeypatch, tmp_path):
    monkeypatch.setenv("MINIMAX_API_KEY", "k")
    result = runner.invoke(app, ["agents"])
    assert result.exit_code == 0
    assert "sales" in result.stdout
```

**Step 2: Run test to verify it fails**

Run: `uv run pytest tests/test_cli.py -v`
Expected: FAIL

**Step 3: Write minimal implementation**

```python
# src/genie/cli.py
from __future__ import annotations

import json
from pathlib import Path

import typer
import uvicorn

from genie.agents.registry import AgentRegistry
from genie.backends.duckdb_backend import DuckDbBackend
from genie.backends.seed import seed_demo_db
from genie.config.models import build_model
from genie.config.settings import load_settings
from genie.evals.runner import report, run_benchmarks
from genie.policy.store import PolicyStore
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services

app = typer.Typer(help="Genie development CLI")


def _services() -> Services:
    settings = load_settings()
    backend = DuckDbBackend(settings.db_path, timeout_s=settings.query_timeout_s)
    return Services(settings=settings, backend=backend, catalog=backend.tables(), policy=PolicyStore.from_file(settings.users_file))


@app.command()
def seed() -> None:
    """Create the demo DuckDB database."""
    path = load_settings().db_path
    seed_demo_db(path)
    typer.echo(f"seeded {path}")


@app.command("agents")
def list_agents() -> None:
    """List registered Genie Agents."""
    services = _services()
    for agent in AgentRegistry.load(services.settings.agents_dir, services.catalog).list():
        typer.echo(f"{agent.id}\t{agent.name}\t{agent.description}")


@app.command()
def ask(agent_id: str, question: str, user: str = "alice") -> None:
    """Run one Chat mode question in the terminal."""
    services = _services()
    agent = AgentRegistry.load(services.settings.agents_dir, services.catalog).get(agent_id)
    compiled = build_agent(agent, "chat", services, model=build_model(services.settings))
    ctx = GenieContext(agent_id=agent_id, user_id=user, mode="chat")
    out = compiled.invoke({"messages": [{"role": "user", "content": question}]}, {"configurable": {"thread_id": "cli"}}, context=ctx)
    typer.echo(out["messages"][-1].content)
    for artifact in ctx.artifacts:
        typer.echo(artifact.sql)
        typer.echo(json.dumps(artifact.rows[:20], ensure_ascii=False, default=str))


@app.command()
def evaluate(agent_id: str, min_accuracy: float = 0.0) -> None:
    """Run the agent's benchmarks and print accuracy."""
    services = _services()
    agent = AgentRegistry.load(services.settings.agents_dir, services.catalog).get(agent_id)
    results = run_benchmarks(agent, services, build_model(services.settings))
    typer.echo(report(results))
    accuracy = sum(r.passed for r in results) / len(results) if results else 0.0
    if accuracy < min_accuracy:
        raise typer.Exit(code=1)


@app.command()
def serve(host: str = "127.0.0.1", port: int = 8000) -> None:
    """Start the HTTP API."""
    from genie.api.app import create_app
    uvicorn.run(create_app(_services()), host=host, port=port)


if __name__ == "__main__":
    app()
```

**Step 4: Run test to verify it passes**

Run: `uv run pytest tests/test_cli.py -v`
Expected: PASS（`agents` 命令在数据库不存在时会报错，测试前先 `uv run genie seed`，或在 fixture 里 seed 到临时目录）

**Step 5: Commit**

```bash
git add src/genie/cli.py tests/test_cli.py
git commit -m "feat: 开发用 CLI"
```

---

### Task 10: HTTP API

**Files:**
- Create: `src/genie/api/__init__.py`, `src/genie/api/app.py`
- Test: `tests/test_api.py`

**Step 1: Write the failing test**

```python
# tests/test_api.py
import time
from fastapi.testclient import TestClient
from langchain_core.messages import AIMessage
from tests.fake_model import ScriptedChatModel


def client(env, replies):
    from genie.api.app import create_app
    model = ScriptedChatModel(replies=replies)
    return TestClient(create_app(env.services, model_factory=lambda _s: model))


def test_unknown_user_is_401(env):
    c = client(env, [])
    assert c.get("/api/v1/agents", headers={"X-User-Id": "mallory"}).status_code == 401


def test_chat_conversation_flow(env):
    c = client(env, [
        AIMessage(content="", tool_calls=[{"name": "run_sql", "args": {"sql": "SELECT COUNT(*) AS n FROM sales.orders"}, "id": "c1"}]),
        AIMessage(content="共 800 笔"),
    ])
    h = {"X-User-Id": "alice"}
    started = c.post("/api/v1/agents/sales/conversations", json={"question": "有多少订单"}, headers=h).json()
    for _ in range(50):
        msg = c.get(f"/api/v1/agents/sales/conversations/{started['conversation_id']}/messages/{started['message_id']}", headers=h).json()
        if msg["status"] != "RUNNING":
            break
        time.sleep(0.05)
    assert msg["status"] == "COMPLETED"
    assert msg["rows"] == [{"n": 800}]
    assert msg["sql"].startswith("SELECT")


def test_agent_mode_streams_events(env):
    c = client(env, [AIMessage(content="报告")])
    with c.stream("POST", "/api/v1/agents/sales/agent-mode", json={"question": "分析"}, headers={"X-User-Id": "alice"}) as r:
        body = "".join(r.iter_text())
    assert "event: text" in body and "event: done" in body
```

**Step 2: Run test to verify it fails**

Run: `uv run pytest tests/test_api.py -v`
Expected: FAIL

**Step 3: Write minimal implementation**

```python
# src/genie/api/app.py
from __future__ import annotations

import asyncio
import json
import uuid
from typing import Callable

from fastapi import Depends, FastAPI, Header, HTTPException
from fastapi.responses import StreamingResponse
from langchain_core.messages import AIMessage
from pydantic import BaseModel

from genie.agents.registry import AgentRegistry
from genie.config.models import build_model
from genie.policy.identity import UnknownUser
from genie.runtime.builder import build_agent
from genie.runtime.context import GenieContext
from genie.runtime.services import Services


class Question(BaseModel):
    question: str


def create_app(services: Services, model_factory: Callable | None = None) -> FastAPI:
    app = FastAPI(title="Genie")
    registry = AgentRegistry.load(services.settings.agents_dir, services.catalog)
    make_model = model_factory or (lambda s: build_model(s))
    messages: dict[str, dict] = {}

    def current_user(x_user_id: str = Header(...)):
        try:
            return services.policy.user(x_user_id)
        except UnknownUser:
            raise HTTPException(status_code=401, detail={"code": "UNKNOWN_USER", "message": "unknown user"})

    def get_agent(agent_id: str, user):
        agent = registry.get(agent_id)
        if not any(services.policy.permissions(user).allows(t) for t in agent.tables):
            raise HTTPException(status_code=403, detail={"code": "FORBIDDEN", "message": "no access to this agent"})
        return agent

    @app.get("/api/v1/agents")
    def list_agents(user=Depends(current_user)):
        perms = services.policy.permissions(user)
        return [{"id": a.id, "name": a.name, "description": a.description} for a in registry.list() if any(perms.allows(t) for t in a.tables)]

    @app.post("/api/v1/agents/{agent_id}/conversations")
    async def start_conversation(agent_id: str, body: Question, user=Depends(current_user)):
        agent = get_agent(agent_id, user)
        conversation_id, message_id = uuid.uuid4().hex, uuid.uuid4().hex
        messages[message_id] = {"status": "RUNNING", "sql": None, "columns": [], "rows": [], "text": None, "error": None}
        ctx = GenieContext(agent_id=agent_id, user_id=user.user_id, mode="chat")

        async def run():
            try:
                compiled = build_agent(agent, "chat", services, model=make_model(services.settings))
                out = await asyncio.to_thread(compiled.invoke, {"messages": [{"role": "user", "content": body.question}]}, {"configurable": {"thread_id": conversation_id}}, context=ctx)
                last = out["messages"][-1]
                artifact = ctx.artifacts[-1] if ctx.artifacts else None
                messages[message_id].update(status="COMPLETED", text=last.content, sql=artifact.sql if artifact else None, columns=artifact.columns if artifact else [], rows=artifact.rows if artifact else [])
            except Exception as exc:
                messages[message_id].update(status="FAILED", error=str(exc))

        asyncio.create_task(run())
        return {"conversation_id": conversation_id, "message_id": message_id, "status": "RUNNING"}

    @app.get("/api/v1/agents/{agent_id}/conversations/{conversation_id}/messages/{message_id}")
    def get_message(agent_id: str, conversation_id: str, message_id: str, user=Depends(current_user)):
        get_agent(agent_id, user)
        message = messages.get(message_id)
        if message is None:
            raise HTTPException(status_code=404, detail={"code": "NOT_FOUND", "message": "unknown message"})
        return message

    @app.post("/api/v1/agents/{agent_id}/agent-mode")
    async def agent_mode(agent_id: str, body: Question, user=Depends(current_user)):
        agent = get_agent(agent_id, user)
        compiled = build_agent(agent, "agent", services, model=make_model(services.settings))

        async def events():
            ctx = GenieContext(agent_id=agent_id, user_id=user.user_id, mode="agent")
            seen = 0
            for chunk in compiled.stream({"messages": [{"role": "user", "content": body.question}]}, {"configurable": {"thread_id": uuid.uuid4().hex}}, context=ctx, stream_mode="messages"):
                message = chunk[0]
                if isinstance(message, AIMessage) and message.content:
                    yield f"event: text\ndata: {json.dumps({'text': message.content}, ensure_ascii=False)}\n\n"
                while seen < len(ctx.artifacts):
                    a = ctx.artifacts[seen]
                    seen += 1
                    yield f"event: sql_result\ndata: {json.dumps({'sql': a.sql, 'columns': a.columns, 'rows': a.rows}, ensure_ascii=False, default=str)}\n\n"
            yield "event: done\ndata: {}\n\n"

        return StreamingResponse(events(), media_type="text/event-stream")

    return app
```

**Step 4: Run test to verify it passes**

Run: `uv run pytest tests/test_api.py -v`
Expected: PASS。`asyncio.to_thread(compiled.invoke, ..., context=ctx)` 的关键字参数需要包一层 lambda 或 `functools.partial`。

**Step 5: Commit**

```bash
git add src/genie/api tests/test_api.py
git commit -m "feat: HTTP API（会话轮询与 Agent mode SSE）"
```

---

### Task 11: Genie One 路由与 Genie Code 占位

**Files:**
- Create: `src/genie/one/__init__.py`, `src/genie/one/router.py`, `src/genie/code/__init__.py`, `src/genie/code/README.md`
- Modify: `src/genie/api/app.py`（加 `POST /api/v1/one/ask`）
- Test: `tests/test_one.py`

**Step 1: Write the failing test**

```python
# tests/test_one.py
from langchain_core.messages import AIMessage
from tests.fake_model import ScriptedChatModel


def test_router_delegates_to_agent(env):
    from genie.one.router import build_router
    model = ScriptedChatModel(replies=[
        AIMessage(content="", tool_calls=[{"name": "task", "args": {"description": "上月华东销售额", "subagent_type": "sales"}, "id": "c1"}]),
        AIMessage(content="汇总答案"),
    ])
    router = build_router(env.services, model=model, user_id="alice")
    out = router.invoke({"messages": [{"role": "user", "content": "上月华东销售额"}]}, {"configurable": {"thread_id": "one"}})
    assert out["messages"][-1].content == "汇总答案"
```

**Step 2: Run test to verify it fails**

Run: `uv run pytest tests/test_one.py -v`
Expected: FAIL

**Step 3: Write minimal implementation**

```python
# src/genie/one/router.py
from __future__ import annotations

from deepagents import create_deep_agent
from langchain_core.language_models import BaseChatModel

from genie.agents.registry import AgentRegistry
from genie.runtime.builder import build_agent
from genie.runtime.services import Services

ROUTER_PROMPT = """
你是 Genie One，用户用自然语言提问，你负责找到最合适的 Genie Agent 并委派给它。
规则：按 agent 的描述选择；用 task 工具委派；把结果汇总成答案，并标明用了哪个 agent。
"""


def build_router(services: Services, model: BaseChatModel, user_id: str):
    registry = AgentRegistry.load(services.settings.agents_dir, services.catalog)
    perms = services.policy.permissions(services.policy.user(user_id))
    subagents = []
    for agent in registry.list():
        if not any(perms.allows(t) for t in agent.tables):
            continue
        compiled = build_agent(agent, "chat", services, model=model)
        subagents.append({"name": agent.id, "description": agent.description, "runnable": compiled})
    return create_deep_agent(model=model, system_prompt=ROUTER_PROMPT, subagents=subagents, name="genie-one")
```

先查 deepagents 0.7.56 里 `CompiledSubAgent` 的字段（`libs/deepagents/deepagents/middleware/subagents.py`），按实际形状组装；子 agent 拿不到 `GenieContext` 时，改为在编译时把用户身份固化进工具（或给路由 agent 也传 `context_schema`）。

`src/genie/code/README.md`：说明 Genie Code 对应 `deepagents-code`（`dcode`）产品线，本轮不实现；列出将来要接的：仓库上下文、Unity Catalog 式元数据、工具审批。

**Step 4: Run test to verify it passes**

Run: `uv run pytest tests/test_one.py -v`
Expected: PASS

**Step 5: Commit**

```bash
git add src/genie/one src/genie/code src/genie/api tests/test_one.py
git commit -m "feat: Genie One 路由与 Genie Code 占位"
```

---

### Task 12: README 与端到端验收

**Files:**
- Create: `README.md`

**Step 1: 写 README**

内容：项目简介（三个产品与本轮范围）、目录结构、快速开始（`uv sync`、`cp .env.example .env`、`uv run genie seed`、`uv run genie agents`、`uv run genie ask sales "上月华东销售额"`、`uv run genie evaluate sales`、`uv run genie serve`）、API 端点表、演示用户（alice/bob/carol）、设计文档与评估报告链接、已知限制（按问题动态筛选上下文未做、LLM judge 未做、内存会话、演示级身份）。

**Step 2: 全量测试**

Run: `uv run pytest -v`
Expected: 全部 PASS

**Step 3: 端到端验收（真实模型，消耗少量额度）**

```bash
uv run genie seed
uv run genie ask sales "上月华东销售额是多少" --user alice
uv run genie ask sales "上月华东销售额是多少" --user bob
uv run genie evaluate sales
uv run genie serve &
curl -s -X POST localhost:8000/api/v1/agents/sales/conversations -H 'X-User-Id: alice' -H 'Content-Type: application/json' -d '{"question":"各地区客户数"}'
```

Expected：

1. alice 的回答带 SQL 和结果。
2. bob 的结果只含 east 的行；`SELECT * FROM sales.customers` 的 phone 为 `***`。
3. `evaluate` 输出准确率（首轮不要求 100%，记录实际数字）。
4. API 返回 `conversation_id` 和 `message_id`，轮询得到 `COMPLETED`。

**Step 4: Commit**

```bash
git add README.md
git commit -m "docs: README 与验收说明"
```

---

## 验收清单

- [ ] `uv run pytest` 全绿
- [ ] alice / bob 的行过滤与列掩码在真实模型调用下生效
- [ ] 越权表被 guard 拒绝
- [ ] `genie evaluate sales` 输出准确率
- [ ] API 轮询与 SSE 两条路径可用
- [ ] `.env` 未被 git 跟踪
