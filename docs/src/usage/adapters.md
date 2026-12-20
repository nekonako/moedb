# Adapters

dbx talks to databases through small adapter traits. Each driver reports
its own **capabilities** at connect time (cancel support, EXPLAIN
support, transaction support, server-side read-only), and the UI adapts
its hints and guards accordingly — a console-only driver never promises
`F6`/`F7`.

| Capability              | PostgreSQL            | Redis                        |
|-------------------------|-----------------------|------------------------------|
| Schema browser          | full (schemas/tables/columns, PK & type badges) | key browser (SCAN-based) |
| Table preview           | yes                   | per-type preview             |
| Describe/info           | size, est. rows, columns, PK, indexes, FKs | type, TTL, encoding, length |
| Sample queries          | yes                   | yes (cached)                 |
| Query execution         | multi-statement, streaming cap 2000 rows | single console commands |
| Cancellation            | yes (`CancelToken`)   | no                           |
| EXPLAIN / ANALYZE       | yes                   | no                           |
| Transactions            | yes (auto in RW mode) | no (autocommit + notice)     |
| Server-side read-only   | yes                   | no (app-level whitelist)     |
| CSV/JSON export         | yes                   | yes (result grid)            |

## PostgreSQL

See [PostgreSQL](./usage/adapters/postgres.md).

## Redis

See [Redis](./usage/adapters/redis.md).
