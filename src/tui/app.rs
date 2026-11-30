//! TUI state and key handling. Pure: no I/O, so it is testable without a terminal.
use super::input::LineInput;
use super::newflow::{FlowResult, NewFlow};
use crate::ops::StartMode;
use crate::status::State;
use crate::view::Row;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum Confirm {
    Delete(String),
    /// Empty = all running sessions.
    Sleep(Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    List,
    Filter,
    Help,
    Confirm(Confirm),
    Rename { old: String, input: LineInput, error: Option<String> },
    New(NewFlow),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    None,
    Quit,
    Attach(String),
    Start { name: String, mode: StartMode, attach: bool },
    Create { kind: crate::store::Kind, name: String, dir: PathBuf, prompt: Option<String>, attach: bool },
    Delete(String),
    Rename { old: String, new: String },
    /// None = all running sessions.
    Sleep(Option<Vec<String>>),
}

#[derive(Debug, Clone)]
pub struct App {
    pub rows: Vec<Row>,
    pub selected: usize,
    pub mode: Mode,
    pub filter: String,
    pub flash: Option<String>,
    pub recent_dirs: Vec<PathBuf>,
    pub cwd: PathBuf,
    /// A sleep is running in the background; quitting would abandon it half-way.
    pub sleeping: bool,
    /// Kind offered first by the new-session flow.
    pub last_kind: crate::store::Kind,
    /// False when the codex program was not found: Codex is greyed out.
    pub codex_available: bool,
    /// Settings in force (see [`App::set_config`]).
    pub config: crate::config::Config,
    /// Colours built from `config.theme`.
    pub theme: crate::tui::ui::Theme,
    quit_armed: bool,
}

pub fn is_running(state: State) -> bool {
    !matches!(state, State::Stopped | State::Asleep)
}

impl App {
    /// Use new settings (at start and whenever sessions.conf changes).
    pub fn set_config(&mut self, config: crate::config::Config) {
        self.theme = crate::tui::ui::Theme::from_config(&config.theme);
        self.config = config;
    }

    /// Kind offered first for a new session: `general.default_kind`, or the one used last.
    pub fn preferred_kind(&self) -> crate::store::Kind {
        use crate::store::Kind;
        match self.config.general.default_kind.as_str() {
            "claude" => Kind::Claude,
            "codex" => Kind::Codex,
            "shell" => Kind::Shell,
            _ => self.last_kind,
        }
    }

    pub fn new(recent_dirs: Vec<PathBuf>, cwd: PathBuf) -> App {
        App {
            rows: vec![],
            selected: 0,
            mode: Mode::List,
            filter: String::new(),
            flash: None,
            recent_dirs,
            cwd,
            sleeping: false,
            last_kind: Default::default(),
            config: Default::default(),
            theme: Default::default(),
            codex_available: true,
            quit_armed: false,
        }
    }

    /// Replace the rows, keeping the same session selected if it still exists.
    pub fn set_rows(&mut self, rows: Vec<Row>) {
        let current = self.selected_row().map(|r| r.name.clone());
        self.rows = rows;
        if let Some(name) = current
            && let Some(i) = self.visible_rows().iter().position(|r| r.name == name) {
                self.selected = i;
            }
        self.clamp();
    }

    pub fn visible_rows(&self) -> Vec<&Row> {
        let f = self.filter.to_lowercase();
        self.rows.iter().filter(|r| f.is_empty() || r.name.to_lowercase().contains(&f)).collect()
    }

    pub fn selected_row(&self) -> Option<&Row> {
        self.visible_rows().get(self.selected).copied()
    }

    fn clamp(&mut self) {
        let n = self.visible_rows().len();
        self.selected = if n == 0 { 0 } else { self.selected.min(n - 1) };
    }

    pub fn names(&self) -> Vec<String> {
        self.rows.iter().map(|r| r.name.clone()).collect()
    }

    fn open(row: &Row) -> Action {
        if is_running(row.state) {
            Action::Attach(row.name.clone())
        } else {
            Action::Start { name: row.name.clone(), mode: StartMode::Auto, attach: true }
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Action {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Action::Quit;
        }
        let mode = std::mem::replace(&mut self.mode, Mode::List);
        match mode {
            Mode::List => self.on_list_key(key),
            Mode::Help => Action::None,
            Mode::Filter => {
                match key.code {
                    KeyCode::Esc => self.filter.clear(),
                    KeyCode::Enter => {}
                    KeyCode::Backspace => {
                        self.filter.pop();
                        self.mode = Mode::Filter;
                    }
                    KeyCode::Char(c) => {
                        self.filter.push(c);
                        self.selected = 0;
                        self.mode = Mode::Filter;
                    }
                    _ => self.mode = Mode::Filter,
                }
                self.clamp();
                Action::None
            }
            Mode::Confirm(c) => match (key.code, c) {
                (KeyCode::Char('y'), Confirm::Delete(name)) => Action::Delete(name),
                (KeyCode::Char('y'), Confirm::Sleep(names)) => {
                    Action::Sleep(if names.is_empty() { None } else { Some(names) })
                }
                _ => Action::None,
            },
            Mode::Rename { old, mut input, .. } => match key.code {
                KeyCode::Esc => Action::None,
                KeyCode::Enter => {
                    let new = input.text.trim().to_string();
                    match self.check_rename(&old, &new) {
                        Ok(()) if new == old => Action::None,
                        Ok(()) => Action::Rename { old, new },
                        Err(e) => {
                            self.mode = Mode::Rename { old, input, error: Some(e) };
                            Action::None
                        }
                    }
                }
                _ => {
                    input.handle_key(key);
                    self.mode = Mode::Rename { old, input, error: None };
                    Action::None
                }
            },
            Mode::New(mut flow) => match flow.on_key(key, &self.names()) {
                FlowResult::Cancel => Action::None,
                FlowResult::Continue => {
                    self.mode = Mode::New(flow);
                    Action::None
                }
                FlowResult::Create { kind, dir, name, prompt } => {
                    self.mode = Mode::New(flow);
                    Action::Create { kind, name, dir, prompt, attach: false }
                }
                FlowResult::Attach(name) => Action::Attach(name),
            },
        }
    }

    fn check_rename(&self, old: &str, new: &str) -> Result<(), String> {
        let others: Vec<String> = self.names().into_iter().filter(|n| n != old).collect();
        crate::store::validate_name(new, &super::newflow::names_store(&others), None)
    }

    fn on_list_key(&mut self, key: KeyEvent) -> Action {
        let armed = std::mem::take(&mut self.quit_armed);
        if key.code == KeyCode::Char('q') && self.sleeping && !armed {
            self.quit_armed = true;
            self.flash = Some("still sleeping sessions — q again quits and leaves them half-done".into());
            return Action::None;
        }
        let n = self.visible_rows().len();
        let row = self.selected_row().cloned();
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if self.selected + 1 < n {
                    self.selected += 1;
                }
            }
            KeyCode::Char('k') | KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Enter => return row.map(|r| App::open(&r)).unwrap_or(Action::None),
            KeyCode::Char(c @ '1'..='9') => {
                let i = c as usize - '1' as usize;
                if let Some(r) = self.visible_rows().get(i).copied().cloned() {
                    self.selected = i;
                    return App::open(&r);
                }
            }
            KeyCode::Char('n') => {
                self.mode = Mode::New(NewFlow::start(&self.recent_dirs, &self.cwd, self.preferred_kind(), self.codex_available))
            }
            KeyCode::Char('r') => {
                if let Some(r) = row {
                    self.mode = Mode::Rename { input: LineInput::new(&r.name), old: r.name, error: None };
                }
            }
            KeyCode::Char('d') => {
                if let Some(r) = row {
                    self.mode = Mode::Confirm(Confirm::Delete(r.name));
                }
            }
            KeyCode::Char(c @ ('s' | 'S')) => {
                if let Some(r) = row {
                    if is_running(r.state) {
                        self.flash = Some(format!("{} is already running", r.name));
                    } else {
                        let mode = if c == 's' { StartMode::Auto } else { StartMode::Fresh };
                        return Action::Start { name: r.name, mode, attach: false };
                    }
                }
            }
            KeyCode::Char('z') => {
                if let Some(r) = row {
                    if is_running(r.state) {
                        self.mode = Mode::Confirm(Confirm::Sleep(vec![r.name]));
                    } else {
                        self.flash = Some(format!("{} is not running", r.name));
                    }
                }
            }
            KeyCode::Char('Z') => self.mode = Mode::Confirm(Confirm::Sleep(vec![])),
            KeyCode::Char('/') => self.mode = Mode::Filter,
            KeyCode::Char('?') => self.mode = Mode::Help,
            KeyCode::Char('q') => return Action::Quit,
            _ => {}
        }
        Action::None
    }
}
