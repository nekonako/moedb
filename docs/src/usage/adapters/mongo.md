# MongoDB

Connection form fields: `host`, `port`, `db`, `username`, `password`,
`auth_db` (authentication database; empty = the connected db).

MongoDB is not SQL, so moedb speaks a **deliberately small mongo-shell
dialect** on top of the official driver — familiar to anyone who has
poked at `mongosh`, but with a guardrail: only a fixed surface parses.

## Language surface

```text
show collections / show dbs
db, db.stats()
db.<coll>.find([filter[, options]])   // + .sort() .limit() .skip() .projection()
db.<coll>.findOne([filter])
db.<coll>.countDocuments([filter])
db.<coll>.aggregate([pipeline])
db.<coll>.distinct("field"[, filter])
db.<coll>.listIndexes(), .stats()
```

Writes:

```text
db.<coll>.insertOne / insertMany / updateOne / updateMany
db.<coll>.deleteOne / deleteMany / drop
```

Filters and options use a **lenient JSON-ish parser**: single quotes,
unquoted keys and string values, trailing commas, and shell helpers like
`ObjectId("…")`, `ISODate("…")`, `NumberLong("…")` and
`NumberDecimal("…")` are all accepted. `find` also takes an options
document (`{sort:…, limit:…, skip:…, projection:…}`); unknown option keys
fall back to legacy projection behaviour.

## Explorer & browsing

The explorer grows a **databases → collections** tree for the connection;
`Enter` on a collection previews documents, `i` shows collection info
(size, counts, indexes). Results render documents in the grid; the row
JSON viewer (`V`) is the fastest way to read a whole document.

## What is deliberately not there

- **No transactions** — writes run in autocommit. In Read-Write mode
moedb says so in a notice instead of pretending atomicity.
- **No SQL guards** — Read-Only mode enforces via a **read-only command
  whitelist**: `find`/`aggregate`/counts/`listIndexes` pass, everything
  that writes (`insert*`, `update*`, `delete*`, `drop`) is blocked
  fail-closed.
- No foreign keys, no EXPLAIN, no cancellation.
