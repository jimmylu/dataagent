"""Snapshot identity for a seeded DuckDB database.

The sha256 of a ``.duckdb`` file is **not** a snapshot identity and must never
be used as one: the file header carries a checksum and a randomly generated
library identifier, and the catalog blocks carry their own checksums, so two
databases with byte-identical data pages still differ in their first ~13 KB.
The file hash also moves with the duckdb storage version.

What identifies a snapshot here is the logical content:

* :func:`logical_digest` — tables and views, their column types, order and
  comments, and every row (sorted by all columns), hashed with sha256. It is
  independent of the file bytes, of the file layout and of the duckdb storage
  version. It does not cover constraints, indexes or sequences.
* :func:`export_digest` — the alternative: ``EXPORT DATABASE`` to a directory
  (``schema.sql`` + one CSV per table) and a hash of that directory, so a
  snapshot can be read and diffed by a human.

Both pin the DuckDB session timezone to UTC so timestamp values are stable,
and both depend on the date anchor the data was generated with; pin it (see
:func:`genie.backends.seed.resolve_as_of`) before comparing digests.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import tempfile
from pathlib import Path

import duckdb

__all__ = ["export_digest", "logical_digest", "main"]

# load.sql repeats the absolute path of the export directory; the path says
# where a run happened, not what the data is, so it is normalised away.
_EXPORT_PATH_PLACEHOLDER = "<export>"


def _quote(identifier: str) -> str:
    return '"' + identifier.replace('"', '""') + '"'


def _cell(value: object) -> str:
    """A canonical text form of one value, tagged with its Python type."""
    if value is None:
        return "NULL"
    return f"{type(value).__name__}:{value!r}"


def logical_digest(db_path: Path | str) -> str:
    """The sha256 of the logical content of the database at ``db_path``.

    Covers tables and views (names and comments), their column names, types
    and comments, and every row. Column order is part of the identity
    (columns are read in ``column_index`` order); row order is not (rows are
    sorted with ``ORDER BY ALL``). Constraints, indexes and sequences are not
    covered.

    The connection sets ``TimeZone='UTC'`` so ``TIMESTAMPTZ`` values render
    with a stable offset. Every row is loaded with ``fetchall()``, so this is
    for the demo database and other small snapshots, not for large databases.
    """
    con = duckdb.connect(str(db_path), read_only=True)
    try:
        con.execute("SET TimeZone='UTC'")
        digest = hashlib.sha256(b"genie-logical-digest-v2\n")
        tables = con.execute(
            "SELECT schema_name, table_name, comment FROM duckdb_tables() ORDER BY 1, 2"
        ).fetchall()
        for schema, table, comment in tables:
            digest.update(f"table {_quote(schema)}.{_quote(table)} comment={comment!r}\n".encode())
            columns = con.execute(
                "SELECT column_name, data_type, comment FROM duckdb_columns() "
                "WHERE schema_name = ? AND table_name = ? ORDER BY column_index",
                [schema, table],
            ).fetchall()
            for name, data_type, column_comment in columns:
                digest.update(
                    f"column {_quote(name)} {data_type} comment={column_comment!r}\n".encode()
                )
            rows = con.execute(
                f"SELECT * FROM {_quote(schema)}.{_quote(table)} ORDER BY ALL"
            ).fetchall()
            digest.update(f"rows {len(rows)}\n".encode())
            for row in rows:
                line = json.dumps([_cell(value) for value in row], ensure_ascii=False)
                digest.update(line.encode() + b"\n")
        views = con.execute(
            "SELECT schema_name, view_name, comment FROM duckdb_views() "
            "WHERE NOT internal ORDER BY 1, 2"
        ).fetchall()
        for schema, view, comment in views:
            digest.update(f"view {_quote(schema)}.{_quote(view)} comment={comment!r}\n".encode())
            columns = con.execute(
                "SELECT column_name, data_type, comment FROM duckdb_columns() "
                "WHERE schema_name = ? AND table_name = ? ORDER BY column_index",
                [schema, view],
            ).fetchall()
            for name, data_type, column_comment in columns:
                digest.update(
                    f"column {_quote(name)} {data_type} comment={column_comment!r}\n".encode()
                )
            rows = con.execute(
                f"SELECT * FROM {_quote(schema)}.{_quote(view)} ORDER BY ALL"
            ).fetchall()
            digest.update(f"rows {len(rows)}\n".encode())
            for row in rows:
                line = json.dumps([_cell(value) for value in row], ensure_ascii=False)
                digest.update(line.encode() + b"\n")
        return digest.hexdigest()
    finally:
        con.close()


def export_digest(db_path: Path | str, into: Path | str | None = None) -> str:
    """The sha256 of ``EXPORT DATABASE`` output for the database at ``db_path``.

    Without ``into`` the export goes to a temporary directory that is removed
    again; pass a directory to keep the files for inspection or for a diff.
    ``into`` must be an empty directory (or not exist yet): a non-empty
    directory is rejected so stale files cannot leak into the digest. Single
    quotes in the path are SQL-escaped, and the session timezone is pinned to
    UTC so timestamp values export deterministically.
    """
    db_path = Path(db_path)
    if into is None:
        with tempfile.TemporaryDirectory(prefix="genie-export-") as temp:
            return _export_digest(db_path, Path(temp))
    return _export_digest(db_path, Path(into))


def _export_digest(db_path: Path, directory: Path) -> str:
    directory = directory.resolve()
    if directory.exists():
        if not directory.is_dir():
            raise ValueError(f"export target is not a directory: {directory}")
        if any(directory.iterdir()):
            raise ValueError(f"export directory must be empty: {directory}")
    else:
        directory.mkdir(parents=True)
    con = duckdb.connect(str(db_path), read_only=True)
    try:
        con.execute("SET TimeZone='UTC'")
        sql_path = directory.as_posix().replace("'", "''")
        con.execute(f"EXPORT DATABASE '{sql_path}' (FORMAT CSV)")
    finally:
        con.close()
    digest = hashlib.sha256(b"genie-export-digest-v2\n")
    load_paths = {
        directory.as_posix(),
        directory.as_posix().replace("'", "''"),
    }
    for path in sorted(p for p in directory.rglob("*") if p.is_file()):
        content = path.read_bytes()
        if path.name == "load.sql":
            for load_path in load_paths:
                content = content.replace(
                    load_path.encode(), _EXPORT_PATH_PLACEHOLDER.encode()
                )
        digest.update(path.relative_to(directory).as_posix().encode() + b"\0")
        digest.update(content)
    return digest.hexdigest()


def main(argv: list[str] | None = None) -> None:
    """Print both digests of a database: ``python -m genie.backends.digest FILE``."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("db_path", type=Path, help="the .duckdb file to digest")
    args = parser.parse_args(argv)
    print(f"logical {logical_digest(args.db_path)}")
    print(f"export  {export_digest(args.db_path)}")


if __name__ == "__main__":  # pragma: no cover - a command line helper
    main()
