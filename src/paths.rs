use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub state_dir: PathBuf,
}

impl Paths {
    pub fn from_env() -> Result<Paths> {
        let home = std::env::var_os("HOME").map(PathBuf::from).context("HOME is not set")?;
        let xdg = |var: &str, fallback: PathBuf| {
            std::env::var_os(var)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or(fallback)
        };
        let config = xdg("XDG_CONFIG_HOME", home.join(".config"));
        let state = xdg("XDG_STATE_HOME", home.join(".local/state"));
        Ok(Paths::from_xdg(&config, &state))
    }

    pub fn from_xdg(config_home: &Path, state_home: &Path) -> Paths {
        Paths {
            config_dir: config_home.join("sessions"),
            state_dir: state_home.join("sessions"),
        }
    }

    pub fn sessions_file(&self) -> PathBuf {
        self.config_dir.join("sessions.json")
    }
    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("sessions.conf")
    }
    pub fn lock_file(&self) -> PathBuf {
        self.config_dir.join("sessions.lock")
    }
    pub fn tmux_conf(&self) -> PathBuf {
        self.config_dir.join("tmux.conf")
    }
    pub fn terminal_conf(&self) -> PathBuf {
        self.config_dir.join("terminal.tmux.conf")
    }
    pub fn hooks_file(&self) -> PathBuf {
        self.config_dir.join("claude-hooks.json")
    }
    pub fn claude_path_cache(&self) -> PathBuf {
        self.program_path_cache("claude")
    }
    pub fn program_path_cache(&self, name: &str) -> PathBuf {
        self.config_dir.join(format!("{name}-path"))
    }
    pub fn status_dir(&self) -> PathBuf {
        self.state_dir.join("status")
    }
    pub fn status_file(&self, id: &str) -> PathBuf {
        self.status_dir().join(format!("{id}.json"))
    }
    pub fn handoffs_root(&self) -> PathBuf {
        self.state_dir.join("handoffs")
    }
    pub fn handoff_dir(&self, id: &str) -> PathBuf {
        self.handoffs_root().join(id)
    }
    pub fn hook_log(&self) -> PathBuf {
        self.state_dir.join("hook.log")
    }
}
