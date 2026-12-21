# Database Safety Modes

Production databases are unforgiving. moedb lets you pin every connection
to a safety mode so a slip of the finger can't corrupt data.

```text
enum DbMode { ReadOnly, ReadWrite }
```

Modes are **per connection** — a prod connection stays Read-Only even if
another tab is Read-Write. A global default applies only to newly added
connections.

## Switching modes

| Key | Action |
|-----|--------|
| `R` | Switch to **Read-Only** |
| `W` | Switch to **Read-Write** |

- **RO → RW** asks for a plain confirmation (`y`/`n`/`Esc`).
- **RW → RO** applies immediately.
- Switching while a query runs is refused ("cancel first, F6").
- The mode badge is always visible in the status bar:
  `[RO]` green, `[RW]` amber (with `⚠` when server-side enforcement is
  unavailable).

## Locked mode

A connection can be **pinned** to a mode in the config file
(`locked_mode`). The UI then refuses any switch — deliberately awkward,
because whoever locked a connection is expected to know the consequences.
Unlocking happens only by editing the config.

## Enforcement: two layers

1. **App guard (UX layer)** — every execution path classifies SQL before
   it runs, fail-closed (if in doubt, it is treated as a write):
   DML, DDL, `SELECT ... INTO`, CTE-wrapped writes, `COPY ... FROM`,
   `CALL`/`DO`, and generated SQL (inline row edits, sample queries).
   In Read-Only mode a write is blocked with a red notice naming the
   offending statement. Run-all batches are blocked entirely.
2. **DB session guard (safety net)** — on PostgreSQL in RO mode moedb sets
   `default_transaction_read_only = on` after connecting (re-applied on
   every reconnect). This catches anything the app guard misses, e.g.
   `EXPLAIN ANALYZE <write>`.

For MongoDB the SQL guard does not exist, so the app layer instead uses a
**read-only command whitelist**: `find`, `aggregate`, counts,
`listIndexes`, `db.stats` pass; anything that writes is blocked
fail-closed. Redis is likewise guarded by an app-level command whitelist.

## Automatic transactions in Read-Write mode

In RW mode, every write is wrapped in `BEGIN … COMMIT` inside a single
effect:

- Plain reads (SELECT) run as-is — no transaction wrapper.
- A failure mid-batch triggers an automatic `ROLLBACK`; the error is
  surfaced as-is.
- There is **no explicit transaction state** — no "tx open" banner, no
  manual commit/rollback keys — so a transaction can never get stuck
  open mid-session.
- Drivers without transaction support (Redis) run in autocommit and
  show an honest notice: *"driver has no transaction support, running
  without atomicity guarantee"*.

## Capability matrix

| Feature                  | PostgreSQL | MySQL / MariaDB | SQLite | MongoDB | Redis |
|--------------------------|------------|-----------------|--------|---------|-------|
| Read-only app guard      | yes        | yes             | yes    | yes (command whitelist) | yes (command whitelist) |
| Server-side RO enforcement | yes (session setting) | no — warning shown | no — warning shown | no — warning shown | no — warning shown |
| Automatic write tx       | yes        | yes             | yes    | no (autocommit + notice) | no (autocommit + notice) |
| Replica detection        | yes (`pg_is_in_recovery`) | no | no | no | read-only replica flag |

When a database genuinely cannot provide a feature, moedb degrades
honestly: the mode still works at the app level, but the UI says so
explicitly instead of pretending.
