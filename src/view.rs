use crate::status::{State, Status};
use crate::store::{Kind, SessionRecord, Store};
use chrono::{DateTime, Duration, Utc};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    pub kind: Kind,
    pub dir_short: String,
    pub state: State,
    pub message: Option<String>,
    pub age: String,
    pub tags: Vec<String>,
    pub restore_error: Option<String>,
    pub tokens: Option<u64>,
}

impl Row {
    pub fn label(&self) -> &'static str {
        if self.kind == Kind::Shell && self.state == State::Done { "idle" } else { self.state.label() }
    }
}

pub fn shell_state(idle_names: &[String], login_shell: &str, current_cmd: &str) -> (State, Option<String>) {
    let cmd = current_cmd.trim_start_matches('-');
    let login = Path::new(login_shell).file_name().and_then(|n| n.to_str()).unwrap_or(login_shell);
    if cmd == login || idle_names.iter().any(|n| n == cmd) {
        (State::Done, None)
    } else {
        (State::Working, Some(current_cmd.to_string()))
    }
}

pub fn effective_state(rec: &SessionRecord, status: Option<&Status>, running: bool) -> State {
    if !running {
        return if rec.sleep.is_some() { State::Asleep } else { State::Stopped };
    }
    match status.map(|s| s.state) {
        None if rec.kind == Kind::Codex => State::Done,
        None | Some(State::Stopped) | Some(State::Asleep) => State::Working,
        Some(s) => s,
    }
}

fn rank(s: State) -> u8 {
    match s {
        State::Working => 0,
        State::Waiting | State::Done => 1,
        State::Stopped | State::Asleep => 2,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_rows(
    store: &Store,
    statuses: &HashMap<String, Status>,
    running: &HashMap<String, DateTime<Utc>>,
    pane_cmds: &HashMap<String, String>,
    login_shell: &str,
    idle_names: &[String],
    now: DateTime<Utc>,
    home: &Path,
) -> Vec<Row> {
    let mut rows: Vec<(DateTime<Utc>, Row)> = store
        .sessions
        .iter()
        .map(|rec| {
            let is_shell = rec.kind == Kind::Shell;
            let status = statuses.get(&rec.id).filter(|_| !is_shell);
            let is_running = running.contains_key(&rec.name);
            let (state, shell_msg) = match pane_cmds.get(&rec.name) {
                Some(cmd) if is_shell && is_running => shell_state(idle_names, login_shell, cmd),
                _ if is_shell && is_running => (State::Done, None),
                _ => (effective_state(rec, status, is_running), None),
            };
            let changed = status.map(|s| s.updated_at).unwrap_or(rec.created_at);
            let mut tags = Vec::new();
            if is_running && status.is_some_and(|s| s.interrupted) {
                tags.push("interrupted".to_string());
            }
            if state == State::Asleep {
                let ok = rec.sleep.as_ref().is_some_and(|s| s.handoff_ok);
                tags.push(if ok { "hand-off" } else { "no hand-off" }.to_string());
            }
            let message = if state == State::Waiting { status.and_then(|s| s.message.clone()) } else { shell_msg };
            let restore_error = if is_running { None } else { rec.last_restore_error.clone() };
            let row = Row {
                name: rec.name.clone(),
                kind: rec.kind,
                dir_short: shorten_dir(&rec.dir, home),
                state,
                message,
                age: format_age(now - changed),
                tags,
                restore_error,
                tokens: status
                    .filter(|_| rec.kind == Kind::Claude)
                    .and_then(|s| s.transcript_path.as_deref())
                    .and_then(context_tokens),
            };
            let used = [Some(changed), running.get(&rec.name).copied(), rec.sleep.as_ref().map(|s| s.slept_at)]
                .into_iter()
                .flatten()
                .max()
                .unwrap_or(changed);
            (used, row)
        })
        .collect();
    rows.sort_by(|(ta, a), (tb, b)| rank(a.state).cmp(&rank(b.state)).then(tb.cmp(ta)));
    rows.into_iter().map(|(_, r)| r).collect()
}

pub fn needs_you(rows: &[Row]) -> usize {
    rows.iter().filter(|r| r.kind != Kind::Shell && matches!(r.state, State::Waiting | State::Done)).count()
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
        State::Waiting => "●",
        State::Done => "✓",
        State::Working => "⠿",
        State::Stopped => "○",
        State::Asleep => "z",
    }
}

pub fn pane_blocker(pane: &str, kind: Kind) -> Option<String> {
    match kind {
        Kind::Claude => (pane.contains("trust this folder") || pane.contains("one you trust"))
            .then(|| "Claude asks whether you trust this folder — attach to answer".to_string()),
        Kind::Codex if pane.contains("Sign in with ChatGPT") || pane.contains("Welcome to Codex") => {
            Some("Codex needs you to sign in — attach to answer".to_string())
        }
        Kind::Codex => (pane.contains("Trust this folder?") || pane.contains("Trust and continue"))
            .then(|| "Codex asks whether you trust this folder — attach to answer".to_string()),
        Kind::Shell => None,
    }
}

const TAIL_BYTES: u64 = 256 * 1024;

type TokenCache = HashMap<std::path::PathBuf, (u64, std::time::SystemTime, Option<u64>)>;
static TOKEN_CACHE: std::sync::Mutex<Option<TokenCache>> = std::sync::Mutex::new(None);
const TOKEN_CACHE_MAX: usize = 256;

pub fn context_tokens(transcript: &Path) -> Option<u64> {
    let meta = std::fs::metadata(transcript).ok()?;
    let key = (meta.len(), meta.modified().ok()?);
    let mut guard = TOKEN_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(HashMap::new);
    if let Some(&(len, mtime, tokens)) = cache.get(transcript)
        && (len, mtime) == key {
            return tokens;
        }
    let tokens = read_context_tokens(transcript);
    if cache.len() >= TOKEN_CACHE_MAX {
        cache.clear();
    }
    cache.insert(transcript.to_path_buf(), (key.0, key.1, tokens));
    tokens
}

fn read_context_tokens(transcript: &Path) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(transcript).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(TAIL_BYTES))).ok()?;
    let mut buf = Vec::new();
    f.take(TAIL_BYTES).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    text.lines().rev().find_map(|l| {
        if !l.contains("\"assistant\"") {
            return None;
        }
        let v: serde_json::Value = serde_json::from_str(l).ok()?;
        if v.get("type")?.as_str()? != "assistant" || v.get("isSidechain").and_then(|x| x.as_bool()) == Some(true) {
            return None;
        }
        let m = v.get("message")?;
        if m.get("model").and_then(|x| x.as_str()) == Some("<synthetic>") {
            return None;
        }
        let u = m.get("usage")?;
        let n = |k: &str| u.get(k).and_then(|x| x.as_u64()).unwrap_or(0);
        let total = n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens") + n("output_tokens");
        (total > 0).then_some(total)
    })
}

pub fn format_tokens(t: Option<u64>) -> String {
    match t {
        None => "–".to_string(),
        Some(n) if n < 1000 => n.to_string(),
        Some(n) if n < 1_000_000 => format!("{}k", n / 1000),
        Some(n) => format!("{:.1}M", n as f64 / 1_000_000.0),
    }
}
