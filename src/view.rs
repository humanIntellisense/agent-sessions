use crate::status::{State, Status};
use crate::store::{SessionRecord, Store};
use chrono::{DateTime, Duration, Utc};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// One line of the session list, ready to render.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    pub dir_short: String,
    pub state: State,
    pub message: Option<String>,
    pub age: String,
    pub tags: Vec<String>,
    pub restore_error: Option<String>,
}

pub fn effective_state(rec: &SessionRecord, status: Option<&Status>, running: bool) -> State {
    if !running {
        return if rec.sleep.is_some() { State::Asleep } else { State::Stopped };
    }
    match status.map(|s| s.state) {
        // a running session whose status file still says stopped/asleep has just been started
        None | Some(State::Stopped) | Some(State::Asleep) => State::Working,
        Some(s) => s,
    }
}

fn rank(s: State) -> u8 {
    match s {
        State::Waiting => 0,
        State::Done => 1,
        State::Working => 2,
        State::Stopped | State::Asleep => 3,
    }
}

pub fn build_rows(
    store: &Store,
    statuses: &HashMap<String, Status>,
    running: &HashSet<String>,
    now: DateTime<Utc>,
    home: &Path,
) -> Vec<Row> {
    let mut rows: Vec<(DateTime<Utc>, Row)> = store
        .sessions
        .iter()
        .map(|rec| {
            let status = statuses.get(&rec.id);
            let is_running = running.contains(&rec.name);
            let state = effective_state(rec, status, is_running);
            let changed = status.map(|s| s.updated_at).unwrap_or(rec.created_at);
            let mut tags = Vec::new();
            if is_running && status.is_some_and(|s| s.interrupted) {
                tags.push("interrupted".to_string());
            }
            if state == State::Asleep {
                let ok = rec.sleep.as_ref().is_some_and(|s| s.handoff_ok);
                tags.push(if ok { "hand-off" } else { "no hand-off" }.to_string());
            }
            let message = if state == State::Waiting { status.and_then(|s| s.message.clone()) } else { None };
            let restore_error = if is_running { None } else { rec.last_restore_error.clone() };
            let row = Row {
                name: rec.name.clone(),
                dir_short: shorten_dir(&rec.dir, home),
                state,
                message,
                age: format_age(now - changed),
                tags,
                restore_error,
            };
            (changed, row)
        })
        .collect();
    rows.sort_by(|(ta, a), (tb, b)| rank(a.state).cmp(&rank(b.state)).then(tb.cmp(ta)));
    rows.into_iter().map(|(_, r)| r).collect()
}

pub fn needs_you(rows: &[Row]) -> usize {
    rows.iter().filter(|r| matches!(r.state, State::Waiting | State::Done)).count()
}

pub fn shorten_dir(dir: &Path, home: &Path) -> String {
    match dir.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => dir.display().to_string(),
    }
}

pub fn format_age(d: Duration) -> String {
    let s = d.num_seconds().max(0);
    match s {
        0..60 => "now".to_string(),
        60..3600 => format!("{}m", s / 60),
        3600..86400 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86400),
    }
}

pub fn glyph(state: State) -> &'static str {
    match state {
        State::Waiting => "⚠",
        State::Done => "✓",
        State::Working => "●",
        State::Stopped => "○",
        State::Asleep => "z",
    }
}

/// Screens Claude shows before hooks run (so no status file exists yet) that need the user.
pub fn pane_blocker(pane: &str) -> Option<String> {
    (pane.contains("trust this folder") || pane.contains("one you trust"))
        .then(|| "Claude asks whether you trust this folder — attach to answer".to_string())
}
