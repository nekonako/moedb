# Adapters

dbx talks to databases through small adapter traits. Each driver reports
its own **capabilities** at connect time (cancel support, EXPLAIN
support, transaction support, server-side read-only), and the UI adapts
its hints and guards accordingly — a console-only driver never promises
`F6`/`F7`.

| Capability              | PostgreSQL | MySQL / MariaDB | SQLite | MongoDB | Redis |
|-------------------------|------------|-----------------|--------|---------|-------|
| Schema browser          | schemas/tables/columns, PK & FK badges | databases/tables/columns, PK/FK badges | tables/columns, PK/FK badges | databases → collections tree | key browser (SCAN-based) |
| Table preview           | yes        | yes             | yes    | document grid | per-type preview |
| Describe/info           | size, est. rows, columns, PK, indexes, FKs | engine, size, columns, indexes, FKs | columns, PK, FKs | collection size, counts, indexes | type, TTL, encoding, length |
| Sample queries          | yes        | yes             | yes    | yes         | yes (cached) |
| Query execution         | multi-statement, cap 2000 rows | multi-statement, cap 2000 rows | multi-statement, cap 2000 rows | shell dialect (find/aggregate/writes) | single console commands |
| Inline row editing      | yes        | yes             | yes    | no          | no |
| Cancellation (`F6`)     | yes        | no              | no     | no          | no |
| EXPLAIN (`F7`)          | yes        | yes             | yes    | no          | no |
| Transactions (auto RW)  | yes        | yes             | yes    | no (autocommit + notice) | no (autocommit + notice) |
| Server-side read-only   | yes        | no (app-level)  | no (app-level) | no (command whitelist) | no (app-level whitelist) |
| CSV/JSON export         | yes        | yes             | yes    | yes (result grid) | yes (result grid) |

## PostgreSQL

See [PostgreSQL](./usage/adapters/postgres.md).

## MySQL / MariaDB

See [MySQL / MariaDB](./usage/adapters/mysql.md).

## SQLite

See [SQLite](./usage/adapters/sqlite.md).

## MongoDB

See [MongoDB](./usage/adapters/mongo.md).

## Redis

See [Redis](./usage/adapters/redis.md).
