use crate::fsutil::write_atomic;
use crate::paths::Paths;
use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Working,
    Waiting,
    Done,
    Stopped,
    Asleep,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::Working => "working",
            State::Waiting => "waiting",
            State::Done => "done",
            State::Stopped => "stopped",
            State::Asleep => "asleep",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub state: State,
    #[serde(default)]
    pub message: Option<String>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub interrupted: bool,
    /// Claude's conversation log, reported by the SessionStart hook; used for the token count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<std::path::PathBuf>,
}

impl Status {
    /// A new status that keeps what outlives a state change (the transcript path).
    pub fn after(prev: Option<&Status>, state: State) -> Self {
        Status { transcript_path: prev.and_then(|p| p.transcript_path.clone()), ..Status::new(state) }
    }

    pub fn new(state: State) -> Status {
        Status { state, message: None, updated_at: Utc::now(), interrupted: false, transcript_path: None }
    }
}

/// Missing or unparsable status file → None.
pub fn read_status(paths: &Paths, id: &str) -> Option<Status> {
    let raw = std::fs::read_to_string(paths.status_file(id)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn write_status(paths: &Paths, id: &str, status: &Status) -> Result<()> {
    write_atomic(&paths.status_file(id), &serde_json::to_vec(status)?)
}

pub fn remove_status(paths: &Paths, id: &str) {
    let _ = std::fs::remove_file(paths.status_file(id));
}
