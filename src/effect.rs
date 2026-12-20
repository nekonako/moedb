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
    },
    ToggleTransaction {
        connection_name: String,
        sql: &'static str,
        target_active: bool,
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
                        Action::Connected { name, language, caps }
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

            Effect::LoadSchemaPath { connection_name, name_path } => {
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
            } => {
                let start = Instant::now();
                let executor = {
                    let conns = connections.lock().unwrap();
                    conns.get(&connection_name).and_then(|c| c.executor())
                };
                let (result, cancelled) = match executor {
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
                    Some(mut e) => match e.query(&sql).await {
                        Ok(ResultView::Text(msg)) => Ok(msg),
                        Ok(_) => Ok("OK".into()),
                        Err(err) => Err(err.detailed()),
                    },
                    None => Err("execution not supported".into()),
                };

                let refresh_result = if exec_res.is_ok() {
                    match browser {
                        Some(mut b) => Some(b.preview(&name_path, &opts).await.map_err(|e| e.detailed())),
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

            Effect::ToggleTransaction {
                connection_name,
                sql,
                target_active,
            } => {
                let executor = {
                    let conns = connections.lock().unwrap();
                    conns.get(&connection_name).and_then(|c| c.executor())
                };
                let result = match executor {
                    Some(mut e) => match e.query(sql).await {
                        Ok(ResultView::Text(m)) => Ok(m),
                        Ok(_) => Ok(sql.trim_end_matches(';').to_string()),
                        Err(err) => Err(err.detailed()),
                    },
                    None => Err("transactions not supported".into()),
                };
                let _ = tx.send(Action::TransactionChanged {
                    connection_name,
                    active: target_active,
                    result,
                });
            }

            Effect::CancelQuery { connection_name } => {
                let canceller = {
                    let conns = connections.lock().unwrap();
                    conns.get(&connection_name).and_then(|c| c.query_canceller())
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
