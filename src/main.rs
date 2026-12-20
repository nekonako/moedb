mod action;
mod app;
mod clipboard;
mod completion;
mod config;
mod database;
mod effect;
mod keymap;
mod mode;
mod state;
mod storage;
mod ui;
mod update;

use app::App;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config_path = config::default_path();
    let config = config::load(&config_path)?;
    let history_path = storage::history_path();
    let saved_queries_path = storage::saved_queries_path();
    let history = storage::load_history(&history_path);
    let saved_queries = storage::load_saved_queries(&saved_queries_path);

    let mut app = App::new(
        config,
        config_path,
        history_path,
        saved_queries_path,
        history,
        saved_queries,
    )?;
    app.run().await
}
