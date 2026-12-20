# PostgreSQL Adapter

The reference adapter: full-featured and stable.

## Connection

- Connects with a 10s timeout; `is_alive()` health checks.
- Accepts host/port/db/user/password fields, or a parsed
  `postgres://user:pass@host:5432/dbname` URI.
- Rich error mapping (SQLSTATE-aware, e.g. `57014` → "Cancelled", with
  code/detail/hint/position surfaced).

## Browser & preview

- Schemas → relations → columns, with `PK`, `matview`, `foreign`, and
  `part` badges.
- Preview fetches exactly `limit + 1` rows in one query — accurate
  "has more" without a second round-trip.
- Non-native PG types are cast to `::text` for safe previews.
- Describe shows size, estimated rows, columns, PK, indexes, and FKs.
- Sample query generation per table.

## Execution

- Streaming queries capped at 2000 rows.
- Multi-statement SQL splitting that respects `'...'`, `"..."`,
  `--`, nested `/* ... */`, and `$$`-quoted dollar tags; runs the
  statement under the cursor or the whole script.
- DML/DDL returns exact affected-row counts.
- Real cancellation via `CancelToken` (`F6` / `Ctrl+X`).
- `EXPLAIN ANALYZE` via `F7` when the connection is RW.

## Value decoding

Native decoding for `BOOL`, `CHAR`, `INT2/4/8`, `OID`, `FLOAT4/8`,
`NUMERIC` (rust_decimal), `TEXT` family, `JSON/JSONB`, `BYTEA`, `UUID`,
`DATE`, `TIME`, `TIMESTAMP`, `TIMESTAMPTZ`, `INET`, `CIDR` — plus their
`*_ARRAY` forms, with a text fallback for anything else.

## Safety

- RO mode sets `default_transaction_read_only = on` server-side
  (re-applied on reconnect).
- RW mode wraps every write in `BEGIN … COMMIT` automatically.
- Replica detection (`pg_is_in_recovery()`) suggests Read-Only when
  connected to a standby.
