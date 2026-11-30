//! Configurable keys for the session list (`[keys]` in sessions.conf).
use crate::config::Keys;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// One key: a character (case matters: `S` is Shift+s), or Ctrl+character, or a named key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeySpec {
    pub code: KeyCode,
    pub ctrl: bool,
}

/// Parse a key setting: `"n"`, `"S"`, `"/"`, `"ctrl+s"`, `"enter"`, `"esc"`, `"tab"`, `"up"`, `"down"`.
pub fn parse_key(s: &str) -> Result<KeySpec, String> {
    let s = s.trim();
    let named = |n: &str| match n {
        "enter" => Some(KeyCode::Enter),
        "esc" => Some(KeyCode::Esc),
        "tab" => Some(KeyCode::Tab),
        "up" => Some(KeyCode::Up),
        "down" => Some(KeyCode::Down),
        _ => None,
    };
    let single = |t: &str| {
        let mut c = t.chars();
        match (c.next(), c.next()) {
            (Some(ch), None) if !ch.is_control() && ch != ' ' => Some(ch),
            _ => None,
        }
    };
    let bad = || format!("{s:?} is not a key: use a single character, ctrl+<character>, enter, esc, tab, up or down");
    if let Some(code) = named(&s.to_ascii_lowercase()) {
        return Ok(KeySpec { code, ctrl: false });
    }
    if let Some(rest) = s.get(..5).filter(|p| p.eq_ignore_ascii_case("ctrl+")).map(|_| &s[5..]) {
        let ch = single(rest).ok_or_else(bad)?;
        return Ok(KeySpec { code: KeyCode::Char(ch.to_ascii_lowercase()), ctrl: true });
    }
    single(s).map(|ch| KeySpec { code: KeyCode::Char(ch), ctrl: false }).ok_or_else(bad)
}

impl KeySpec {
    pub fn matches(&self, key: &KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match (self.code, key.code) {
            (KeyCode::Char(a), KeyCode::Char(b)) if self.ctrl => ctrl && a == b.to_ascii_lowercase(),
            (KeyCode::Char(a), KeyCode::Char(b)) => !ctrl && a == b,
            (a, b) => !ctrl && !self.ctrl && a == b,
        }
    }

    /// How the key is shown in help: `n`, `Ctrl+S`, `Enter`.
    pub fn label(&self) -> String {
        let base = match self.code {
            KeyCode::Char(c) if self.ctrl => c.to_ascii_uppercase().to_string(),
            KeyCode::Char(c) => c.to_string(),
            KeyCode::Enter => "Enter".into(),
            KeyCode::Esc => "Esc".into(),
            KeyCode::Tab => "Tab".into(),
            KeyCode::Up => "↑".into(),
            KeyCode::Down => "↓".into(),
            other => format!("{other:?}"),
        };
        if self.ctrl { format!("Ctrl+{base}") } else { base }
    }
}

/// Configurable actions in the session list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListAction {
    New,
    Rename,
    Delete,
    Start,
    StartFresh,
    Sleep,
    SleepAll,
    Filter,
    Help,
    Settings,
    Quit,
    Down,
    Up,
}

/// Each action with its setting name and value.
fn entries(k: &Keys) -> [(ListAction, &'static str, &str); 13] {
    use ListAction::*;
    [
        (New, "keys.new", &k.new),
        (Rename, "keys.rename", &k.rename),
        (Delete, "keys.delete", &k.delete),
        (Start, "keys.start", &k.start),
        (StartFresh, "keys.start_fresh", &k.start_fresh),
        (Sleep, "keys.sleep", &k.sleep),
        (SleepAll, "keys.sleep_all", &k.sleep_all),
        (Filter, "keys.filter", &k.filter),
        (Help, "keys.help", &k.help),
        (Settings, "keys.settings", &k.settings),
        (Quit, "keys.quit", &k.quit),
        (Down, "keys.down", &k.down),
        (Up, "keys.up", &k.up),
    ]
}

fn value(k: &Keys, key: &str) -> String {
    entries(k).iter().find(|(_, name, _)| *name == key).map(|(_, _, v)| v.to_string()).unwrap_or_default()
}

fn slot<'a>(k: &'a mut Keys, key: &str) -> &'a mut String {
    match key {
        "keys.new" => &mut k.new,
        "keys.rename" => &mut k.rename,
        "keys.delete" => &mut k.delete,
        "keys.start" => &mut k.start,
        "keys.start_fresh" => &mut k.start_fresh,
        "keys.sleep" => &mut k.sleep,
        "keys.sleep_all" => &mut k.sleep_all,
        "keys.filter" => &mut k.filter,
        "keys.help" => &mut k.help,
        "keys.settings" => &mut k.settings,
        "keys.quit" => &mut k.quit,
        "keys.down" => &mut k.down,
        _ => &mut k.up,
    }
}

/// Why a key cannot be used for a list action, if it can't (fixed keys stay fixed so nobody is
/// locked out: Enter, Esc, 1–9, y, Ctrl+C, and the arrows except for moving).
pub fn reserved(action_key: &str, k: &KeySpec) -> Option<String> {
    let why = match (k.code, k.ctrl) {
        (KeyCode::Enter, _) => "Enter opens a session",
        (KeyCode::Esc, _) => "Esc is always back",
        (KeyCode::Char('1'..='9'), false) => "1–9 open a session by number",
        (KeyCode::Char('y'), false) => "y confirms",
        (KeyCode::Char('c'), true) => "Ctrl+C always quits",
        (KeyCode::Char('m'), true) => "terminals send Ctrl+M as Enter",
        (KeyCode::Char('i'), true) => "terminals send Ctrl+I as Tab",
        (KeyCode::Char('['), true) => "terminals send Ctrl+[ as Esc",
        (KeyCode::Up, _) if action_key != "keys.up" => "↑ always moves up",
        (KeyCode::Down, _) if action_key != "keys.down" => "↓ always moves down",
        _ => return None,
    };
    Some(format!("{} is reserved ({why})", k.label()))
}

/// Check the list keys: each must parse, not be reserved, and not clash with another. Every
/// offending entry goes back to its default (repeating until nothing clashes); returns the keys
/// to use and a warning per problem.
pub fn validate_keys(keys: &Keys) -> (Keys, Vec<String>) {
    let defaults = crate::config::Config::default().keys;
    let mut k = keys.clone();
    let mut warnings = Vec::new();
    let reset = |k: &mut Keys, key: &str| *slot(k, key) = value(&defaults, key);
    for (_, key, value) in entries(keys) {
        match parse_key(value) {
            Err(e) => {
                warnings.push(format!("{key}: {e} — using the default"));
                reset(&mut k, key);
            }
            Ok(spec) => {
                if let Some(why) = reserved(key, &spec) {
                    warnings.push(format!("{key}: {why} — using the default"));
                    reset(&mut k, key);
                }
            }
        }
    }
    loop {
        let parsed: Vec<(&'static str, KeySpec)> =
            entries(&k).iter().filter_map(|(_, key, v)| parse_key(v).ok().map(|s| (*key, s))).collect();
        let clashing: Vec<&'static str> = parsed
            .iter()
            .filter(|(key, s)| parsed.iter().any(|(other, t)| other != key && t == s))
            .map(|(key, _)| *key)
            .collect();
        if clashing.is_empty() {
            break;
        }
        let changed: Vec<&str> = clashing.iter().copied().filter(|key| value(&k, key) != value(&defaults, key)).collect();
        if changed.is_empty() {
            break; // only defaults left: they never clash with each other
        }
        warnings.push(format!("{}: the same key is used twice — using the defaults", clashing.join(", ")));
        for key in changed {
            reset(&mut k, key);
        }
    }
    (k, warnings)
}

/// The list keys, ready to match key presses.
#[derive(Debug, Clone)]
pub struct Keymap {
    keys: Vec<(ListAction, KeySpec)>,
    labels: Keys,
}

impl Keymap {
    pub fn new(keys: &Keys) -> Keymap {
        let (keys, _) = validate_keys(keys);
        let parsed = entries(&keys).iter().filter_map(|(a, _, v)| parse_key(v).ok().map(|s| (*a, s))).collect();
        Keymap { keys: parsed, labels: keys }
    }

    pub fn action(&self, key: &KeyEvent) -> Option<ListAction> {
        self.keys.iter().find(|(_, s)| s.matches(key)).map(|(a, _)| *a)
    }

    pub fn label(&self, action: ListAction) -> String {
        self.keys.iter().find(|(a, _)| *a == action).map(|(_, s)| s.label()).unwrap_or_default()
    }

    pub fn keys(&self) -> &Keys {
        &self.labels
    }
}

impl Default for Keymap {
    fn default() -> Keymap {
        Keymap::new(&crate::config::Config::default().keys)
    }
}
