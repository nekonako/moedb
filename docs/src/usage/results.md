# Results & Row Editing

The results grid is not just for reading — dbx can turn any row into an
edit or delete operation without leaving the keyboard.

## Reading results

| Key          | Action                                             |
|--------------|----------------------------------------------------|
| `v` / `Enter`| Inspect the cell under the cursor (pretty JSON)    |
| `V`          | Inspect the whole row as JSON                      |
| `y` / `Y`    | Yank cell value / row JSON to the system clipboard |
| `o`          | Cycle column sort (off → asc → desc)               |
| `f`          | Filter with an SQL `WHERE` fragment                |
| `/`          | In-memory search across the fetched rows           |
| `n` / `p`    | Next / previous database page (`PgDn` / `PgUp`)    |
| `x`          | Export the result as CSV or JSON                   |
| `e`          | Re-open the previewed table as a SQL tab           |

## Mouse

Mouse support is on in every layout: click selects a tab, an explorer
node or a grid cell; the wheel scrolls the focused panel; drag resizes
splitters. Text *selection* is the one thing the app deliberately leaves
to the terminal — hold **Shift** while dragging to select with the
terminal's native selection, then copy as usual (works in the editor,
the grid and the row-JSON viewer alike).

## Column ergonomics

| Key        | Action                                  |
|------------|-----------------------------------------|
| `<` / `>`  | Shrink / widen the current column       |
| `=`        | Reset all column widths                 |
| `F`        | Freeze the first column while scrolling |
| `gd`       | Jump to the foreign-key target of a cell|

## Inline row editing

From any **table preview tab** (Explorer → `Enter`, or `e` on a preview):

| Key | Action |
|-----|--------|
| `E` | Edit the row under the cursor — form with one field per column, and a preview of the exact `UPDATE` that will run |
| `D` | Delete the row (confirmation dialog)    |
| `i` | Insert a new row (form)                 |

Requirements and guarantees:

- **A primary key is required.** The `WHERE` clause of the generated
  statement is built from the PK columns of the result set — the same
  metadata the explorer badges show. A table without a PK gets an honest
  notice instead of a guess.
- The generated SQL is **dialect-aware** (MySQL backticks, PostgreSQL /
  SQLite double quotes, …) and is **shown before anything runs**.
- Every generated statement goes through the usual safety layers:
  blocked outright in [Read-Only mode](./usage/modes.md), and wrapped in
  an automatic `BEGIN … COMMIT` in Read-Write mode. Drivers without
  transaction support (MongoDB, Redis) run in autocommit and say so.
- Destructive statements additionally ask for a `y`/`n` confirmation.

## Pagination

Long tables are fetched page by page (`n`/`p` or `PgDn`/`PgUp`) instead of
pulling everything into memory; each query still caps at the adapter's
row limit (2000 rows for PostgreSQL/MySQL/SQLite).
