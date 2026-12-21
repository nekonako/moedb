# Introduction

**moedb** is a terminal-based database client built in Rust. It gives you a
full workspace — connection manager, schema explorer, SQL editor, and a
results grid — without leaving the terminal.

<!-- TODO: add a screenshot of the workspace here -->

## Features

- **Projects & connection manager** — group connections into projects,
  save and switch between live connections (PostgreSQL, MySQL/MariaDB,
  SQLite, MongoDB, Redis); each connection carries its own safety mode.
- **Schema explorer** — browse schemas, tables, views and columns with
  live search, previews, table info, and one-key sample queries.
- **SQL editor** — multi-tab editor with syntax highlighting, undo/redo,
  history, statement-at-cursor execution, and run-all.
- **Results grid** — cell-level selection, 2D scrolling, sorting,
  in-memory search, SQL `WHERE` filtering, row/cell JSON inspection,
  inline row editing (`E`/`D`/`i`) with a preview of the exact SQL,
  column width/freeze controls, and CSV/JSON export.
- **Safety modes** — per-connection *Read-Only* / *Read-Write* / *locked*
  modes with fail-closed SQL classification, server-side guards where
  available, and automatic transactions for writes. See
  [Database Safety Modes](./usage/modes.md).
- **Adapters** — PostgreSQL, MySQL/MariaDB, SQLite, MongoDB (mongo-shell
  dialect) and Redis (console + key browser). The architecture is
  adapter-based; more drivers are planned.
- **One-shot mode** — pipe SQL in, get table/JSON/CSV/TSV on stdout and
  exit; the same safety rules as the TUI, so it plugs straight into
  scripts and CI. See [One-Shot Mode](./usage/one-shot.md).

> **Contributing or digging into the internals?** The
> [Developer Guide](./dev/index.md) covers architecture, the project
> map, and how the codebase and docs are put together.

## Driver support

| Driver     | Status                          | Notes                                        |
|------------|---------------------------------|----------------------------------------------|
| PostgreSQL | Stable, full-featured           | Browser, preview, cancel, EXPLAIN ANALYZE, server-side RO |
| MySQL / MariaDB | Stable                   | Browser, preview, inline editing, EXPLAIN, auto transactions |
| SQLite     | Stable                          | File-based, zero setup; inline editing        |
| MongoDB    | Working (shell dialect)         | find/aggregate/writes; autocommit, command-whitelist RO |
| Redis      | Console + browser MVP           | No transactions/cancel — degrades honestly   |
