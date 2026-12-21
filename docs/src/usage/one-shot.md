# One-Shot Mode

Skip the TUI entirely: pipe SQL in, get results on stdout. Designed for
scripts, CI pipelines, and quick lookups.

```bash
echo "SELECT * FROM users LIMIT 10" | moedb myproj/myconn
moedb myconn -c "SELECT count(*) FROM users"
moedb --list                          # saved projects & connections
```

## How it works

```text
stdin / -c  ->  adapter  ->  stdout
```

- **stdout carries data only** (table, JSON, CSV or TSV). Notices, row
  counts and errors go to **stderr**, so `moedb ... --json | jq` stays clean.
- If `moedb` is launched with **no arguments** it runs the TUI as usual —
  one-shot mode only activates when you pass arguments.

## Selecting a connection

The connection is given as `connection-name`, or `project/connection` to be
explicit. `moedb --list` shows what is saved (name, driver, mode):

```text
work
  prod-pg            postgres   rw
  staging-pg         postgres   ro (locked)
sandbox
  local.sqlite       sqlite     rw
```

## Output formats

| Flag       | Output                                                    |
|------------|-----------------------------------------------------------|
| *(none)*   | Aligned table (default)                                   |
| `--json`   | JSON array of row objects, keys = column names            |
| `--csv`    | CSV with header, RFC-style quoting                        |
| `--tsv`    | Tab-separated, one record per line                        |

## Safety — same rules as the TUI

- **Read-only connections refuse writes** — using the same fail-closed
  classification as the interactive app (Redis/Mongo use their command
  whitelists). The refusal exits with status `2`.
- **Destructive statements** (`DROP`, `TRUNCATE`, `DELETE`/`UPDATE` without
  `WHERE`, `ALTER ... DROP`) are refused unless you pass `--yes`.
- **Writes run inside `BEGIN … COMMIT`** on transaction-capable drivers,
  exactly like the TUI's automatic transaction. Drivers without transaction
  support (Mongo, Redis) run autocommit and say so on stderr.

There are no confirmation dialogs in one-shot mode — the flags are the
dialog. That makes it honest for scripts: either you opt in with `--yes`,
or the statement never runs.

## Multiple statements

Pass several statements in one go (piped file or `-c` with `;`-separated
SQL). They run in order, and the rules differ by kind:

- **Read scripts** — every statement runs and **every result grid is
  printed**, in order. Per-statement `[n/N]` progress goes to stderr.
- **Write scripts on transaction-capable drivers** — the whole script runs
  inside **one** `BEGIN … COMMIT` (all or nothing), and only the **last**
  grid is printed, mirroring the TUI's run-all.

With `--json`, each grid becomes its own JSON array; slurp multi-statement
output into one document with `jq -s '.'`.

```bash
# schema + data in one shot, all-or-nothing
moedb mydb < schema.sql

# two reports in one pipe — both grids on stdout
echo "SELECT 1; SELECT 2;" | moedb mydb --table
```

## Exit codes

| Code | Meaning                                              |
|------|------------------------------------------------------|
| `0`  | Success                                              |
| `1`  | Connection or query error (details on stderr)        |
| `2`  | Usage or safety refusal (RO write, destructive, …)   |

## Examples

```bash
# CI sanity check: fail the job if the query errors
moedb deploy/prod -c "SELECT 1" --json > /dev/null

# Pipe a file of statements
moedb < schema.sql myproj/local

# CSV export for a spreadsheet
moedb sandbox/local -c "SELECT * FROM users" --csv > users.csv

# Machine-readable feed
echo "SELECT id, email FROM users WHERE vip" | moedb work/prod-pg --json | jq -r '.[].email'
```

:::tip
Results are capped like the TUI grid (2000 rows default; Mongo applies its
own limit). When more rows exist beyond the page, a note appears on stderr —
never on stdout, so pipes stay clean.
:::
