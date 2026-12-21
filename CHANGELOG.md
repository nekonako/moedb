# Changelog

All notable changes to this project are documented here.

## [0.2.0] — 2026-12-21

### Changed
- **Renamed dbx → moedb** everywhere: binary, CLI, release artifacts, and the
  docs site (`https://nekonako.github.io/moedb`). Config moved from
  `~/.config/dbx` to `~/.config/moedb` and data from `~/.local/share/dbx` to
  `~/.local/share/moedb`; previous data is *not* migrated automatically.
- Environment overrides are now `MOEDB_CONFIG` and `MOEDB_DATA_DIR`.
- Animated docs landing page: copyable install snippet, looping terminal
  demo, compact feature list with SVG icons.

### Added
- `README.md` and MIT `LICENSE`.
- Honest TLS notice: pasted/imported PostgreSQL URLs carrying `?sslmode=…`
  (other than `disable`) save with a status-bar note that the mode is
  ignored — moedb connects without TLS. Details in the
  [configuration guide](https://nekonako.github.io/moedb/configuration.html).

## [0.1.0] — 2026-12-21

First public release.

- TUI: projects & connection manager, schema explorer, multi-tab SQL editor,
  results grid with inline row editing (SQL preview before anything runs).
- Adapters: PostgreSQL, MySQL / MariaDB, SQLite, MongoDB (mongosh-style
  dialect), Redis (console + key browser).
- Per-connection safety modes: read-only, read-write (writes wrapped in
  transactions), locked; fail-closed SQL classification.
- One-shot mode (`moedb -c "SQL" <conn>`, or pipe SQL on stdin) with
  table / JSON / CSV / TSV output and meaningful exit codes.
- Install script + release artifacts for Linux and macOS.
