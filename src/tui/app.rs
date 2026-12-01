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
    Settings(super::settings::SettingsView),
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
    /// Write one setting to sessions.conf.
    SaveSetting { key: String, value: crate::config::Value },
    /// Put one setting back to its default.
    ResetSetting { key: String },
    /// Edit a long text setting in $VISUAL/$EDITOR.
    EditExternal { key: String },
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
    /// List keys built from `config.keys`.
    pub keys: super::keymap::Keymap,
    /// tmux settings last applied to the sessions server (None: not yet, or the last try failed).
    pub tmux_applied: Option<crate::config::Tmux>,
    quit_armed: bool,
    /// The sleep key was just pressed on a session that isn't running: pressing it again sleeps all.
    sleep_armed: bool,
}

pub fn is_running(state: State) -> bool {
    !matches!(state, State::Stopped | State::Asleep)
}

impl App {
    /// Use new settings (at start and whenever sessions.conf changes).
    pub fn set_config(&mut self, config: crate::config::Config) {
        self.theme = crate::tui::ui::Theme::from_config(&config.theme);
        self.keys = super::keymap::Keymap::new(&config.keys);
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
            keys: Default::default(),
            tmux_applied: None,
            codex_available: true,
            quit_armed: false,
            sleep_armed: false,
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
            Mode::Settings(mut view) => {
                use super::settings::SettingsResult as R;
                let result = view.on_key(key, &self.config);
                if result != R::Close {
                    self.mode = Mode::Settings(view);
                }
                match result {
                    R::Continue | R::Close => Action::None,
                    R::Save { key, value } => Action::SaveSetting { key, value },
                    R::Reset { key } => Action::ResetSetting { key },
                    R::EditExternal { key } => Action::EditExternal { key },
                }
            }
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
            // the sleep key twice (zz): sleep every running session
            Mode::Confirm(Confirm::Sleep(names))
                if !names.is_empty() && self.keys.action(&key) == Some(super::keymap::ListAction::Sleep) =>
            {
                Action::Sleep(None)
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
        use super::keymap::ListAction as A;
        let action = self.keys.action(&key);
        let armed = std::mem::take(&mut self.quit_armed);
        let sleep_armed = std::mem::take(&mut self.sleep_armed);
        if action == Some(A::Sleep) && sleep_armed {
            return Action::Sleep(None);
        }
        if action == Some(A::Quit) && self.sleeping && !armed {
            self.quit_armed = true;
            let q = self.keys.label(A::Quit);
            self.flash = Some(format!("still sleeping sessions — {q} again quits and leaves them half-done"));
            return Action::None;
        }
        let n = self.visible_rows().len();
        let row = self.selected_row().cloned();
        match key.code {
            KeyCode::Down => return self.list_action(A::Down, n, row),
            KeyCode::Up => return self.list_action(A::Up, n, row),
            KeyCode::Enter => return row.map(|r| App::open(&r)).unwrap_or(Action::None),
            KeyCode::Char(c @ '1'..='9') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                let i = c as usize - '1' as usize;
                if let Some(r) = self.visible_rows().get(i).copied().cloned() {
                    self.selected = i;
                    return App::open(&r);
                }
                return Action::None;
            }
            _ => {}
        }
        match action {
            Some(a) => self.list_action(a, n, row),
            None => Action::None,
        }
    }

    fn list_action(&mut self, action: super::keymap::ListAction, n: usize, row: Option<Row>) -> Action {
        use super::keymap::ListAction as A;
        match action {
            A::Down => {
                if self.selected + 1 < n {
                    self.selected += 1;
                }
            }
            A::Up => self.selected = self.selected.saturating_sub(1),
            A::New => {
                self.mode = Mode::New(NewFlow::start(&self.recent_dirs, &self.cwd, self.preferred_kind(), self.codex_available))
            }
            A::Rename => {
                if let Some(r) = row {
                    self.mode = Mode::Rename { input: LineInput::new(&r.name), old: r.name, error: None };
                }
            }
            A::Delete => {
                if let Some(r) = row {
                    self.mode = Mode::Confirm(Confirm::Delete(r.name));
                }
            }
            A::Start | A::StartFresh => {
                if let Some(r) = row {
                    if is_running(r.state) {
                        self.flash = Some(format!("{} is already running", r.name));
                    } else {
                        let mode = if action == A::Start { StartMode::Auto } else { StartMode::Fresh };
                        return Action::Start { name: r.name, mode, attach: false };
                    }
                }
            }
            A::Sleep => {
                if let Some(r) = row {
                    if is_running(r.state) {
                        self.mode = Mode::Confirm(Confirm::Sleep(vec![r.name]));
                    } else {
                        self.sleep_armed = true;
                        let z = self.keys.label(A::Sleep);
                        self.flash = Some(format!("{} is not running — {z} again sleeps all", r.name));
                    }
                }
            }
            A::SleepAll => self.mode = Mode::Confirm(Confirm::Sleep(vec![])),
            A::Filter => self.mode = Mode::Filter,
            A::Help => self.mode = Mode::Help,
            A::Settings => self.mode = Mode::Settings(Default::default()),
            A::Quit => return Action::Quit,
        }
        Action::None
    }
}
