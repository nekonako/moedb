# MySQL / MariaDB

Connection form fields: `host`, `port`, `db`, `username`, `password`.
Works against MySQL 8 and MariaDB 10/11 (both are covered by moedb's smoke
tests).

## What you get

- **Explorer** — databases → tables → columns with type, `PK` /
  `NOT NULL` / `AUTO_INCREMENT` badges, indexes and foreign keys
  (resolved per table — no cross-table bleed).
- **Preview** — paged table previews, PK required for inline editing.
- **Info** (`i`) — engine, size, estimated rows, columns, indexes, FKs.
- **Multi-statement** queries, streamed up to 2000 rows per query.
- **EXPLAIN** available (`F7`); no query cancellation (`F6` not offered).
- **Transactions** — yes: in Read-Write mode every write runs inside an
  automatic `BEGIN … COMMIT`.
- **Inline editing** — `E` / `D` / `i` with MySQL-dialect SQL
  (backtick quoting) shown before execution.

## Read-only behaviour

Read-only enforcement is **application-level**: every execution path is
classified before it runs (fail-closed — anything suspicious counts as a
write). MySQL has no server-side session guard in moedb, so the `[RO]`
badge shows the `⚠` marker that server-side enforcement is unavailable —
the UI is explicit instead of pretending.
