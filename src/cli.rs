//! One-shot mode: SQL in via stdin or `-c`, adapter executes, results to
//! stdout. No TUI — designed for scripts, pipes and CI.
//!
//! ```text
//! echo "SELECT 1" | moedb myconn          # stdin pipeline
//! moedb myconn -c "SELECT 1" --json       # inline + machine output
//! moedb --list                            # saved projects & connections
//! ```
//!
//! Conventions: **stdout carries data only** (tables/JSON/CSV), everything
//! else (notices, errors) goes to stderr so `moedb … | jq` stays clean.
//! Safety mirrors the TUI: read-only connections refuse writes (per-driver
//! classification), destructive statements need an explicit `--yes`, and
//! writes on transaction-capable drivers run inside BEGIN…COMMIT.
//!
//! Exit codes: `0` success, `1` connection/query error, `2` usage/safety
//! refusal.

use std::io::{IsTerminal, Read, Write};

use anyhow::{Context, Result, anyhow};

use crate::config::{Config, ConnectionConfig};
use crate::database::{
    adapters::postgres::sql_split::split_statements,
    connect,
    result_view::ResultView,
    sql_safety,
    value::{QueryResult, Value},
};
use crate::mode::DbMode;

/// Usage or safety refusal — exits with status 2 (distinct from query /
/// connection failures, which exit 1).
#[derive(Debug)]
pub struct Refusal(pub String);

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for Refusal {}

/// Machine-readable output format for result grids.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Table,
    Json,
    Csv,
    Tsv,
}

const USAGE: &str = "\
moedb — one-shot query mode

Usage:
  moedb <connection>                run SQL from stdin against a connection
  moedb -c \"SQL\" <connection>       run an inline statement
  moedb --list                      list saved projects & connections

Arguments:
  <connection>            connection name, or \"project/connection\"
  -c, --command <SQL>     SQL to execute (default: read all of stdin)
      --json              JSON output (array of row objects)
      --csv               CSV output (header + rows, RFC-style quoting)
      --tsv               tab-separated output
      --table             aligned table (default)
  -y, --yes               allow destructive statements (DROP/TRUNCATE/…)
  -l, --list              list connections and exit
  -h, --help              show this help

Exit codes: 0 ok · 1 connection/query error · 2 usage/safety refusal.
Data goes to stdout; notices and errors go to stderr.";

/// Parse argv into a request. Returns `Err(message)` on usage errors
/// (caller prints it and exits 2).
struct Request {
    /// Connection name, optionally `project/name`.
    target: String,
    /// SQL from `-c` (stdin wins only when `-c` is absent).
    command: Option<String>,
    format: Format,
    allow_destructive: bool,
    list: bool,
}

fn parse_args(args: &[String]) -> std::result::Result<Request, String> {
    let mut req = Request {
        target: String::new(),
        command: None,
        format: Format::Table,
        allow_destructive: false,
        list: false,
    };
    let mut format_seen = false;
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-c" | "--command" => {
                i += 1;
                req.command = Some(args.get(i).cloned().ok_or("-c requires a value")?);
            }
            "-y" | "--yes" => req.allow_destructive = true,
            "-l" | "--list" => req.list = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            "--json" | "--csv" | "--tsv" | "--table" => {
                if format_seen {
                    return Err(
                        "conflicting output formats (pick one of --json/--csv/--tsv/--table)"
                            .into(),
                    );
                }
                format_seen = true;
                req.format = match a {
                    "--json" => Format::Json,
                    "--csv" => Format::Csv,
                    "--tsv" => Format::Tsv,
                    _ => Format::Table,
                };
            }
            other if other.starts_with('-') && other.len() > 1 => {
                return Err(format!("unknown option {other}"));
            }
            other => {
                if req.target.is_empty() {
                    req.target = other.to_string();
                } else {
                    return Err(format!("unexpected extra argument {other:?}"));
                }
            }
        }
        i += 1;
    }
    if !req.list && req.target.is_empty() {
        return Err("missing <connection> — see `moedb --list` (or `moedb -h`)".to_string());
    }
    Ok(req)
}

/// Resolve a target (`name` or `project/name`) to its connection config.
fn resolve_connection<'a>(
    config: &'a Config,
    target: &str,
) -> Option<(&'a str, &'a ConnectionConfig)> {
    if let Some((proj, conn)) = target.split_once('/') {
        return config.projects.iter().find_map(|p| {
            (p.name == proj)
                .then(|| p.connections.iter())?
                .find(|c| c.name == conn)
                .map(|c| (p.name.as_str(), c))
        });
    }
    let mut found: Option<(&'a str, &'a ConnectionConfig)> = None;
    for p in &config.projects {
        if let Some(c) = p.connections.iter().find(|c| c.name == target) {
            // Ambiguity only matters when the same bare name maps to two
            // different projects; keep the first but record the collision.
            if found.is_some() {
                return Some(("", found?.1));
            }
            found = Some((&p.name, c));
        }
    }
    found
}

fn mode_label(m: DbMode) -> &'static str {
    match m {
        DbMode::ReadOnly => "ro",
        DbMode::ReadWrite => "rw",
    }
}

fn print_list(config: &Config) -> Result<()> {
    let out = std::io::stdout();
    let mut out = out.lock();
    if config.projects.is_empty() {
        writeln!(out, "no projects configured — open moedb to create one")?;
        return Ok(());
    }
    for p in &config.projects {
        writeln!(out, "{}", p.name)?;
        for c in &p.connections {
            let mode = c
                .locked_mode
                .or(c.default_mode)
                .unwrap_or(DbMode::ReadWrite);
            let locked = c.locked_mode.is_some() && mode == c.locked_mode.unwrap();
            writeln!(
                out,
                "  {:<20} {:<10} {:<2}{}",
                c.name,
                c.database.driver_key(),
                mode_label(mode),
                if locked { " (locked)" } else { "" }
            )?;
        }
    }
    Ok(())
}

/// Read SQL from stdin (non-interactive) or use `-c`. Err is a usage
/// refusal (caller maps it to [`Refusal`]).
fn take_sql(command: Option<String>) -> std::result::Result<String, String> {
    if let Some(sql) = command {
        return Ok(sql);
    }
    if std::io::stdin().is_terminal() {
        return Err(
            "no SQL given — pass -c \"SQL\" or pipe statements on stdin (see `moedb -h`)"
                .to_string(),
        );
    }
    let mut buf = String::new();
    std::io::stdin()
        .read_to_string(&mut buf)
        .map_err(|e| format!("failed to read SQL from stdin: {e}"))?;
    if buf.trim().is_empty() {
        return Err("stdin was empty — nothing to run".to_string());
    }
    Ok(buf)
}

/// Minimal RFC-4180-ish CSV quoting.
fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Render one result grid in the requested format.
fn render_grid(qr: &QueryResult, format: Format) -> String {
    let mut out = String::new();
    match format {
        Format::Json => {
            let items: Vec<serde_json::Value> = qr
                .rows
                .iter()
                .map(|row| {
                    let mut obj = serde_json::Map::new();
                    for (col, cell) in qr.columns.iter().zip(row) {
                        obj.insert(col.name.clone(), cell.to_json_value());
                    }
                    serde_json::Value::Object(obj)
                })
                .collect();
            let json = serde_json::to_string_pretty(&serde_json::Value::Array(items))
                .unwrap_or_else(|e| format!("[] // {e}"));
            out.push_str(&json);
            out.push('\n');
            return out;
        }
        Format::Csv | Format::Tsv => {
            let sep = if format == Format::Csv { "," } else { "\t" };
            let names: Vec<String> = qr.columns.iter().map(|c| csv_field(&c.name)).collect();
            out.push_str(&names.join(sep));
            out.push('\n');
            for row in &qr.rows {
                let cells: Vec<String> = row
                    .iter()
                    .map(|v| match v {
                        Value::Null => String::new(),
                        other => {
                            let s = other.to_string();
                            if format == Format::Csv {
                                csv_field(&s)
                            } else {
                                // Keep TSV one-cell-per-line even for messy values.
                                s.replace(['\t', '\r', '\n'], " ")
                            }
                        }
                    })
                    .collect();
                out.push_str(&cells.join(sep));
                out.push('\n');
            }
            return out;
        }
        Format::Table => {
            let mut widths: Vec<usize> =
                qr.columns.iter().map(|c| c.name.chars().count()).collect();
            for row in &qr.rows {
                for (i, cell) in row.iter().enumerate() {
                    let len = cell.to_string().chars().count();
                    if i < widths.len() && len > widths[i] {
                        widths[i] = len;
                    }
                }
            }
            const MAX_CELL: usize = 80;
            widths.iter_mut().for_each(|w| *w = (*w).min(MAX_CELL));
            let fmt_row = |cells: &[String]| -> String {
                cells
                    .iter()
                    .zip(&widths)
                    .map(|(s, w)| {
                        let truncated: String = s.chars().take(*w).collect();
                        let pad = w.saturating_sub(truncated.chars().count());
                        format!("{truncated}{}", " ".repeat(pad))
                    })
                    .collect::<Vec<_>>()
                    .join("  ")
                    .trim_end()
                    .to_string()
            };
            let header: Vec<String> = qr.columns.iter().map(|c| c.name.clone()).collect();
            out.push_str(&fmt_row(&header));
            out.push('\n');
            let sep: String = widths
                .iter()
                .map(|w| "-".repeat(*w))
                .collect::<Vec<_>>()
                .join("  ");
            out.push_str(sep.trim_end());
            out.push('\n');
            for row in &qr.rows {
                let cells: Vec<String> = row.iter().map(|v| v.to_string()).collect();
                out.push_str(&fmt_row(&cells));
                out.push('\n');
            }
        }
    }
    out
}

/// Render a non-grid view (Text/Scalar/List/Map/Document) as plain text.
fn render_view(view: ResultView, format: Format) -> String {
    match view {
        ResultView::Grid(qr) => render_grid(&qr, format),
        ResultView::Text(s) => format!("{s}\n"),
        ResultView::Scalar(v) => format!("{v}\n"),
        ResultView::Document(s) => format!("{s}\n"),
        ResultView::List(items) => {
            items
                .iter()
                .map(|v| match format {
                    Format::Json => v.to_json_value().to_string(),
                    _ => v.to_string(),
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
        }
        ResultView::Map(pairs) => {
            pairs
                .iter()
                .map(|(k, v)| match format {
                    Format::Tsv | Format::Csv => format!("{k}\t{v}"),
                    Format::Json => format!("{k}: {v}"),
                    Format::Table => format!("{k}: {v}"),
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
        }
    }
}

/// Effective mode for a connection (locked beats default; RW is the base).
fn effective_mode(c: &ConnectionConfig) -> DbMode {
    c.locked_mode
        .or(c.default_mode)
        .unwrap_or(DbMode::ReadWrite)
}

/// Run the one-shot request. Err(_) = usage error (exit 2 handled by main).
pub async fn run(args: Vec<String>) -> Result<()> {
    let req = parse_args(&args).map_err(Refusal)?;

    let config_path = crate::config::default_path();
    let config = crate::config::load(&config_path)
        .with_context(|| format!("failed to load config {}", config_path.display()))?;

    if req.list {
        return print_list(&config);
    }

    let Some((project, conn_cfg)) = resolve_connection(&config, &req.target) else {
        return Err(Refusal(format!(
            "connection {:?} not found — run `moedb --list` to see saved connections",
            req.target
        ))
        .into());
    };
    if project.is_empty() {
        return Err(Refusal(format!(
            "ambiguous connection name {:?} — qualify it as \"project/connection\"",
            req.target
        ))
        .into());
    }
    let sql = take_sql(req.command).map_err(Refusal)?;

    // Connect (language is only known once the driver is live).
    let conn = connect(&conn_cfg.database)
        .await
        .map_err(|e| anyhow!("{}", e.detailed()))?;
    let language = conn.language();
    let caps = conn.capabilities();

    // Server-side read-only enforcement (PostgreSQL), mirroring the TUI.
    let mode = effective_mode(conn_cfg);
    if mode == DbMode::ReadOnly
        && caps.server_read_only
        && let Some(mut e) = conn.executor()
    {
        let _ = e.query("SET default_transaction_read_only = on;").await;
    }

    // App-side guard: read-only connections refuse write statements, with
    // the same fail-closed classification the TUI uses.
    let write = match language {
        crate::database::language::QueryLanguage::RedisCli => {
            !sql_safety::redis_command_is_read(&sql)
        }
        crate::database::language::QueryLanguage::MongoShell => {
            !sql_safety::mongo_command_is_read(&sql)
        }
        crate::database::QueryLanguage::Sql => sql_safety::classify_write(&sql).is_some(),
    };
    if mode == DbMode::ReadOnly && write {
        return Err(Refusal(format!(
            "read-only connection {project}/{} blocks write statements",
            conn_cfg.name
        ))
        .into());
    }

    // Destructive statements need an explicit --yes (no dialogs in one-shot).
    if caps.sql_guards
        && let Some(reason) = sql_safety::classify_destructive(&sql)
    {
        if !req.allow_destructive {
            return Err(Refusal(format!(
                "destructive statement ({reason}) — pass --yes to confirm, or run it in the TUI"
            ))
            .into());
        }
        eprintln!("[moedb] --yes given: running destructive statement ({reason})");
    }

    let mut exec = match conn.executor() {
        Some(e) => e,
        None => {
            return Err(Refusal(format!(
                "driver '{}' does not support query execution",
                conn_cfg.database.driver_key()
            ))
            .into());
        }
    };

    // Per-statement stderr notice: rows for grids, OK otherwise. Truncation
    // (visible in the TUI via has_more) is surfaced too.
    let notice = |v: &ResultView| match v {
        ResultView::Grid(qr) => {
            if qr.has_more {
                eprintln!(
                    "[moedb] more rows exist beyond the returned page — raise the limit or narrow the query"
                );
            }
            eprintln!(
                "[moedb] {} row{} returned",
                qr.rows.len(),
                if qr.rows.len() == 1 { "" } else { "s" }
            );
        }
        _ => {
            if write {
                eprintln!("[moedb] OK");
            }
        }
    };

    // Multi-statement SQL scripts run statement-by-statement so every result
    // grid reaches stdout (`moedb mydb < queries.sql` shows all output).
    // Exception: writes on transaction-capable drivers run the whole script
    // inside one BEGIN…COMMIT (the driver splits internally) and only the
    // last grid is printed, matching the TUI's run-all semantics.
    let stmts = match language {
        crate::database::language::QueryLanguage::Sql => split_statements(&sql),
        _ => Vec::new(),
    };
    let multi = stmts.len() > 1;
    if write && !caps.transactions {
        eprintln!(
            "[moedb] driver '{}' has no transaction support — running with autocommit",
            conn_cfg.database.driver_key()
        );
    }

    let mut rendered: Vec<String> = Vec::new();
    if write && caps.transactions {
        let (res, _) = crate::effect::run_in_transaction(&mut exec, &sql).await;
        let view = res.map_err(|e| anyhow!(e))?;
        if multi {
            eprintln!(
                "[moedb] script of {} statements run in one transaction — last grid printed",
                stmts.len()
            );
        }
        notice(&view);
        rendered.push(render_view(view, req.format));
    } else if multi {
        for (idx, st) in stmts.iter().enumerate() {
            let view = exec.query(st.text).await.map_err(|e| anyhow!(e))?;
            eprintln!("[moedb] [{}/{}]", idx + 1, stmts.len());
            notice(&view);
            rendered.push(render_view(view, req.format));
        }
    } else {
        let view = exec.query(&sql).await.map_err(|e| e)?;
        notice(&view);
        rendered.push(render_view(view, req.format));
    }

    let rendered = rendered.join("\n");
    std::io::stdout()
        .write_all(rendered.as_bytes())
        .context("failed to write result to stdout")?;
    Ok(())
}
