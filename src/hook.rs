//! `sessions hook <Event>`: called by Claude Code hooks inside managed sessions.
//! Must be fast, must never block or fail Claude: errors go to hook.log, exit code is always 0.
use crate::paths::Paths;
use crate::status::{read_status, write_status, State, Status};
use crate::store::Store;
use crate::tmux::Tmux;
use anyhow::{bail, Result};
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::io::Read;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookEvent {
    SessionStart,
    UserPromptSubmit,
    PreToolUse,
    PostToolUse,
    Notification,
    Stop,
    SessionEnd,
}

impl FromStr for HookEvent {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Ok(match s {
            "SessionStart" => HookEvent::SessionStart,
            "UserPromptSubmit" => HookEvent::UserPromptSubmit,
            "PreToolUse" => HookEvent::PreToolUse,
            "PostToolUse" => HookEvent::PostToolUse,
            "Notification" => HookEvent::Notification,
            "Stop" => HookEvent::Stop,
            "SessionEnd" => HookEvent::SessionEnd,
            other => return Err(format!("unknown hook event {other}")),
        })
    }
}

/// True for notifications that mean the user must act (permission, question), false for the idle reminder.
fn notification_blocks(input: &Value) -> bool {
    match input.get("notification_type").and_then(Value::as_str) {
        Some("idle_prompt") => false,
        Some(_) => true,
        None => !input
            .get("message")
            .and_then(Value::as_str)
            .is_some_and(|m| m.contains("waiting for your input")),
    }
}

pub fn handle(
    paths: &Paths,
    tmux: &Tmux,
    event: HookEvent,
    sessions_id: Option<&str>,
    stdin: &str,
    now: DateTime<Utc>,
) -> Result<()> {
    let Some(id) = sessions_id.filter(|s| !s.is_empty()) else { return Ok(()) };
    if !paths.sessions_file().exists() {
        return Ok(());
    }
    let store = Store::load(paths)?;
    if store.by_id(id).is_none() {
        return Ok(());
    }
    let input: Option<Value> = serde_json::from_str(stdin).ok();
    let prev = read_status(paths, id);
    let interrupted = prev.as_ref().is_some_and(|s| s.interrupted);
    let transcript_path = prev.as_ref().and_then(|s| s.transcript_path.clone());
    let mut status = Status { state: State::Done, message: None, updated_at: now, interrupted, transcript_path };

    match event {
        HookEvent::SessionStart => {
            let Some(input) = input else { bail!("SessionStart without JSON input") };
            let claude_id = input.get("session_id").and_then(Value::as_str).map(str::to_string);
            if let Some(tp) = input.get("transcript_path").and_then(Value::as_str) {
                status.transcript_path = Some(tp.into());
            }
            Store::update(paths, |s| {
                if let Some(r) = s.by_id_mut(id) {
                    if let Some(cid) = claude_id {
                        r.claude_session_id = cid;
                    }
                    r.sleep = None;
                    r.started = true;
                }
                Ok(())
            })?;
        }
        HookEvent::UserPromptSubmit => {
            status.state = State::Working;
            status.interrupted = false;
        }
        HookEvent::PreToolUse | HookEvent::PostToolUse => status.state = State::Working,
        HookEvent::Notification => {
            let Some(input) = input else { return Ok(()) };
            if !notification_blocks(&input) {
                return Ok(());
            }
            status.state = State::Waiting;
            status.message = input.get("message").and_then(Value::as_str).map(str::to_string);
        }
        HookEvent::Stop if store.by_id(id).is_some_and(|r| r.pending_rename.is_some()) => {
            let renamed = Store::update(paths, |s| {
                Ok(s.by_id_mut(id).and_then(|r| r.pending_rename.take().map(|_| r.name.clone())))
            })?;
            if let Some(name) = renamed {
                tmux.send_line_detached(&name, &format!("/rename {name}"));
            }
        }
        HookEvent::Stop => {}
        // Running vs stopped comes from tmux. SessionEnd also fires when the machine shuts down,
        // and must not erase "working" (the interrupted marker needs it) or race a restarted session.
        HookEvent::SessionEnd => return Ok(()),
    }
    write_status(paths, id, &status)
}

/// Entry point for the CLI. Always returns exit code 0.
pub fn run_from_env(event_arg: &str) -> i32 {
    let Ok(paths) = Paths::from_env() else { return 0 };
    let result = (|| -> Result<()> {
        let event = HookEvent::from_str(event_arg).map_err(anyhow::Error::msg)?;
        let mut stdin = String::new();
        let _ = std::io::stdin().read_to_string(&mut stdin);
        let id = std::env::var("SESSIONS_ID").ok();
        let tmux = Tmux::from_env(&paths);
        handle(&paths, &tmux, event, id.as_deref(), &stdin, Utc::now())
    })();
    if let Err(e) = result {
        log_error(&paths, event_arg, &e);
    }
    0
}

fn log_error(paths: &Paths, event: &str, e: &anyhow::Error) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(&paths.state_dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(paths.hook_log()) {
        let _ = writeln!(f, "{} {event}: {e:#}", Utc::now().to_rfc3339());
    }
}
