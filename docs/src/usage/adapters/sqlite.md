# SQLite

Connection form takes a single field: **`path`** — a filesystem path to
a database file. `:memory:` is accepted for scratch work.

SQLite needs no server, no network and no credentials — it is the
zero-setup way to point moedb at a local file (`./dev.db`, a fixture from
another tool, …).

## What you get

- **Explorer** — tables, views and columns via `PRAGMA` with type,
  `PK` and `NOT NULL` badges, plus foreign keys.
- **Preview & info** — same table preview, info and sample queries as
  the other SQL adapters; FK columns can be jumped to with `gd`.
- **Multi-statement** queries, streamed up to 2000 rows per query.
- **EXPLAIN** available; no cancellation.
- **Transactions** — yes: automatic `BEGIN … COMMIT` per write in
  Read-Write mode.
- **Inline editing** — `E` / `D` / `i` with SQLite-dialect SQL shown
  before execution. Note: writing through moedb to a database file that is
  open in another process follows the usual SQLite locking rules.

## Read-only behaviour

Enforcement is **application-level** (fail-closed SQL classification).
SQLite has no server, so the app guard is the only layer; the `[RO]`
badge says so explicitly. A connection in RO mode will not run DML,
DDL, or generated row edits against the file.
