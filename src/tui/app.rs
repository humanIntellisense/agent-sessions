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
    Sleep(Vec<String>),
    Update(String),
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
    Sleep(Option<Vec<String>>),
    SaveSetting { key: String, value: crate::config::Value },
    ResetSetting { key: String },
    EditExternal { key: String },
    CheckUpdate,
    InstallUpdate(String),
}

impl Action {
    pub fn reloads(&self) -> bool {
        !matches!(self, Action::None)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Updating {
    Checking,
    Installing(String),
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
    pub sleeping: bool,
    pub updating: Option<Updating>,
    pub installed: Option<String>,
    pub last_kind: crate::store::Kind,
    pub codex_available: bool,
    pub config: crate::config::Config,
    pub theme: crate::tui::ui::Theme,
    pub keys: super::keymap::Keymap,
    pub tmux_applied: Option<crate::config::Tmux>,
    quit_armed: bool,
    sleep_armed: bool,
}

pub fn is_running(state: State) -> bool {
    !matches!(state, State::Stopped | State::Asleep)
}

impl App {
    pub fn set_config(&mut self, config: crate::config::Config) {
        self.theme = crate::tui::ui::Theme::from_config(&config.theme);
        self.keys = super::keymap::Keymap::new(&config.keys);
        self.config = config;
    }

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
            updating: None,
            installed: None,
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
            if (self.sleeping || self.updating.is_some()) && !std::mem::take(&mut self.quit_armed) {
                self.quit_armed = true;
                self.flash = Some(self.busy_quit_warning("Ctrl+C"));
                return Action::None;
            }
            return Action::Quit;
        }
        let mode = std::mem::replace(&mut self.mode, Mode::List);
        match mode {
            Mode::List => self.on_list_key(key),
            Mode::Help => Action::None,
            Mode::Settings(mut view) => {
                use super::settings::SettingsResult as R;
                let toggle = view.browsing() && self.keys.action(&key) == Some(super::keymap::ListAction::Settings);
                let result = if toggle { R::Close } else { view.on_key(key, &self.config) };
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
            Mode::Confirm(Confirm::Sleep(_)) if self.keys.action(&key) == Some(super::keymap::ListAction::Sleep) => {
                Action::Sleep(None)
            }
            Mode::Confirm(c) => match (key.code, c) {
                (KeyCode::Char('y'), Confirm::Delete(name)) => Action::Delete(name),
                (KeyCode::Char('y'), Confirm::Sleep(names)) => Action::Sleep(Some(names)),
                (KeyCode::Char('y'), Confirm::Update(version)) => Action::InstallUpdate(version),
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

    fn busy_quit_warning(&self, key: &str) -> String {
        if self.sleeping {
            format!("still sleeping sessions — {key} again quits and leaves them half-done")
        } else {
            format!("still updating — {key} again quits and cancels the update")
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
        if action == Some(A::Quit) && (self.sleeping || self.updating.is_some()) && !armed {
            self.quit_armed = true;
            let q = self.keys.label(A::Quit);
            self.flash = Some(self.busy_quit_warning(&q));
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
            A::Update => {
                if let Some(v) = &self.installed {
                    self.flash = Some(format!("installed {v} — quit and reopen sessions to use it"));
                } else if let Some(busy) = &self.updating {
                    self.flash = Some(match busy {
                        Updating::Checking => "still checking for updates…".to_string(),
                        Updating::Installing(v) => format!("still installing {v}…"),
                    });
                } else {
                    return Action::CheckUpdate;
                }
            }
            A::Filter => self.mode = Mode::Filter,
            A::Help => self.mode = Mode::Help,
            A::Settings => self.mode = Mode::Settings(Default::default()),
            A::Quit => return Action::Quit,
        }
        Action::None
    }
}
