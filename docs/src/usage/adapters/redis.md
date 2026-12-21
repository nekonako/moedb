# Redis Adapter

A console-style adapter with a key browser — an MVP that degrades
honestly where Redis lacks features.

## Console execution

- Commands are parsed console-style (whitespace tokenizer with quotes
  and backslash escapes) and sent as native RESP commands.
- Results render as a grid: one row per top-level element; arrays become
  nested rows, hashes/maps become two-column key/value tables.

## Key browser

- `SCAN`-based browsing (COUNT 100, capped at 500 keys) with per-type
  badges.
- Per-type preview: `GET`, `LRANGE 0 n`, `SSCAN`, `ZRANGE … WITHSCORES`,
  `HSCAN`, `XRANGE`.
- Per-key describe: type, TTL, encoding, length.
- Cached sample queries per key type.

## Honest limitations

moedb reports Redis capabilities at connect time, so the UI never
promises what the driver cannot do:

- **No cancellation** — `F6` is not offered for Redis connections.
- **No EXPLAIN/ANALYZE** — `F7` is not offered.
- **No transactions** — commands run in autocommit; writes in RW mode
  show the notice *"driver has no transaction support, running without
  atomicity guarantee"*.
- **Read-Only mode** is enforced at the app level via a command
  whitelist (`GET`, `MGET`, `SCAN`, `HGETALL`, `SMEMBERS`, `ZRANGE`,
  `TYPE`, `TTL`, … are reads; `SET`, `DEL`, `EXPIRE`, `XADD`, … are
  writes) with a visible warning that the server does not enforce it.
