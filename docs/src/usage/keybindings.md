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
| Mouse click / wheel | Select tab / explorer row / grid cell; scroll panel |
| Shift+drag        | Native terminal text selection (copy out of dbx)    |
| `Ctrl+O`          | Cycle between open connections                     |
| `C`               | Disconnect active connection                        |
| `F6` / `Ctrl+X`   | Cancel running query (PostgreSQL only)              |
| `F7`              | EXPLAIN (PostgreSQL, MySQL, SQLite)                 |
| `R` / `W`         | Switch connection to Read-Only / Read-Write mode    |
| `?`               | Help overlay                                        |
| `Ctrl+K`          | Command palette                                     |
| `q` / `Ctrl+C`    | Quit                                                |

> `F6`/`F7` hints follow the per-connection capabilities: drivers without
> cancel/EXPLAIN support (e.g. Redis) show a reduced hint set.

## Projects screen

| Key          | Action                            |
|--------------|-----------------------------------|
| `j` / `k`    | Navigate projects                  |
| `Enter`      | Open project (its connections)     |
| `Backspace`  | Back to the project list           |
| `a` / `e` / `d` | Create / rename / delete project |

## Connections screen

| Key        | Action                          |
|------------|---------------------------------|
| `j` / `k`  | Navigate                        |
| `gg` / `G` | Top / bottom                    |
| `Enter`    | Connect                         |
| `a` / `n`  | Add connection (per-driver form) |
| `e`        | Edit connection                 |
| `d`        | Delete connection (confirm)     |
| `u`        | Import a `postgres://` URL into the add form |
| `Ctrl+L`   | Fill form fields from a URL (in add/edit form) |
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
| `<` / `>` / `=`      | Shrink / widen / reset column width         |
| `F`                  | Freeze first column                         |
| `gd`                 | Jump to foreign-key target of cell          |
| `i`                  | Insert row (table preview tabs)             |
| `E`                  | Edit row — dialog with dialect SQL preview (PK required) |
| `D`                  | Delete row (confirmation, PK required)      |

> Inline editing (`E`/`D`/`i`) needs a primary key in the result set and
> is blocked in Read-Only mode — see
> [Results & Row Editing](./usage/results.md).

Mouse click and wheel scrolling are enabled in the grid; `Shift+drag`
uses the terminal's native selection for copying text.
