# Configuration

## File location

| Platform      | Path                                  |
|---------------|---------------------------------------|
| Linux         | `~/.config/moedb/config.toml`           |
| macOS         | `~/Library/Application Support/moedb/config.toml` |
| Windows       | `%APPDATA%\moedb\config.toml`          |

Set the `MOEDB_CONFIG` environment variable to use a different path.
Config is written atomically (temp file + rename), so a crash never
corrupts it.

## Example

```toml
[[projects]]
name = "work"

  [[projects.connections]]
  name = "local postgres 1"
  default_mode = "read-only"      # read-only | read-write
  driver = "postgres"
  host = "localhost"
  port = 5432
  db_name = "postgres"
  username = "postgres"
  password = "secret"

  [[projects.connections]]
  name = "cache"
  driver = "redis"
  host = "localhost"
  port = 6379
  db = 0
  password = ""
  locked_mode = "read-only"       # UI refuses any mode switch

[[projects]]
name = "sandbox"

  [[projects.connections]]
  name = "local sqlite"
  driver = "sqlite"
  path = "./dev.db"               # :memory: allowed

  [[projects.connections]]
  name = "mongo dev"
  driver = "mongo"
  host = "localhost"
  port = 27017
  db = "app"
  username = ""
  password = ""
  auth_db = ""                    # empty = the connected db
```

Legacy configs with a flat `[[connections]]` list are read once and
migrated into a `Default` project; the flat form is never written back.

## Per-connection keys

| Key            | Meaning                                                  |
|----------------|----------------------------------------------------------|
| `name`         | Display name in the connections list                     |
| `driver`       | `postgres`, `mysql`, `sqlite`, `mongo` or `redis`        |
| `default_mode` | Mode applied at connect time (default: read-write)       |
| `locked_mode`  | Pin the connection to a mode; UI refuses switches        |

Driver parameters:

- **postgres** — `host`, `port`, `db_name`, `username`, `password`
- **mysql** — `host`, `port`, `db`, `username`, `password`
- **sqlite** — `path` (file path, `:memory:` allowed)
- **mongo** — `host`, `port`, `db`, `username`, `password`, `auth_db`
- **redis** — `host`, `port`, `db`, `password`

## TLS and `sslmode`

moedb currently connects **without TLS**. Connection URLs imported
through the form (`Ctrl+O` or pasting into the name field) may carry a
`?sslmode=…` query parameter (as `psql` snippets often do); moedb
accepts it for compatibility but the requested mode is ignored. When the
value is anything other than `disable`, a note appears in the status bar
when the connection is saved.

## Passwords

Credentials are stored in plain text in the config file — keep the file
out of version control (moedb writes it to your user config directory,
never into the repo).
