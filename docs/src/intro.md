# Introduction

**dbx** is a terminal-based database client built in Rust. It gives you a
full workspace — connection manager, schema explorer, SQL editor, and a
results grid — without leaving the terminal.

<!-- TODO: add a screenshot of the workspace here -->

## Features

- **Connection manager** — save and switch between PostgreSQL and Redis
  connections; each connection carries its own safety mode.
- **Schema explorer** — browse schemas, tables, views and columns with
  live search, previews, table info, and one-key sample queries.
- **SQL editor** — multi-tab editor with syntax highlighting, undo/redo,
  history, statement-at-cursor execution, and run-all.
- **Results grid** — cell-level selection, 2D scrolling, sorting,
  in-memory search, SQL `WHERE` filtering, row/cell JSON inspection,
  inline editing for supported tables, and CSV/JSON export.
- **Safety modes** — per-connection *Read-Only* / *Read-Write* / *locked*
  modes with fail-closed SQL classification, server-side guards where
  available, and automatic transactions for writes. See
  [Database Safety Modes](./usage/modes.md).
- **Adapters** — PostgreSQL (full-featured) and Redis (console + key
  browser). The architecture is adapter-based; more drivers are planned.

> **Contributing or digging into the internals?** The
> [Developer Guide](./dev/index.md) covers architecture, the project
> map, and how the codebase and docs are put together.

## Driver support

| Driver     | Status                          | Notes                                        |
|------------|---------------------------------|----------------------------------------------|
| PostgreSQL | Stable, full-featured           | Browser, preview, cancel, EXPLAIN ANALYZE    |
| Redis      | Console + browser MVP           | No transactions/cancel — degrades honestly   |
