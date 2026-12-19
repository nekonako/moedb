mod action;
mod app;
mod config;
mod database;
mod effect;
mod keymap;
mod state;
mod ui;
mod update;

use app::App;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config_path = config::default_path();
    let config = config::load(&config_path)?;

    let mut app = App::new(config, config_path)?;
    let result = app.run().await;
    app.shutdown()?;
    result
}
