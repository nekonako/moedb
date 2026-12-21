# Installation

## Quick install (script)

```bash
curl -fsSL https://nekonako.github.io/moedb/install.sh | sh
```

The script detects your OS and architecture (Linux x86_64, macOS Apple
Silicon and Intel), downloads the matching binary from the [latest GitHub
release](https://github.com/nekonako/moedb/releases), verifies its SHA-256
checksum and installs `moedb` into `~/.local/bin`.

Useful knobs:

| Env var | Purpose |
| --- | --- |
| `MOEDB_VERSION=v0.1.0` | install a specific release instead of the latest |
| `MOEDB_INSTALL_DIR=/usr/local/bin` | put the binary somewhere else |
| `DRY_RUN=1` | print the download URL without downloading |

> Make sure `~/.local/bin` is on your `PATH`. Windows binaries are not
> published yet — use WSL or build from source.

## Build from source

If you prefer compiling it yourself (requires **Rust 1.85+**, the crate
uses edition 2024):

```bash
git clone https://github.com/nekonako/moedb.git
cd moedb
cargo build --release
```

The binary lands at `target/release/moedb`. Optionally install it onto your
`PATH`:

```bash
cargo install --path .
```

## Requirements

- A terminal with true-color support (ratatui + crossterm)
- At least one data source: a running **PostgreSQL** / **MySQL** /
  **MariaDB** / **MongoDB** / **Redis** server — or a local **SQLite**
  file (no server needed)

## First run

```bash
moedb
```

1. On the projects screen, create a project (`a`) and open it with
   `Enter`, or jump into an existing one.
2. Press `a` on the connections screen to add a connection.
3. Use the **Driver** row to pick between `PostgreSQL`, `MySQL`,
   `SQLite`, `MongoDB` and `Redis` (cycle with Left/Right), then fill in
   host, port, credentials, and database/keyspace — or a file path for
   SQLite.
4. Press `Enter` to connect.

For PostgreSQL you can also press `u` to import a full URI
(`postgres://user:pass@host:5432/dbname`) — moedb parses it into connection
parameters for you.

## Next steps

- Organize connections in [projects](./usage/projects.md)
- Learn the [keybindings](./usage/keybindings.md)
- Configure [safety modes](./usage/modes.md) per connection
- See the [configuration file format](./configuration.md)
