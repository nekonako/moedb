# Usage

moedb has two screens:

1. **Connections** — the start screen, organised as **projects**: each
   project holds its own saved connections. Create/rename/delete projects
   with `a`/`e`/`d`, open one with `Enter`. Inside a project:
   `j`/`k` navigate, `Enter` connects, `a` adds a connection, `e` edits,
   `d` deletes (with confirmation). See
   [Projects & Connections](./usage/projects.md).
2. **Workspace** — the main screen, split into:
   - **Explorer** (left) — the schema tree for the active connection.
   - **Editor / Results** (right) — one or more query tabs, each with an
     SQL editor on top and the results grid below.

Switch panel focus with `1`/`2`/`3` or `Tab`/`Shift+Tab`. Press `?`
anywhere for the help overlay, `Ctrl+K` for the command palette, and
`q`/`Ctrl+C` to quit. Several connections can be open at once — `Ctrl+O`
cycles between them and `[`/`]` cycles tabs across all of them.

Mouse clicks and scrolling work in every panel (tabs, explorer, grid,
splitters). For text selection, hold **Shift** while dragging to use the
terminal's native selection.

## Typical workflow

1. Connect to a database from the connections screen.
2. In the Explorer, expand a schema and a table, press `i` for table
   info or `s` for a sample query, or `Enter` to preview rows.
3. Write SQL in the editor; `F5` runs the statement under the cursor,
   `Alt+Enter` runs all statements.
4. Inspect results in the grid: `Enter`/`v` to inspect a cell, `V` for
   the whole row, `o` to sort, `f` to filter with SQL, `/` to search.
5. Edit data in place on a preview tab: `E` to edit a row, `D` to
   delete, `i` to insert — with a preview of the exact SQL first
   ([details](./usage/results.md)).
6. Export with `x` (CSV/JSON) or yank values with `y`/`Y`.
