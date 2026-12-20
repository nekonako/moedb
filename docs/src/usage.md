# Usage

dbx has two screens:

1. **Connections** — the start screen. A list of saved connections with a
   details pane. Navigate with `j`/`k` (or arrows), `Enter` connects,
   `a` adds a new connection, `e` edits, `d` deletes (with confirmation).
2. **Workspace** — the main screen, split into:
   - **Explorer** (left) — the schema tree for the active connection.
   - **Editor / Results** (right) — one or more query tabs, each with an
     SQL editor on top and the results grid below.

Switch panel focus with `1`/`2`/`3` or `Tab`/`Shift+Tab`. Press `?`
anywhere for the help overlay, `Ctrl+K` for the command palette, and
`q`/`Ctrl+C` to quit.

Most interactions are also available via the mouse (selection, scrolling,
dragging the splitter borders).

## Typical workflow

1. Connect to a database from the connections screen.
2. In the Explorer, expand a schema and a table, press `i` for table
   info or `s` for a sample query, or `Enter` to preview rows.
3. Write SQL in the editor; `F5` runs the statement under the cursor,
   `Alt+Enter` runs all statements.
4. Inspect results in the grid: `Enter`/`v` to inspect a cell, `V` for
   the whole row, `o` to sort, `f` to filter with SQL, `/` to search.
5. Export with `x` (CSV/JSON) or yank values with `y`/`Y`.
