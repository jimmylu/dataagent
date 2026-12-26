from __future__ import annotations

import itertools
import re

from genie.agents.definition import AgentDefinition
from genie.backends.base import TableMeta

MAX_TABLES = 8
MAX_EXAMPLES = 3


def _tokens(text: str) -> set[str]:
    """Latin words plus Chinese characters and character bigrams."""
    words = set(re.findall(r"[a-z0-9_]+", text.lower()))
    cjk = re.findall(r"[一-鿿]", text)
    return words | set(cjk) | {a + b for a, b in itertools.pairwise(cjk)}


def _table_text(name: str, meta: TableMeta, agent: AgentDefinition) -> str:
    columns = " ".join(f"{c.name} {c.comment or ''}" for c in meta.columns)
    synonyms = " ".join(f"{k} {v}" for k, v in agent.knowledge_store.synonyms.items())
    return f"{name} {meta.comment or ''} {columns} {synonyms}"


def select_context(
    agent: AgentDefinition,
    catalog: dict[str, TableMeta],
    question: str,
    max_tables: int = MAX_TABLES,
) -> str:
    """Build the semantic-layer block: the tables, terms and examples relevant to a question.

    With an empty question nothing is ranked out, so every table up to the cap
    is included.
    """
    question_tokens = _tokens(question)
    scored = sorted(
        (
            (len(question_tokens & _tokens(_table_text(name, catalog[name], agent))), name)
            for name in agent.tables
        ),
        key=lambda item: (-item[0], item[1]),
    )
    chosen = [name for _, name in scored[:max_tables]]
    chosen_set = set(chosen)

    lines = ["## 可用的表"]
    for name in chosen:
        meta = catalog[name]
        columns = ", ".join(
            f"{c.name} ({c.data_type}{'，' + c.comment if c.comment else ''})"
            for c in meta.columns
        )
        lines.append(f"- {name}：{meta.comment or ''}；列：{columns}")

    store = agent.knowledge_store
    joins = [j for j in store.joins if _join_tables(j, chosen_set)]
    if joins:
        lines.append("## 表间关系\n" + "\n".join(f"- {j.left} = {j.right}" for j in joins))
    if store.synonyms:
        lines.append(
            "## 业务词\n" + "\n".join(f"- {k}：{v}" for k, v in store.synonyms.items())
        )
    if store.sql_expressions:
        lines.append(
            "## 指标定义\n" + "\n".join(f"- {k}：{v}" for k, v in store.sql_expressions.items())
        )
    if store.column_values:
        lines.append(
            "## 取值字典\n"
            + "\n".join(f"- {k}：{', '.join(v)}" for k, v in store.column_values.items())
        )
    examples = sorted(
        agent.example_sql, key=lambda e: -len(question_tokens & _tokens(e.question))
    )[:MAX_EXAMPLES]
    if examples:
        lines.append(
            "## 示例 SQL\n"
            + "\n\n".join(
                f"问题：{e.question}\n```sql\n{e.sql.strip()}\n```" for e in examples
            )
        )
    if agent.trusted_assets:
        lines.append(
            "## 可信资产\n"
            + "\n".join(f"- {a.name}：{a.description}" for a in agent.trusted_assets)
        )
    if agent.instructions:
        lines.append("## 业务规则\n" + agent.instructions.strip())
    return "\n".join(lines)


def _join_tables(join, chosen: set[str]) -> bool:
    """Keep a join only when both sides' tables are in the chosen set."""
    return all(
        any(side == table or side.startswith(table + ".") for table in chosen)
        for side in (join.left, join.right)
    )
