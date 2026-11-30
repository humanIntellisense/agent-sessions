//! Sleep: pause running sessions, have each write hand-off notes, close them.
//! Wake: start them fresh from those notes (see ops::start_many, StartMode::Auto).
use crate::ops::{running, start_many, Ctx, StartMode};
use crate::status::{read_status, write_status, State, Status};
use crate::store::{Kind, SessionRecord, SleepInfo, Store};
use anyhow::Result;
use chrono::Utc;
use std::path::Path;
use std::time::{Duration, Instant};

const KEEP_HANDOFFS: usize = 5;

/// First prompt for a session woken from its hand-off notes.
pub fn wake_prompt(path: &Path, was_working: bool) -> String {
    let p = path.display();
    if was_working {
        format!("Read your hand-off notes at {p} and continue the task from where it was left.")
    } else {
        format!("Read your hand-off notes at {p} for context. Do not start any work; wait for instructions.")
    }
}

pub fn handoff_prompt(path: &Path) -> String {
    format!(
        "We are pausing this session now. It will be closed and restarted later with an empty context, and the next session will rely only on your notes.
Stop any work in progress. Do not start anything new.
Write hand-off notes in Markdown covering:
1. Goal: what this session is trying to achieve.
2. Done: what has been completed so far.
3. In progress: what was underway when we paused, and its exact state.
4. Next steps: what to do next, in order.
5. Open questions and decisions: anything waiting on the user or undecided.
6. Relevant files and commands: paths, branches, commands to run or check.
Write the notes to: {}
Reply only with \"hand-off written\" when the file is saved.",
        path.display()
    )
}

#[derive(Debug, Clone)]
pub struct SleepTimings {
    /// Upper bound for a paused session to settle at its prompt.
    pub idle_wait: Duration,
    /// Pane text unchanged for this long counts as idle.
    pub stable_for: Duration,
    pub handoff_timeout: Duration,
    pub exit_grace: Duration,
    pub poll: Duration,
}

impl Default for SleepTimings {
    fn default() -> Self {
        SleepTimings {
            idle_wait: Duration::from_secs(60),
            stable_for: Duration::from_secs(3),
            handoff_timeout: Duration::from_secs(300),
            exit_grace: Duration::from_secs(10),
            poll: Duration::from_millis(500),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SleepOutcome {
    pub name: String,
    pub handoff_ok: bool,
    pub reason: Option<String>,
}

pub fn summary(outcomes: &[SleepOutcome]) -> String {
    let failed = outcomes.iter().filter(|o| !o.handoff_ok).count();
    let mut s = format!("{} asleep", outcomes.len());
    if failed > 0 {
        s.push_str(&format!(", {failed} without hand-off"));
    }
    s
}

fn wait_for(timeout: Duration, poll: Duration, mut f: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if f() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(poll);
    }
}

/// Wait until the pane text stops changing for `stable_for` (bounded by `idle_wait`).
fn wait_pane_stable(ctx: &Ctx, name: &str, t: &SleepTimings) {
    let start = Instant::now();
    let mut last = ctx.tmux.capture_pane(name).unwrap_or_default();
    let mut since = Instant::now();
    while start.elapsed() < t.idle_wait {
        std::thread::sleep(t.poll);
        let now = ctx.tmux.capture_pane(name).unwrap_or_default();
        if now != last {
            last = now;
            since = Instant::now();
        } else if since.elapsed() >= t.stable_for {
            return;
        }
    }
}

fn sleep_one(ctx: &Ctx, rec: &SessionRecord, t: &SleepTimings) -> SleepOutcome {
    let name = rec.name.as_str();
    let prev = read_status(&ctx.paths, &rec.id).map(|s| s.state);
    let was_working = matches!(prev, Some(State::Working | State::Waiting));

    // 1. Pause.
    if was_working {
        let _ = ctx.tmux.send_keys(name, &["Escape"]);
        if prev == Some(State::Waiting) {
            std::thread::sleep(Duration::from_secs(2).min(t.idle_wait));
            if read_status(&ctx.paths, &rec.id).is_some_and(|s| s.state == State::Waiting) {
                let _ = ctx.tmux.send_keys(name, &["Escape"]);
            }
        }
        wait_pane_stable(ctx, name, t);
    }

    // 2. Hand-off.
    let dir = ctx.paths.handoff_dir(&rec.id);
    let path = dir.join(format!("{}.md", chrono::Local::now().format("%Y-%m-%d-%H%M%S")));
    let mut reason = std::fs::create_dir_all(&dir).err().map(|e| format!("cannot create {}: {e}", dir.display()));
    let sent_at = Utc::now();
    if reason.is_none() {
        let sent = ctx
            .tmux
            .paste_text(name, &handoff_prompt(&path))
            .and_then(|_| ctx.tmux.send_keys(name, &["Enter"]));
        if let Err(e) = sent {
            reason = Some(format!("could not send the hand-off prompt: {e:#}"));
        }
    }

    // 3. Wait for the turn to finish with a non-empty file.
    let handoff_ok = reason.is_none()
        && wait_for(t.handoff_timeout, t.poll, || {
            let done = read_status(&ctx.paths, &rec.id).is_some_and(|s| s.state == State::Done && s.updated_at > sent_at);
            done && std::fs::metadata(&path).is_ok_and(|m| m.len() > 0)
        });
    if !handoff_ok && reason.is_none() {
        reason = Some("no hand-off notes written in time".to_string());
    }

    // 4. Close.
    let _ = ctx.tmux.send_literal(name, "/exit");
    let _ = ctx.tmux.send_keys(name, &["Enter"]);
    if !wait_for(t.exit_grace, t.poll, || !running(ctx).contains(name)) {
        let _ = ctx.tmux.kill_session(name);
    }

    // 5. Record.
    let info = SleepInfo { slept_at: Utc::now(), handoff_path: path, was_working, handoff_ok };
    let _ = Store::update(&ctx.paths, |s| {
        if let Some(r) = s.by_id_mut(&rec.id) {
            r.sleep = Some(info);
        }
        Ok(())
    });
    let prev = read_status(&ctx.paths, &rec.id);
    let _ = write_status(&ctx.paths, &rec.id, &Status::after(prev.as_ref(), State::Asleep));
    prune_handoffs(&dir, KEEP_HANDOFFS);
    SleepOutcome { name: name.to_string(), handoff_ok, reason }
}

/// Sleep the named running sessions (all running sessions if `names` is None), in parallel.
pub fn sleep_sessions(ctx: &Ctx, names: Option<&[String]>, t: &SleepTimings) -> Result<Vec<SleepOutcome>> {
    let store = Store::load(&ctx.paths)?;
    let alive = running(ctx);
    let targets: Vec<&SessionRecord> = store
        .sessions
        .iter()
        .filter(|r| alive.contains(&r.name))
        // shells have nothing to hand off and stay running
        .filter(|r| r.kind != Kind::Shell)
        .filter(|r| names.is_none_or(|n| n.contains(&r.name)))
        .collect();
    let outcomes = std::thread::scope(|sc| {
        let handles: Vec<_> = targets.iter().map(|r| sc.spawn(move || sleep_one(ctx, r, t))).collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    Ok(outcomes)
}

/// Start asleep sessions (all if `names` is None) from their hand-offs.
pub fn wake(ctx: &Ctx, names: Option<&[String]>) -> Vec<(String, Result<()>)> {
    let Ok(store) = Store::load(&ctx.paths) else { return Vec::new() };
    let alive = running(ctx);
    let targets: Vec<String> = store
        .sessions
        .iter()
        .filter(|r| r.sleep.is_some() && !alive.contains(&r.name))
        .filter(|r| names.is_none_or(|n| n.contains(&r.name)))
        .map(|r| r.name.clone())
        .collect();
    start_many(ctx, &targets, StartMode::Auto)
}

/// Keep the newest `keep` hand-off files (names sort by timestamp); other files are left alone.
pub fn prune_handoffs(dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<_> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect();
    files.sort();
    let excess = files.len().saturating_sub(keep);
    for f in &files[..excess] {
        let _ = std::fs::remove_file(f);
    }
}
