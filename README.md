<p align="center">
  <img src="docs/src/public/logo.svg" alt="moedb" width="360">
</p>

<p align="center">
  <a href="https://nekonako.github.io/moedb/">Docs</a> ·
  <a href="./CHANGELOG.md">Changelog</a> ·
  <a href="./LICENSE">MIT</a>
</p>

moedb is a keyboard-first terminal client for databases: projects and a
connection manager, schema explorer, a multi-tab SQL editor with an
inline-editable results grid, and a one-shot mode for scripts — all in one
terminal window.

**Adapters:** PostgreSQL · MySQL / MariaDB · SQLite · MongoDB (mongosh-style dialect) · Redis

## Install

```sh
curl -fsSL https://nekonako.github.io/moedb/install.sh | sh
```

Grabs the binary for your platform from the [latest
release](https://github.com/nekonako/moedb/releases) and puts it in
`~/.local/bin`. Set `MOEDB_VERSION=vX.Y.Z` to pin a tag or
`MOEDB_INSTALL_DIR` to choose the directory.

## Use

```sh
moedb                                # TUI: projects, connections, editor, grid
moedb --list                         # list saved projects & connections
moedb -c "SELECT ..." myproject/mydb # one-shot query
echo "SELECT 1" | moedb mydb --json  # pipe SQL in, get JSON out
```

Output formats: `--table` (default), `--json`, `--csv`, `--tsv`.
Exit codes: `0` ok · `1` connection/query error · `2` usage/safety refusal.
Destructive statements (`DROP`, `TRUNCATE`, …) are refused unless you pass
`-y`.

Each connection carries its own safety mode — **read-only**, **read-write**
(writes are wrapped in transactions automatically) or **locked** — with
fail-closed SQL classification, so the TUI and one-shot mode enforce the
same rules.

## Docs

Full guide (installation, keybindings, adapters, safety modes):
<https://nekonako.github.io/moedb/>

## Build from source

```sh
cargo build --release   # binary at target/release/moedb
cargo test              # unit tests; end-to-end smoke tests are #[ignore] (need docker)
```

Config lives in `~/.config/moedb/` (`MOEDB_CONFIG` overrides the path),
query history in `~/.local/share/moedb/`.

## License

MIT — see [LICENSE](LICENSE).
