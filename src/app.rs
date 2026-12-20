use std::io::{Stdout, stdout};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use crossterm::{
    event::{
        DisableMouseCapture, EnableMouseCapture, Event, EventStream, KeyEventKind, MouseButton,
        MouseEvent, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use futures::StreamExt;
use ratatui::{Terminal, backend::CrosstermBackend, layout::Rect};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::action::{Action, SplitDrag};
use crate::config::Config;
use crate::effect::{self, Connections};
use crate::state::{AppState, Dialog, Focus, Screen, State};
use crate::storage::SavedQuery;
use crate::ui::screens::workspace::compute_layout;
use crate::{keymap, ui, update};

pub struct App {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    state: State,
    connections: Connections,
    tx: mpsc::UnboundedSender<Action>,
    rx: mpsc::UnboundedReceiver<Action>,
    tasks: JoinSet<()>,
}

fn restore_terminal() {
    let _ = disable_raw_mode();
    let mut out = stdout();
    let _ = execute!(out, DisableMouseCapture, LeaveAlternateScreen);
}

impl App {
    pub fn new(
        config: Config,
        config_path: PathBuf,
        history_path: PathBuf,
        saved_queries_path: PathBuf,
        global_history: Vec<String>,
        saved_queries: Vec<SavedQuery>,
    ) -> Result<Self> {
        enable_raw_mode()?;
        let mut out = stdout();
        if let Err(err) = execute!(out, EnterAlternateScreen, EnableMouseCapture) {
            let _ = disable_raw_mode();
            return Err(err.into());
        }

        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore_terminal();
            prev_hook(info);
        }));

        let terminal = Terminal::new(CrosstermBackend::new(out))?;
        let (tx, rx) = mpsc::unbounded_channel();

        Ok(Self {
            terminal,
            state: State::new(
                &config,
                config_path,
                history_path,
                saved_queries_path,
                global_history,
                saved_queries,
            ),
            connections: Connections::default(),
            tx,
            rx,
            tasks: JoinSet::new(),
        })
    }

    pub async fn run(&mut self) -> Result<()> {
        let mut events = EventStream::new();
        let mut ticker = tokio::time::interval(Duration::from_millis(100));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        while self.state.app_state != AppState::Quit {
            self.reap_tasks();
            if let Ok(size) = self.terminal.size() {
                self.state.last_term_size = (size.width, size.height);
            }
            self.terminal.draw(|f| ui::render(f, &self.state))?;

            tokio::select! {
                maybe_event = events.next() => {
                    match maybe_event {
                        Some(Ok(Event::Key(key))) => {
                            if key.kind != KeyEventKind::Press {
                                continue;
                            }
                            for action in keymap::map(&self.state, key) {
                                self.dispatch(action);
                            }
                        }
                        Some(Ok(Event::Mouse(mouse))) => {
                            for action in map_mouse(&self.state, mouse) {
                                self.dispatch(action);
                            }
                        }
                        Some(Ok(Event::Resize(w, h))) => {
                            self.state.last_term_size = (w, h);
                        }
                        _ => {}
                    }
                }
                Some(action) = self.rx.recv() => {
                    self.dispatch(action);
                }
                _ = ticker.tick(), if self.state.should_tick() => {
                    self.dispatch(Action::Tick);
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

    fn reap_tasks(&mut self) {
        while self.tasks.try_join_next().is_some() {}
    }
}

impl Drop for App {
    fn drop(&mut self) {
        restore_terminal();
    }
}

fn contains(rect: Rect, x: u16, y: u16) -> bool {
    x >= rect.x && x < rect.right() && y >= rect.y && y < rect.bottom()
}

fn map_mouse(state: &State, mouse: MouseEvent) -> Vec<Action> {
    let x = mouse.column;
    let y = mouse.row;

    // Active modals capture scroll wheel
    if let Some(dialog) = &state.dialog {
        return match mouse.kind {
            MouseEventKind::ScrollDown => match dialog {
                Dialog::Inspect { .. } => vec![Action::InspectScroll(3)],
                Dialog::CommandPalette(_) => vec![Action::PaletteMove(1)],
                _ => vec![],
            },
            MouseEventKind::ScrollUp => match dialog {
                Dialog::Inspect { .. } => vec![Action::InspectScroll(-3)],
                Dialog::CommandPalette(_) => vec![Action::PaletteMove(-1)],
                _ => vec![],
            },
            _ => vec![],
        };
    }

    if state.screen == Screen::Connections {
        return match mouse.kind {
            MouseEventKind::ScrollDown => vec![Action::ConnectionMove(1)],
            MouseEventKind::ScrollUp => vec![Action::ConnectionMove(-1)],
            _ => vec![],
        };
    }

    let (w, h) = state.last_term_size;
    let rects = compute_layout(Rect::new(0, 0, w, h), state);

    match mouse.kind {
        MouseEventKind::Drag(MouseButton::Left) => match state.drag_split {
            Some(SplitDrag::ExplorerWidth) => {
                let w = state.last_term_size.0.max(1);
                let pct = (u64::from(x) * 100 / u64::from(w)).min(100) as u8;
                vec![Action::SplitDragMove(pct)]
            }
            Some(SplitDrag::EditorHeight) => {
                if let (Some(ed), Some(res)) = (rects.editor, rects.results) {
                    let total = u64::from(ed.height + res.height).max(1);
                    let above = u64::from(y.saturating_sub(ed.y)) * 100;
                    vec![Action::SplitDragMove((above / total).min(100) as u8)]
                } else {
                    vec![]
                }
            }
            None => vec![],
        },
        MouseEventKind::Up(MouseButton::Left) => {
            if state.drag_split.is_some() {
                vec![Action::EndSplitDrag]
            } else {
                vec![]
            }
        }
        MouseEventKind::ScrollDown => {
            if rects.explorer.is_some_and(|r| contains(r, x, y)) {
                vec![Action::ExplorerMove(2)]
            } else if rects.results.is_some_and(|r| contains(r, x, y)) {
                vec![Action::ViewerMoveRow(2)]
            } else if rects.editor.is_some_and(|r| contains(r, x, y)) {
                vec![Action::EditorMoveDown]
            } else {
                vec![]
            }
        }
        MouseEventKind::ScrollUp => {
            if rects.explorer.is_some_and(|r| contains(r, x, y)) {
                vec![Action::ExplorerMove(-2)]
            } else if rects.results.is_some_and(|r| contains(r, x, y)) {
                vec![Action::ViewerMoveRow(-2)]
            } else if rects.editor.is_some_and(|r| contains(r, x, y)) {
                vec![Action::EditorMoveUp]
            } else {
                vec![]
            }
        }
        MouseEventKind::Down(MouseButton::Left) => {
            // Splitter grab zones (the shared border cell plus one) win over
            // panel clicks so dragging resizes without selecting content.
            if let Some(exp) = rects.explorer
                && (rects.editor.is_some() || rects.results.is_some())
                && y > 0
                && y < h.saturating_sub(1)
                && x.abs_diff(exp.right()) <= 1
            {
                return vec![Action::BeginSplitDrag(SplitDrag::ExplorerWidth)];
            }
            if let (Some(ed), Some(_)) = (rects.editor, rects.results)
                && x >= ed.x
                && x < ed.right()
                && y.abs_diff(ed.bottom()) <= 1
            {
                return vec![Action::BeginSplitDrag(SplitDrag::EditorHeight)];
            }

            if let Some(tabs_rect) = rects.tabs
                && contains(tabs_rect, x, y)
                && let Some(ws) = &state.workspace
            {
                let mut cx = tabs_rect.x;
                for (i, tab) in ws.tabs.iter().enumerate() {
                    // Approximate rendered tab width: icon(2) + title + status(2) + padding(2) + divider(1)
                    let width = (tab.title.chars().count() as u16).saturating_add(7);
                    if x >= cx && x < cx.saturating_add(width) {
                        return vec![Action::SwitchTab(i)];
                    }
                    cx = cx.saturating_add(width);
                }
                return vec![];
            }

            if let Some(r) = rects.explorer
                && contains(r, x, y)
            {
                let mut actions = vec![Action::FocusSet(Focus::Explorer)];
                if y > r.y && y < r.bottom().saturating_sub(1) {
                    let clicked_row = (y - r.y - 1) as usize;
                    if let Some(ws) = &state.workspace {
                        let visible = ws.explorer.visible_paths();
                        let cur = visible
                            .iter()
                            .position(|p| p == &ws.explorer.selected)
                            .unwrap_or(0);
                        let inner_h = r.height.saturating_sub(2) as usize;
                        let scroll_top = if cur >= inner_h && inner_h > 0 {
                            cur - inner_h + 1
                        } else {
                            0
                        };
                        let target = scroll_top + clicked_row;
                        if target < visible.len() {
                            actions.push(Action::ExplorerMove(target as isize - cur as isize));
                        }
                    }
                }
                return actions;
            }

            if rects.editor.is_some_and(|r| contains(r, x, y)) {
                return vec![Action::FocusSet(Focus::Editor)];
            }

            if let Some(r) = rects.results
                && contains(r, x, y)
            {
                let mut actions = vec![Action::FocusSet(Focus::Results)];
                // Header border (1) + column header (1) + separator rule (1) = offset 3
                if y >= r.y + 3 && y < r.bottom().saturating_sub(1) {
                    let clicked = (y - (r.y + 3)) as usize;
                    if let Some(tab) = state.workspace.as_ref().and_then(|w| w.active()) {
                        let body_h = r.height.saturating_sub(4) as usize;
                        let row_start = if tab.viewer.selected_row >= body_h && body_h > 0 {
                            tab.viewer.selected_row - body_h + 1
                        } else {
                            0
                        };
                        actions.push(Action::ViewerSelectCell {
                            row: row_start + clicked,
                            col: tab.viewer.selected_col,
                        });
                    }
                }
                return actions;
            }

            vec![]
        }
        _ => vec![],
    }
}
