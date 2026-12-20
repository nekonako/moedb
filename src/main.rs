mod action;
mod app;
mod cli;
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
    // One-shot mode: any CLI arguments (or `--list`) skip the TUI entirely
    // and pipe SQL stdin -> adapter -> stdout for scripts/CI.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        return match cli::run(args).await {
            Ok(()) => Ok(()),
            Err(err) => {
                // Usage/safety refusals exit 2; anything else (connect,
                // query errors) exits 1.
                eprintln!("error: {err:#}");
                let refused = err
                    .chain()
                    .any(|e| e.downcast_ref::<cli::Refusal>().is_some());
                std::process::exit(if refused { 2 } else { 1 });
            }
        };
    }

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
