use crate::fsutil::write_atomic;
use crate::paths::Paths;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};


#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SleepInfo {
    pub slept_at: DateTime<Utc>,
    pub handoff_path: PathBuf,
    pub was_working: bool,
    pub handoff_ok: bool,
}

/// What runs in a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Claude,
    Codex,
    Shell,
}

impl Kind {
    /// Short tag shown before the name in the list; none for Claude.
    pub fn marker(self) -> &'static str {
        match self {
            Kind::Claude => "",
            Kind::Codex => "cx",
            Kind::Shell => "$",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Claude => "claude",
            Kind::Codex => "codex",
            Kind::Shell => "shell",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionRecord {
    /// Immutable; keys status files and is what hooks use to find the session.
    pub id: String,
    pub name: String,
    pub dir: PathBuf,
    #[serde(default)]
    pub kind: Kind,
    /// The agent's own conversation id (empty for shells, and for Codex until its first hook).
    #[serde(alias = "claude_session_id")]
    pub agent_session_id: String,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub last_restore_error: Option<String>,
    #[serde(default)]
    pub sleep: Option<SleepInfo>,
    #[serde(default)]
    pub pending_rename: Option<String>,
    /// Set once Claude has actually started a conversation under `agent_session_id`
    /// (SessionStart hook). Until then a start must create it, not resume it.
    #[serde(default = "yes")]
    pub started: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub sessions: Vec<SessionRecord>,
    #[serde(default)]
    pub recent_dirs: Vec<PathBuf>,
    /// Kind picked last in the new-session flow, offered first next time.
    #[serde(default)]
    pub last_kind: Kind,
}

impl Store {
    /// Missing file means an empty store.
    pub fn load(paths: &Paths) -> Result<Store> {
        let file = paths.sessions_file();
        match std::fs::read_to_string(&file) {
            Ok(raw) => serde_json::from_str(&raw).with_context(|| format!("parsing {}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Store::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", file.display())),
        }
    }

    /// Exclusive-locked read-modify-write. The store is saved only if `f` succeeds.
    pub fn update<T>(paths: &Paths, f: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        std::fs::create_dir_all(&paths.config_dir)?;
        let lock_file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(paths.lock_file())
            .context("opening lock file")?;
        let mut lock = fd_lock::RwLock::new(lock_file);
        let _guard = lock.write().context("locking sessions store")?;
        let mut store = Store::load(paths)?;
        let out = f(&mut store)?;
        let json = serde_json::to_vec_pretty(&store)?;
        write_atomic(&paths.sessions_file(), &json)?;
        Ok(out)
    }

    pub fn find(&self, name: &str) -> Option<&SessionRecord> {
        self.sessions.iter().find(|r| r.name == name)
    }
    pub fn find_mut(&mut self, name: &str) -> Option<&mut SessionRecord> {
        self.sessions.iter_mut().find(|r| r.name == name)
    }
    pub fn by_id(&self, id: &str) -> Option<&SessionRecord> {
        self.sessions.iter().find(|r| r.id == id)
    }
    pub fn by_id_mut(&mut self, id: &str) -> Option<&mut SessionRecord> {
        self.sessions.iter_mut().find(|r| r.id == id)
    }

    /// Remember `dir` first in the recent folders, keeping at most `cap` (`general.recent_folders`).
    pub fn push_recent_dir(&mut self, dir: &Path, cap: usize) {
        self.recent_dirs.retain(|d| d != dir);
        self.recent_dirs.insert(0, dir.to_path_buf());
        self.recent_dirs.truncate(cap);
    }
}

/// No dots: tmux before 3.5 silently turns "a.b" into "a_b", and the session could not be found.
fn valid_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

/// Names must be unique and match `[A-Za-z0-9._-]+`. `except_id` allows a record to keep its own name.
pub fn validate_name(name: &str, store: &Store, except_id: Option<&str>) -> Result<(), String> {
    if name.is_empty() {
        return Err("name cannot be empty".into());
    }
    if !name.chars().all(valid_char) {
        return Err("use only letters, digits, _ and -".into());
    }
    if store
        .sessions
        .iter()
        .any(|r| r.name == name && Some(r.id.as_str()) != except_id)
    {
        return Err(format!("a session named {name} already exists"));
    }
    Ok(())
}

/// The folder's basename with invalid characters replaced by '-', made unique with -2, -3, …
pub fn suggest_name(dir: &Path, store: &Store) -> String {
    let base: String = dir
        .file_name()
        .map(|n| n.to_string_lossy().chars().map(|c| if valid_char(c) { c } else { '-' }).collect())
        .unwrap_or_default();
    let base = base.trim_matches('-').to_string();
    let base = if base.is_empty() { "session".to_string() } else { base };
    if store.find(&base).is_none() {
        return base;
    }
    (2..)
        .map(|i| format!("{base}-{i}"))
        .find(|n| store.find(n).is_none())
        .expect("unbounded range")
}
