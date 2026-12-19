use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::action::Action;
use crate::config::DatabaseConfig;
use crate::database::{self, Connection};

pub enum Effect {
    Connect {
        name: String,
        config: DatabaseConfig,
    },
    LoadChildren {
        path: Vec<usize>,
        name_path: Vec<String>,
    },
    LoadPreview {
        name_path: Vec<String>,
        limit: usize,
        offset: usize,
    },
    RunQuery {
        sql: String,
    },
}

pub type Connections = Arc<Mutex<HashMap<String, Box<dyn Connection>>>>;

pub fn spawn(
    effect: Effect,
    connections: &Connections,
    tx: &mpsc::UnboundedSender<Action>,
    tasks: &mut JoinSet<()>,
) {
    let tx = tx.clone();
    let connections = connections.clone();

    tasks.spawn(async move {
        match effect {
            Effect::Connect { name, config } => {
                let action = match database::connect(&config).await {
                    Ok(conn) => {
                        connections.lock().unwrap().insert(name.clone(), conn);
                        Action::Connected { name }
                    }
                    Err(e) => Action::ConnectFailed {
                        name,
                        error: e.to_string(),
                    },
                };
                let _ = tx.send(action);
            }

            Effect::LoadChildren { path, name_path } => {
                let action = {
                    let browser = {
                        let conns = connections.lock().unwrap();
                        conns.values().next().and_then(|c| c.browser())
                    };
                    match browser {
                        Some(mut b) => match b.children(&name_path).await {
                            Ok(children) => Action::ChildrenLoaded { path, children },
                            Err(e) => Action::ChildrenFailed {
                                path,
                                error: e.to_string(),
                            },
                        },
                        None => Action::ChildrenFailed {
                            path,
                            error: "browsing not supported".into(),
                        },
                    }
                };
                let _ = tx.send(action);
            }

            Effect::LoadPreview {
                name_path,
                limit,
                offset,
            } => {
                let action = {
                    let browser = {
                        let conns = connections.lock().unwrap();
                        conns.values().next().and_then(|c| c.browser())
                    };
                    let result = match browser {
                        Some(mut b) => b
                            .preview(&name_path, limit + 1, offset)
                            .await
                            .map(crate::state::ResultView::Grid)
                            .map_err(|e| e.to_string()),
                        None => Err("preview not supported".into()),
                    };
                    Action::PreviewLoaded { result }
                };
                let _ = tx.send(action);
            }

            Effect::RunQuery { sql } => {
                let start = Instant::now();
                let action = {
                    let executor = {
                        let conns = connections.lock().unwrap();
                        conns.values().next().and_then(|c| c.executor())
                    };
                    let result = match executor {
                        Some(mut e) => e.query(&sql).await.map_err(|e| e.to_string()),
                        None => Err("query execution not supported".into()),
                    };
                    Action::QueryFinished {
                        result,
                        duration_ms: start.elapsed().as_millis(),
                    }
                };
                let _ = tx.send(action);
            }
        }
    });
}
