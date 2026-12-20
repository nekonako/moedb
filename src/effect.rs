use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::action::Action;
use crate::clipboard;
use crate::config::{self, Config, DatabaseConfig};
use crate::database::adapters::postgres::projection::build_explain_sql;
use crate::database::{self, Connection, PreviewOptions, ResultView, export};
use crate::storage::{self, SavedQuery};

pub enum Effect {
    Connect {
        name: String,
        config: DatabaseConfig,
    },
    Disconnect {
        name: String,
    },
    SaveConfig {
        config: Config,
        path: PathBuf,
        message: String,
    },
    SaveHistory {
        entries: Vec<String>,
        path: PathBuf,
    },
    SaveQueries {
        queries: Vec<SavedQuery>,
        path: PathBuf,
    },
    LoadChildren {
        connection_name: String,
        path: Vec<usize>,
        name_path: Vec<String>,
    },
    /// Fetch schema contents (tables of a schema, or columns of a table) for
    /// the autocomplete cache — independent of the explorer tree indices.
    LoadSchemaPath {
        connection_name: String,
        name_path: Vec<String>,
    },
    LoadPreview {
        connection_name: String,
        tab_id: u64,
        request_id: u64,
        name_path: Vec<String>,
        opts: PreviewOptions,
    },
    LoadInfo {
        connection_name: String,
        tab_id: u64,
        request_id: u64,
        name_path: Vec<String>,
    },
    BuildSampleQuery {
        connection_name: String,
        name_path: Vec<String>,
        title: String,
        limit: usize,
    },
    RunQuery {
        connection_name: String,
        tab_id: u64,
        request_id: u64,
        sql: String,
        /// Wrap the statement in `BEGIN` … `COMMIT` (read-write mode on
        /// transaction-capable drivers), rolling back automatically on error.
        auto_tx: bool,
    },
    RunExplain {
        connection_name: String,
        tab_id: u64,
        request_id: u64,
        sql: String,
    },
    RunDmlAndRefresh {
        connection_name: String,
        tab_id: u64,
        request_id: u64,
        name_path: Vec<String>,
        sql: String,
        opts: PreviewOptions,
        /// Wrap the statement in `BEGIN` … `COMMIT` (see [`Effect::RunQuery`]).
        auto_tx: bool,
    },
    /// Push `SET default_transaction_read_only = on|off` (PostgreSQL server-side guard).
    SetServerReadOnly {
        connection_name: String,
        read_only: bool,
    },
    CancelQuery {
        connection_name: String,
    },
    ExportResult {
        view: ResultView,
        path: PathBuf,
    },
    CopyToClipboard {
        text: String,
    },
}

pub type Connections = Arc<Mutex<HashMap<String, Box<dyn Connection>>>>;

pub fn spawn(
    effect: Effect,
    connections: &Connections,
    tx: &mpsc::UnboundedSender<Action>,
    tasks: &mut JoinSet<()>,
) {
    if let Effect::CopyToClipboard { text } = effect {
        clipboard::copy_osc52(&text);
        return;
    }
    if let Effect::Disconnect { name } = effect {
        connections.lock().unwrap().remove(&name);
        return;
    }

    let tx = tx.clone();
    let connections = connections.clone();

    tasks.spawn(async move {
        match effect {
            Effect::Connect { name, config } => {
                let action = match database::connect(&config).await {
                    Ok(conn) => {
                        let language = conn.language();
                        let caps = conn.capabilities();
                        connections.lock().unwrap().insert(name.clone(), conn);
                        Action::Connected {
                            name,
                            language,
                            caps,
                        }
                    }
                    Err(e) => Action::ConnectFailed {
                        name,
                        error: e.to_string(),
                    },
                };
                let _ = tx.send(action);
            }

            Effect::SaveConfig {
                config,
                path,
                message,
            } => {
                let action = match config::save(&config, &path) {
                    Ok(()) => Action::ConfigSaved {
                        items: config.connections,
                        message,
                    },
                    Err(e) => Action::ConfigSaveFailed {
                        error: e.to_string(),
                    },
                };
                let _ = tx.send(action);
            }

            Effect::SaveHistory { entries, path } => {
                if let Err(e) = storage::save_history(&entries, &path) {
                    tracing::warn!("failed to persist history: {e}");
                }
            }

            Effect::SaveQueries { queries, path } => {
                if let Err(e) = storage::save_queries(&queries, &path) {
                    tracing::warn!("failed to persist saved queries: {e}");
                }
            }

            Effect::LoadChildren {
                connection_name,
                path,
                name_path,
            } => {
                let browser = {
                    let conns = connections.lock().unwrap();
                    match conns.get(&connection_name) {
                        Some(c) if !c.is_alive() => {
                            let _ = tx.send(Action::ChildrenFailed {
                                connection_name,
                                path,
                                error: "connection closed — press C to reconnect".into(),
                            });
                            return;
                        }
                        Some(c) => c.browser(),
                        None => None,
                    }
                };
                let action = match browser {
                    Some(mut b) => match b.children(&name_path).await {
                        Ok(children) => Action::ChildrenLoaded {
                            connection_name,
                            path,
                            name_path,
                            children,
                        },
                        Err(e) => Action::ChildrenFailed {
                            connection_name,
                            path,
                            error: e.detailed(),
                        },
                    },
                    None => Action::ChildrenFailed {
                        connection_name,
                        path,
                        error: "browsing not supported".into(),
                    },
                };
                let _ = tx.send(action);
            }

            Effect::LoadSchemaPath {
                connection_name,
                name_path,
            } => {
                let browser = {
                    let conns = connections.lock().unwrap();
                    match conns.get(&connection_name) {
                        Some(c) if !c.is_alive() => {
                            let _ = tx.send(Action::SchemaLoadFailed {
                                connection_name,
                                name_path,
                                error: "connection closed — press C to reconnect".into(),
                            });
                            return;
                        }
                        Some(c) => c.browser(),
                        None => None,
                    }
                };
                let action = match browser {
                    Some(mut b) => match b.children(&name_path).await {
                        Ok(children) => Action::ColumnsLoaded {
                            connection_name,
                            name_path,
                            children,
                        },
                        Err(e) => Action::SchemaLoadFailed {
                            connection_name,
                            name_path,
                            error: e.detailed(),
                        },
                    },
                    None => Action::SchemaLoadFailed {
                        connection_name,
                        name_path,
                        error: "browsing not supported".into(),
                    },
                };
                let _ = tx.send(action);
            }

            Effect::LoadPreview {
                connection_name,
                tab_id,
                request_id,
                name_path,
                opts,
            } => {
                let browser = {
                    let conns = connections.lock().unwrap();
                    match conns.get(&connection_name) {
                        Some(c) if !c.is_alive() => {
                            let _ = tx.send(Action::PreviewLoaded {
                                tab_id,
                                request_id,
                                result: Err("connection closed — press C to reconnect".into()),
                            });
                            return;
                        }
                        Some(c) => c.browser(),
                        None => None,
                    }
                };
                let result = match browser {
                    Some(mut b) => b.preview(&name_path, &opts).await.map_err(|e| e.detailed()),
                    None => Err("preview not supported".into()),
                };
                let _ = tx.send(Action::PreviewLoaded {
                    tab_id,
                    request_id,
                    result,
                });
            }

            Effect::LoadInfo {
                connection_name,
                tab_id,
                request_id,
                name_path,
            } => {
                let browser = {
                    let conns = connections.lock().unwrap();
                    match conns.get(&connection_name) {
                        Some(c) if !c.is_alive() => {
                            let _ = tx.send(Action::InfoLoaded {
                                tab_id,
                                request_id,
                                result: Err("connection closed — press C to reconnect".into()),
                            });
                            return;
                        }
                        Some(c) => c.browser(),
                        None => None,
                    }
                };
                let result = match browser {
                    Some(mut b) => b.describe(&name_path).await.map_err(|e| e.detailed()),
                    None => Err("describe not supported".into()),
                };
                let _ = tx.send(Action::InfoLoaded {
                    tab_id,
                    request_id,
                    result,
                });
            }

            Effect::BuildSampleQuery {
                connection_name,
                name_path,
                title,
                limit,
            } => {
                let browser = {
                    let conns = connections.lock().unwrap();
                    conns.get(&connection_name).and_then(|c| c.browser())
                };
                if let Some(b) = browser
                    && let Ok(sql) = b.sample_query(&name_path, limit)
                {
                    let _ = tx.send(Action::SampleQueryReady {
                        connection_name,
                        title,
                        sql,
                    });
                }
            }

            Effect::RunQuery {
                connection_name,
                tab_id,
                request_id,
                sql,
                auto_tx,
            } => {
                let start = Instant::now();
                let executor = {
                    let conns = connections.lock().unwrap();
                    conns.get(&connection_name).and_then(|c| c.executor())
                };
                let (result, cancelled) = match executor {
                    Some(mut e) if auto_tx => run_in_transaction(&mut e, &sql).await,
                    Some(mut e) => match e.query(&sql).await {
                        Ok(view) => (Ok(view), false),
                        Err(err) => {
                            let is_cancel = err.is_cancelled();
                            (Err(err.detailed()), is_cancel)
                        }
                    },
                    None => (Err("query execution not supported".into()), false),
                };
                let _ = tx.send(Action::QueryFinished {
                    tab_id,
                    request_id,
                    result,
                    cancelled,
                    duration_ms: start.elapsed().as_millis(),
                });
            }

            Effect::RunExplain {
                connection_name,
                tab_id,
                request_id,
                sql,
            } => {
                let start = Instant::now();
                let executor = {
                    let conns = connections.lock().unwrap();
                    conns.get(&connection_name).and_then(|c| c.executor())
                };
                let explain_sql = build_explain_sql(&sql);
                let result = match executor {
                    Some(mut e) => match e.query(&explain_sql).await {
                        Ok(ResultView::Grid(g)) => {
                            let mut lines = Vec::with_capacity(g.rows.len() + 3);
                            lines.push(format!("QUERY PLAN  ({explain_sql})"));
                            lines.push("─".repeat(72));
                            for row in g.rows {
                                if let Some(v) = row.first() {
                                    lines.push(v.to_string());
                                }
                            }
                            Ok(ResultView::Document(lines.join("\n")))
                        }
                        Ok(other) => Ok(other),
                        Err(err) => Err(err.detailed()),
                    },
                    None => Err("explain not supported".into()),
                };
                let _ = tx.send(Action::PlanLoaded {
                    tab_id,
                    request_id,
                    result,
                    duration_ms: start.elapsed().as_millis(),
                });
            }

            Effect::RunDmlAndRefresh {
                connection_name,
                tab_id,
                request_id,
                name_path,
                sql,
                opts,
                auto_tx,
            } => {
                let (executor, browser) = {
                    let conns = connections.lock().unwrap();
                    let conn = conns.get(&connection_name);
                    (
                        conn.and_then(|c| c.executor()),
                        conn.and_then(|c| c.browser()),
                    )
                };
                let exec_res = match executor {
                    Some(mut e) if auto_tx => run_in_transaction(&mut e, &sql)
                        .await
                        .0
                        .map(|v| match v {
                            ResultView::Text(msg) => msg,
                            _ => "OK".into(),
                        }),
                    Some(mut e) => match e.query(&sql).await {
                        Ok(ResultView::Text(msg)) => Ok(msg),
                        Ok(_) => Ok("OK".into()),
                        Err(err) => Err(err.detailed()),
                    },
                    None => Err("execution not supported".into()),
                };

                let refresh_result = if exec_res.is_ok() {
                    match browser {
                        Some(mut b) => {
                            Some(b.preview(&name_path, &opts).await.map_err(|e| e.detailed()))
                        }
                        None => None,
                    }
                } else {
                    None
                };

                let _ = tx.send(Action::DmlFinished {
                    tab_id,
                    request_id,
                    result: exec_res,
                    refresh_result,
                });
            }

            Effect::SetServerReadOnly {
                connection_name,
                read_only,
            } => {
                let stmt = if read_only {
                    "SET default_transaction_read_only = on;"
                } else {
                    "SET default_transaction_read_only = off;"
                };
                let executor = {
                    let conns = connections.lock().unwrap();
                    conns.get(&connection_name).and_then(|c| c.executor())
                };
                match executor {
                    Some(mut e) => {
                        if let Err(err) = e.query(stmt).await {
                            tracing::warn!(
                                "server read-only guard failed for {connection_name}: {err}"
                            );
                        }
                    }
                    None => {
                        tracing::warn!(
                            "no executor for server read-only guard ({connection_name})"
                        );
                    }
                }
            }

            Effect::CancelQuery { connection_name } => {
                let canceller = {
                    let conns = connections.lock().unwrap();
                    conns
                        .get(&connection_name)
                        .and_then(|c| c.query_canceller())
                };
                let result = match canceller {
                    Some(c) => c.cancel().await.map_err(|e| e.to_string()),
                    None => Err("cancellation not supported".into()),
                };
                let _ = tx.send(Action::CancelFinished { result });
            }

            Effect::ExportResult { view, path } => {
                let path_str = path.display().to_string();
                let result = export::export_view(&view, &path).map_err(|e| e.to_string());
                let _ = tx.send(Action::ExportFinished {
                    path: path_str,
                    result,
                });
            }

            Effect::CopyToClipboard { .. } | Effect::Disconnect { .. } => unreachable!(),
        }
    });
}

/// Execute `sql` wrapped in an automatic transaction: `BEGIN` … `COMMIT`,
/// rolling back on any error. Read-write mode wraps every statement run in
/// its own transaction so a partial batch can never linger open.
async fn run_in_transaction(
    e: &mut Box<dyn crate::database::connection::QueryExecutor>,
    sql: &str,
) -> (Result<crate::database::ResultView, String>, bool) {
    if let Err(err) = e.query("BEGIN;").await {
        return (Err(err.detailed()), err.is_cancelled());
    }
    let result = e.query(sql).await;
    match result {
        Ok(view) => match e.query("COMMIT;").await {
            Ok(_) => (Ok(view), false),
            Err(err) => {
                let _ = e.query("ROLLBACK;").await;
                (Err(err.detailed()), err.is_cancelled())
            }
        },
        Err(err) => {
            let _ = e.query("ROLLBACK;").await;
            (Err(err.detailed()), err.is_cancelled())
        }
    }
}
