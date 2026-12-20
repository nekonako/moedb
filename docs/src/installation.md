# Installation

## Requirements

- **Rust 1.85+** (the crate uses edition 2024)
- A terminal with true-color support (ratatui + crossterm)
- A running **PostgreSQL** and/or **Redis** server to connect to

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

1. Press `a` on the connections screen to add a connection.
2. Use the **Driver** row to switch between `PostgreSQL` and `Redis`
   (cycle with Left/Right), then fill in host, port, credentials, and
   database/keyspace.
3. Press `Enter` to connect.

For PostgreSQL you can also paste a full URI
(`postgres://user:pass@host:5432/dbname`) — dbx parses it into connection
parameters for you.

## Next steps

- Learn the [keybindings](./usage/keybindings.md)
- Configure [safety modes](./usage/modes.md) per connection
- See the [configuration file format](./configuration.md)
