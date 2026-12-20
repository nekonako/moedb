# Installation

## Requirements

- **Rust 1.85+** (the crate uses edition 2024)
- A terminal with true-color support (ratatui + crossterm)
- At least one data source: a running **PostgreSQL** / **MySQL** /
  **MariaDB** / **MongoDB** / **Redis** server — or a local **SQLite**
  file (no server needed)

> Binaries are not published yet — dbx is currently built from source.
> (A GitHub Actions release workflow is planned.)

## Build from source

```bash
git clone <repo-url> dbx
cd dbx
cargo build --release
```

The binary lands at `target/release/dbx`. Optionally install it onto your
`PATH`:

```bash
cargo install --path .
```

## First run

```bash
dbx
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
(`postgres://user:pass@host:5432/dbname`) — dbx parses it into connection
parameters for you.

## Next steps

- Organize connections in [projects](./usage/projects.md)
- Learn the [keybindings](./usage/keybindings.md)
- Configure [safety modes](./usage/modes.md) per connection
- See the [configuration file format](./configuration.md)
