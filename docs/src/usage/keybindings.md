# Keybindings

## Global / layout

| Key               | Action                                              |
|-------------------|-----------------------------------------------------|
| `1` / `2` / `3`   | Focus connections/explorer, editor, results panel   |
| `Tab` / `Shift+Tab` | Cycle panel focus                                |
| `t` / `Ctrl+T`    | New query tab                                       |
| `Ctrl+W`          | Close tab                                           |
| `[` / `]` / `Ctrl+Tab` | Switch tabs                                   |
| `b` / `Ctrl+B`    | Toggle explorer                                     |
| `z`               | Zoom panel                                          |
| `Ctrl+Left` / `Ctrl+Right` | Resize explorer width                   |
| `Ctrl+Up` / `Ctrl+Down`   | Resize editor/results split             |
| Mouse drag        | Drag splitter borders                               |
| `C`               | Disconnect                                          |
| `F6` / `Ctrl+X`   | Cancel running query (PostgreSQL)                   |
| `F7`              | EXPLAIN ANALYZE (PostgreSQL)                        |
| `R` / `W`         | Switch connection to Read-Only / Read-Write mode    |
| `?`               | Help overlay                                        |
| `Ctrl+K`          | Command palette                                     |
| `q` / `Ctrl+C`    | Quit                                                |

> `F6`/`F7` hints follow the per-connection capabilities: drivers without
> cancel/EXPLAIN support (e.g. Redis) show a reduced hint set.

## Connections screen

| Key        | Action                          |
|------------|---------------------------------|
| `j` / `k`  | Navigate                        |
| `gg` / `G` | Top / bottom                    |
| `Enter`    | Connect                         |
| `a` / `n`  | Add connection                  |
| `e`        | Edit connection                 |
| `d`        | Delete connection (confirm)     |
| `Esc`      | Clear notice                    |

## Explorer

| Key                 | Action                                    |
|---------------------|-------------------------------------------|
| `j` / `k`           | Navigate                                  |
| `gg` / `G`          | Top / bottom                              |
| `Ctrl+d` / `Ctrl+u` | Half-page down / up                       |
| `h` / `l` / `Space` | Collapse / expand / toggle                |
| `Enter`             | Preview table / toggle schema             |
| `i`                 | Describe table info                       |
| `s`                 | Open sample SQL in a new tab              |
| `y`                 | Yank quoted identifier                    |
| `r`                 | Refresh                                   |
| `/`                 | Live search filter                        |

## Query editor

| Key                        | Action                                  |
|----------------------------|------------------------------------------|
| `F5` / `Ctrl+R` / `Ctrl+Enter` | Run statement at cursor            |
| `Alt+Enter` / `Shift+F5`   | Run all statements                       |
| `Ctrl+P` / `Ctrl+N` (`Alt+Up`/`Alt+Down`) | History previous/next    |
| `Ctrl+Z` / `Ctrl+Y`        | Undo / redo (coalesced)                  |
| `Alt+Backspace`            | Delete word back                         |
| `Ctrl+U`                   | Kill line start                          |
| `Ctrl+A` / `Ctrl+E`        | Home / end                               |
| `Ctrl+V`                   | Paste register                           |
| `Esc`                      | Jump to results                          |

## Results grid

| Key                  | Action                                      |
|----------------------|---------------------------------------------|
| `h` `j` `k` `l` / arrows | Move cell                              |
| `0` / `$`            | First / last column                         |
| `gg` / `G`           | First / last row                            |
| `Ctrl+d` / `Ctrl+u`  | Half-page down / up                         |
| `PgDn` / `PgUp`      | DB pagination down / up                     |
| `n` / `p`            | DB pagination next / previous page          |
| `Enter` / `v`        | Inspect cell (pretty JSON)                  |
| `V`                  | Inspect row as JSON                         |
| `o`                  | Cycle column sort                           |
| `f`                  | SQL `WHERE` filter                          |
| `/`                  | In-memory search                            |
| `r`                  | Refresh / rerun                             |
| `e`                  | Open table as SQL tab                       |
| `y` / `Y`            | Yank cell / row JSON                        |
| `x`                  | Export CSV/JSON                             |
