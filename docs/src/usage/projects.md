# Projects & Connections

The start screen is organised as **projects**: each project holds its own
set of database connections, so a laptop that talks to both a work cluster
and a pile of throwaway local databases stays tidy.

```text
projects ─┬─ work ──────┬─ prod-pg (RW, locked RO? no: RW)
          │             └─ staging-pg (RO)
          └─ sandbox ────┬─ local.sqlite
                         └─ mongo-dev
```

## Projects screen

| Key               | Action                                        |
|-------------------|-----------------------------------------------|
| `j` / `k`         | Navigate projects                             |
| `Enter`           | Open project (shows its connections)          |
| `Backspace`       | Back to the project list                      |
| `a` / `e` / `d`   | Create / rename / delete project              |

Connections are scoped to the project you are inside: adding a connection
from the list stores it under the current project.

## Connection CRUD

| Key        | Action                                                  |
|------------|---------------------------------------------------------|
| `j` / `k`  | Navigate connections                                    |
| `Enter`    | Connect                                                 |
| `a` / `n`  | Add connection (form per driver: PostgreSQL, MySQL, SQLite, MongoDB, Redis) |
| `e`        | Edit connection                                         |
| `d`        | Delete connection (with confirmation)                   |
| `u`        | Import a `postgres://…` URL into the add-form           |

Inside the add/edit form, `Ctrl+L` accepts a URL for the fields it can
fill in — handy when the connection string came from somewhere else.

## Multiple live connections

moedb can hold several connections open at once:

- Tabs are **connection-aware** — `[` / `]` (or `Ctrl+Tab`) cycles across
  the tabs of *all* open connections, not just the active one.
- `Ctrl+O` cycles between the open connections and switches the whole
  workspace (explorer, editor, results) instantly.
- Each connection keeps its **own safety mode** — see
  [Database Safety Modes](./modes.md).

## Where things are stored

Projects and connections live in a single TOML file:

- Linux: `~/.config/moedb/config.toml` (XDG config dir)
- macOS: `~/Library/Application Support/moedb/config.toml`
- Override the location with the `MOEDB_CONFIG` environment variable.

Query **history** and **saved queries** are stored separately by the
storage layer and are shared across projects.
