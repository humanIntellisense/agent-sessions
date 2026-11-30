//! Settings: `sessions.conf` (TOML) in the config folder. Every setting is described once in
//! [`schema::SETTINGS`]; [`Config`] is the typed view the rest of the code reads.
mod file;
pub mod schema;

pub use file::{default_file, ensure_file, markdown_table, reset_value, set_value, to_toml, value_for};
pub use schema::{find, Applies, DefaultValue, Setting, SettingKind, SETTINGS};

use anyhow::Result;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// A validated setting value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Text(String),
    List(Vec<String>),
}

impl From<DefaultValue> for Value {
    fn from(d: DefaultValue) -> Value {
        match d {
            DefaultValue::Bool(b) => Value::Bool(b),
            DefaultValue::Int(i) => Value::Int(i),
            DefaultValue::Text(t) => Value::Text(t.to_string()),
            DefaultValue::List(l) => Value::List(l.iter().map(|s| s.to_string()).collect()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct General {
    pub default_kind: String,
    pub recent_folders: usize,
    pub start_timeout_ms: u64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Claude {
    pub program: String,
    pub remote_control: bool,
    pub extra_args: Vec<String>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Codex {
    pub program: String,
    pub extra_args: Vec<String>,
    pub writable_handoffs: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Shell {
    pub program: String,
    pub idle_names: Vec<String>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct ProgramSearch {
    pub dirs: Vec<String>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Sleep {
    pub handoff_timeout_secs: u64,
    pub idle_wait_secs: u64,
    pub stable_secs: u64,
    pub exit_grace_secs: u64,
    pub keep_handoffs: usize,
    pub handoff_prompt: String,
    pub wake_prompt_continue: String,
    pub wake_prompt_wait: String,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Restore {
    pub network_wait_secs: u64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Ui {
    pub wide_columns: u16,
    pub phone_tabs: usize,
    pub refresh_ms: u64,
    pub spinner: bool,
    pub colors: String,
}
/// Colours as "#rrggbb".
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub background: String,
    pub selected: String,
    pub text: String,
    pub name: String,
    pub folder: String,
    pub waiting: String,
    pub working: String,
    pub done: String,
    pub muted: String,
    pub error: String,
    pub claude: String,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Tmux {
    pub detach_key: String,
    pub history_lines: u64,
    pub mouse: bool,
    pub status_bar: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Keys {
    pub new: String,
    pub rename: String,
    pub delete: String,
    pub start: String,
    pub start_fresh: String,
    pub sleep: String,
    pub sleep_all: String,
    pub filter: String,
    pub help: String,
    pub settings: String,
    pub quit: String,
    pub down: String,
    pub up: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub general: General,
    pub claude: Claude,
    pub codex: Codex,
    pub shell: Shell,
    pub program_search: ProgramSearch,
    pub sleep: Sleep,
    pub restore: Restore,
    pub ui: Ui,
    pub theme: Theme,
    pub tmux: Tmux,
    pub keys: Keys,
}

/// Reads a full set of values (defaults filled in) and records which keys were read.
struct Reader<'a> {
    values: &'a HashMap<&'static str, Value>,
    read: RefCell<HashSet<&'static str>>,
}

impl Reader<'_> {
    fn get(&self, key: &'static str) -> &Value {
        self.read.borrow_mut().insert(key);
        self.values.get(key).unwrap_or_else(|| panic!("setting {key} is not in the table"))
    }
    fn bool(&self, key: &'static str) -> bool {
        matches!(self.get(key), Value::Bool(true))
    }
    fn int(&self, key: &'static str) -> i64 {
        match self.get(key) {
            Value::Int(i) => *i,
            v => panic!("{key} is not an integer: {v:?}"),
        }
    }
    fn text(&self, key: &'static str) -> String {
        match self.get(key) {
            Value::Text(t) => t.clone(),
            v => panic!("{key} is not text: {v:?}"),
        }
    }
    fn list(&self, key: &'static str) -> Vec<String> {
        match self.get(key) {
            Value::List(l) => l.clone(),
            v => panic!("{key} is not a list: {v:?}"),
        }
    }
}

fn defaults() -> HashMap<&'static str, Value> {
    SETTINGS.iter().map(|s| (s.key, Value::from(s.default))).collect()
}

impl Config {
    fn from_reader(r: &Reader) -> Config {
        Config {
            general: General {
                default_kind: r.text("general.default_kind"),
                recent_folders: r.int("general.recent_folders") as usize,
                start_timeout_ms: r.int("general.start_timeout_ms") as u64,
            },
            claude: Claude {
                program: r.text("claude.program"),
                remote_control: r.bool("claude.remote_control"),
                extra_args: r.list("claude.extra_args"),
            },
            codex: Codex {
                program: r.text("codex.program"),
                extra_args: r.list("codex.extra_args"),
                writable_handoffs: r.bool("codex.writable_handoffs"),
            },
            shell: Shell { program: r.text("shell.program"), idle_names: r.list("shell.idle_names") },
            program_search: ProgramSearch { dirs: r.list("program_search.dirs") },
            sleep: Sleep {
                handoff_timeout_secs: r.int("sleep.handoff_timeout_secs") as u64,
                idle_wait_secs: r.int("sleep.idle_wait_secs") as u64,
                stable_secs: r.int("sleep.stable_secs") as u64,
                exit_grace_secs: r.int("sleep.exit_grace_secs") as u64,
                keep_handoffs: r.int("sleep.keep_handoffs") as usize,
                handoff_prompt: r.text("sleep.handoff_prompt"),
                wake_prompt_continue: r.text("sleep.wake_prompt_continue"),
                wake_prompt_wait: r.text("sleep.wake_prompt_wait"),
            },
            restore: Restore { network_wait_secs: r.int("restore.network_wait_secs") as u64 },
            ui: Ui {
                wide_columns: r.int("ui.wide_columns") as u16,
                phone_tabs: r.int("ui.phone_tabs") as usize,
                refresh_ms: r.int("ui.refresh_ms") as u64,
                spinner: r.bool("ui.spinner"),
                colors: r.text("ui.colors"),
            },
            theme: Theme {
                background: r.text("theme.background"),
                selected: r.text("theme.selected"),
                text: r.text("theme.text"),
                name: r.text("theme.name"),
                folder: r.text("theme.folder"),
                waiting: r.text("theme.waiting"),
                working: r.text("theme.working"),
                done: r.text("theme.done"),
                muted: r.text("theme.muted"),
                error: r.text("theme.error"),
                claude: r.text("theme.claude"),
            },
            tmux: Tmux {
                detach_key: r.text("tmux.detach_key"),
                history_lines: r.int("tmux.history_lines") as u64,
                mouse: r.bool("tmux.mouse"),
                status_bar: r.bool("tmux.status_bar"),
            },
            keys: Keys {
                new: r.text("keys.new"),
                rename: r.text("keys.rename"),
                delete: r.text("keys.delete"),
                start: r.text("keys.start"),
                start_fresh: r.text("keys.start_fresh"),
                sleep: r.text("keys.sleep"),
                sleep_all: r.text("keys.sleep_all"),
                filter: r.text("keys.filter"),
                help: r.text("keys.help"),
                settings: r.text("keys.settings"),
                quit: r.text("keys.quit"),
                down: r.text("keys.down"),
                up: r.text("keys.up"),
            },
        }
    }

    fn from_values(values: &HashMap<&'static str, Value>) -> Config {
        Config::from_reader(&Reader { values, read: RefCell::new(HashSet::new()) })
    }

    /// The current value of a setting, for display and comparison with its default.
    pub fn value(&self, key: &str) -> Option<Value> {
        current_values(self).remove(key)
    }
}

impl Default for Config {
    fn default() -> Config {
        Config::from_values(&defaults())
    }
}

/// Table keys that [`Config`] never reads (should be none; checked by a test).
pub fn unread_keys() -> Vec<&'static str> {
    let values = defaults();
    let r = Reader { values: &values, read: RefCell::new(HashSet::new()) };
    Config::from_reader(&r);
    let read = r.read.into_inner();
    SETTINGS.iter().map(|s| s.key).filter(|k| !read.contains(k)).collect()
}

/// Every setting's current value, keyed like the table.
fn current_values(c: &Config) -> HashMap<&'static str, Value> {
    let b = |v: bool| Value::Bool(v);
    let i = |v: i64| Value::Int(v);
    let t = |v: &String| Value::Text(v.clone());
    let l = |v: &Vec<String>| Value::List(v.clone());
    HashMap::from([
        ("general.default_kind", t(&c.general.default_kind)),
        ("general.recent_folders", i(c.general.recent_folders as i64)),
        ("general.start_timeout_ms", i(c.general.start_timeout_ms as i64)),
        ("claude.program", t(&c.claude.program)),
        ("claude.remote_control", b(c.claude.remote_control)),
        ("claude.extra_args", l(&c.claude.extra_args)),
        ("codex.program", t(&c.codex.program)),
        ("codex.extra_args", l(&c.codex.extra_args)),
        ("codex.writable_handoffs", b(c.codex.writable_handoffs)),
        ("shell.program", t(&c.shell.program)),
        ("shell.idle_names", l(&c.shell.idle_names)),
        ("program_search.dirs", l(&c.program_search.dirs)),
        ("sleep.handoff_timeout_secs", i(c.sleep.handoff_timeout_secs as i64)),
        ("sleep.idle_wait_secs", i(c.sleep.idle_wait_secs as i64)),
        ("sleep.stable_secs", i(c.sleep.stable_secs as i64)),
        ("sleep.exit_grace_secs", i(c.sleep.exit_grace_secs as i64)),
        ("sleep.keep_handoffs", i(c.sleep.keep_handoffs as i64)),
        ("sleep.handoff_prompt", t(&c.sleep.handoff_prompt)),
        ("sleep.wake_prompt_continue", t(&c.sleep.wake_prompt_continue)),
        ("sleep.wake_prompt_wait", t(&c.sleep.wake_prompt_wait)),
        ("restore.network_wait_secs", i(c.restore.network_wait_secs as i64)),
        ("ui.wide_columns", i(c.ui.wide_columns as i64)),
        ("ui.phone_tabs", i(c.ui.phone_tabs as i64)),
        ("ui.refresh_ms", i(c.ui.refresh_ms as i64)),
        ("ui.spinner", b(c.ui.spinner)),
        ("ui.colors", t(&c.ui.colors)),
        ("theme.background", t(&c.theme.background)),
        ("theme.selected", t(&c.theme.selected)),
        ("theme.text", t(&c.theme.text)),
        ("theme.name", t(&c.theme.name)),
        ("theme.folder", t(&c.theme.folder)),
        ("theme.waiting", t(&c.theme.waiting)),
        ("theme.working", t(&c.theme.working)),
        ("theme.done", t(&c.theme.done)),
        ("theme.muted", t(&c.theme.muted)),
        ("theme.error", t(&c.theme.error)),
        ("theme.claude", t(&c.theme.claude)),
        ("tmux.detach_key", t(&c.tmux.detach_key)),
        ("tmux.history_lines", i(c.tmux.history_lines as i64)),
        ("tmux.mouse", b(c.tmux.mouse)),
        ("tmux.status_bar", b(c.tmux.status_bar)),
        ("keys.new", t(&c.keys.new)),
        ("keys.rename", t(&c.keys.rename)),
        ("keys.delete", t(&c.keys.delete)),
        ("keys.start", t(&c.keys.start)),
        ("keys.start_fresh", t(&c.keys.start_fresh)),
        ("keys.sleep", t(&c.keys.sleep)),
        ("keys.sleep_all", t(&c.keys.sleep_all)),
        ("keys.filter", t(&c.keys.filter)),
        ("keys.help", t(&c.keys.help)),
        ("keys.settings", t(&c.keys.settings)),
        ("keys.quit", t(&c.keys.quit)),
        ("keys.down", t(&c.keys.down)),
        ("keys.up", t(&c.keys.up)),
    ])
}

/// A loaded configuration and what was wrong with the file, if anything.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub config: Config,
    pub warnings: Vec<String>,
    /// The whole file could not be read (bad TOML, not UTF-8, no permission): `config` is all
    /// defaults. A running list keeps its current settings instead.
    pub unreadable: bool,
}

/// Check one value from the file against its setting.
pub fn check(setting: &Setting, item: &toml_edit::Item) -> Result<Value, String> {
    let v = item.as_value().ok_or("expected a value, found a table")?;
    let text = || v.as_str().map(str::to_string).ok_or("expected text in quotes");
    match setting.kind {
        SettingKind::Bool => v.as_bool().map(Value::Bool).ok_or_else(|| "expected true or false".into()),
        SettingKind::Int { min, max } => {
            let n = v.as_integer().ok_or("expected a whole number")?;
            if n < min || n > max {
                return Err(format!("must be between {min} and {max}"));
            }
            Ok(Value::Int(n))
        }
        SettingKind::Text | SettingKind::Path | SettingKind::MultilineText => Ok(Value::Text(text()?)),
        SettingKind::Key => {
            let t = text()?;
            if t.is_empty() {
                return Err("a key name cannot be empty".into());
            }
            if setting.key == "tmux.detach_key" {
                crate::install::check_detach_key(&t)?;
            } else {
                let spec = crate::tui::keymap::parse_key(&t)?;
                if let Some(why) = crate::tui::keymap::reserved(setting.key, &spec) {
                    return Err(why);
                }
            }
            Ok(Value::Text(t))
        }
        SettingKind::Color => {
            let t = text()?;
            if parse_color(&t).is_none() {
                return Err(format!("{t:?} is not a colour like \"#1e1e2e\""));
            }
            Ok(Value::Text(t))
        }
        SettingKind::Choice(choices) => {
            let t = text()?;
            if !choices.contains(&t.as_str()) {
                return Err(format!("{t:?} is not one of {}", choices.join(", ")));
            }
            Ok(Value::Text(t))
        }
        SettingKind::TextList => {
            let arr = v.as_array().ok_or("expected a list like [\"a\", \"b\"]")?;
            arr.iter()
                .map(|x| x.as_str().map(str::to_string).ok_or_else(|| "list items must be text in quotes".to_string()))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::List)
        }
    }
}

/// "#rrggbb" → (r, g, b).
pub fn parse_color(s: &str) -> Option<(u8, u8, u8)> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// Load settings. A missing file gives the defaults; anything wrong in the file is reported in
/// `warnings` and that setting keeps its default. Never fails on file contents.
pub fn load(path: &Path) -> Result<Loaded> {
    let raw = match std::fs::read_to_string(path) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Loaded { config: Config::default(), warnings: vec![], unreadable: false });
        }
        Err(e) => {
            let warnings = vec![format!("{}: cannot be read ({e}) — using all defaults", path.display())];
            return Ok(Loaded { config: Config::default(), warnings, unreadable: true });
        }
    };
    Ok(load_str(&raw, path))
}

fn load_str(raw: &str, path: &Path) -> Loaded {
    let mut warnings = Vec::new();
    let doc: toml_edit::DocumentMut = match raw.parse() {
        Ok(d) => d,
        Err(e) => {
            let msg = e.to_string();
            let first = msg.lines().next().unwrap_or("").trim().to_string();
            warnings.push(format!("{}: cannot be read ({first}) — using all defaults", path.display()));
            return Loaded { config: Config::default(), warnings, unreadable: true };
        }
    };
    let mut values = defaults();
    for (section, item) in doc.iter() {
        let Some(table) = item.as_table_like() else {
            warnings.push(format!("{section}: unknown setting"));
            continue;
        };
        if !SETTINGS.iter().any(|s| s.section() == section) {
            warnings.push(format!("{section}: unknown section"));
            continue;
        }
        for (name, item) in table.iter() {
            let key = format!("{section}.{name}");
            let Some(setting) = find(&key) else {
                warnings.push(format!("{key}: unknown setting"));
                continue;
            };
            match check(setting, item) {
                Ok(v) => {
                    values.insert(setting.key, v);
                }
                Err(why) => warnings.push(format!("{key}: {why} — using the default")),
            }
        }
    }
    let mut config = Config::from_values(&values);
    let (keys, key_warnings) = crate::tui::keymap::validate_keys(&config.keys);
    config.keys = keys;
    warnings.extend(key_warnings);
    Loaded { config, warnings, unreadable: false }
}

/// The user's editor: `$VISUAL`, then `$EDITOR`, then `vi`.
pub fn editor() -> String {
    ["VISUAL", "EDITOR"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|e| !e.trim().is_empty()))
        .unwrap_or_else(|| "vi".to_string())
}

/// Open `path` in the user's editor (which may carry arguments, e.g. "code -w") and wait for it.
pub fn open_in_editor(path: &Path) -> Result<()> {
    let editor = editor();
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("{editor} \"$1\""))
        .arg("sh")
        .arg(path)
        .status()
        .map_err(|e| anyhow::anyhow!("running {editor}: {e}"))?;
    if !status.success() {
        anyhow::bail!("{editor} exited with an error");
    }
    Ok(())
}
