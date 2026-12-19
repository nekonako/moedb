use anyhow::Result;
use crossterm::{
    event::{Event, EventStream, KeyEventKind},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use futures::StreamExt;
use ratatui::{Terminal, backend::CrosstermBackend};
use std::io::{Stdout, stdout};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::action::Action;
use crate::config::Config;
use crate::effect::{self, Connections};
use crate::state::{AppState, State};
use crate::{keymap, ui, update};

pub struct App {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    state: State,
    connections: Connections,
    tx: mpsc::UnboundedSender<Action>,
    rx: mpsc::UnboundedReceiver<Action>,
    tasks: JoinSet<()>,
}

impl App {
    pub fn new(config: Config, _config_path: std::path::PathBuf) -> Result<Self> {
        enable_raw_mode()?;
        let mut out = stdout();
        execute!(out, EnterAlternateScreen)?;
        let terminal = Terminal::new(CrosstermBackend::new(out))?;

        let (tx, rx) = mpsc::unbounded_channel();

        Ok(Self {
            terminal,
            state: State::new(&config),
            connections: Connections::default(),
            tx,
            rx,
            tasks: JoinSet::new(),
        })
    }

    pub async fn run(&mut self) -> Result<()> {
        let mut events = EventStream::new();

        while self.state.app_state != AppState::Quit {
            self.terminal.draw(|f| ui::render(f, &self.state))?;

            tokio::select! {
                maybe_event = events.next() => {
                    if let Some(Ok(Event::Key(key))) = maybe_event {
                        if key.kind != KeyEventKind::Press {
                            continue;
                        }
                        for action in keymap::map(&self.state, key) {
                            self.dispatch(action);
                        }
                    }
                }
                Some(action) = self.rx.recv() => {
                    self.dispatch(action);
                }
            }
        }
        Ok(())
    }

    fn dispatch(&mut self, action: Action) {
        for effect in update::update(&mut self.state, action) {
            effect::spawn(effect, &self.connections, &self.tx, &mut self.tasks);
        }
    }

    pub fn shutdown(&mut self) -> Result<()> {
        disable_raw_mode()?;
        execute!(self.terminal.backend_mut(), LeaveAlternateScreen)?;
        Ok(())
    }
}
