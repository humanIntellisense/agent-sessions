use crate::ops::{running, start_many, Ctx, StartMode};
use crate::status::{read_status, write_status, State, Status};
use crate::store::{Kind, SessionRecord, SleepInfo, Store};
use anyhow::Result;
use chrono::Utc;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

static IN_PROGRESS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

struct Claim(Vec<String>);

impl Claim {
    fn take(ids: impl Iterator<Item = String>) -> Claim {
        let mut held = IN_PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
        Claim(ids.filter(|id| held.insert(id.clone())).collect())
    }

    fn has(&self, id: &str) -> bool {
        self.0.iter().any(|c| c == id)
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut held = IN_PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
        for id in &self.0 {
            held.remove(id);
        }
    }
}

fn current_name(ctx: &Ctx, id: &str) -> Option<String> {
    Store::load(&ctx.paths).ok()?.by_id(id).map(|r| r.name.clone())
}

fn fill(template: &str, path: &Path) -> String {
    template.replace("{path}", &path.display().to_string())
}

pub fn wake_prompt(cfg: &crate::config::Sleep, path: &Path, was_working: bool) -> String {
    fill(if was_working { &cfg.wake_prompt_continue } else { &cfg.wake_prompt_wait }, path)
}

pub fn handoff_prompt(cfg: &crate::config::Sleep, path: &Path) -> String {
    fill(&cfg.handoff_prompt, path)
}

#[derive(Debug, Clone)]
pub struct SleepTimings {
    pub idle_wait: Duration,
    pub stable_for: Duration,
    pub handoff_timeout: Duration,
    pub exit_grace: Duration,
    pub poll: Duration,
}

impl SleepTimings {
    pub fn from_config(c: &crate::config::Config) -> SleepTimings {
        SleepTimings {
            idle_wait: Duration::from_secs(c.sleep.idle_wait_secs),
            stable_for: Duration::from_secs(c.sleep.stable_secs),
            handoff_timeout: Duration::from_secs(c.sleep.handoff_timeout_secs),
            exit_grace: Duration::from_secs(c.sleep.exit_grace_secs),
            poll: Duration::from_millis(500),
        }
    }
}

impl Default for SleepTimings {
    fn default() -> Self {
        SleepTimings::from_config(&crate::config::Config::default())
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
    let live = || current_name(ctx, &rec.id);
    let prev = read_status(&ctx.paths, &rec.id).map(|s| s.state);
    let was_working = matches!(prev, Some(State::Working | State::Waiting));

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

    let dir = ctx.paths.handoff_dir(&rec.id);
    let path = dir.join(format!("{}.md", chrono::Local::now().format("%Y-%m-%d-%H%M%S")));
    let mut reason = std::fs::create_dir_all(&dir).err().map(|e| format!("cannot create {}: {e}", dir.display()));
    let sent_at = Utc::now();
    if reason.is_none() {
        let now = live().unwrap_or_else(|| name.to_string());
        let sent = ctx
            .tmux
            .paste_text(&now, &handoff_prompt(&ctx.config.sleep, &path))
            .and_then(|_| ctx.tmux.send_keys(&now, &["Enter"]));
        if let Err(e) = sent {
            reason = Some(format!("could not send the hand-off prompt: {e:#}"));
        }
    }

    let handoff_ok = reason.is_none()
        && wait_for(t.handoff_timeout, t.poll, || {
            let done = read_status(&ctx.paths, &rec.id).is_some_and(|s| s.state == State::Done && s.updated_at > sent_at);
            done && std::fs::metadata(&path).is_ok_and(|m| m.len() > 0)
        });
    if !handoff_ok && reason.is_none() {
        reason = Some("no hand-off notes written in time".to_string());
    }

    let Some(name) = live() else {
        let _ = std::fs::remove_dir_all(&dir);
        crate::status::remove_status(&ctx.paths, &rec.id);
        return SleepOutcome { name: name.to_string(), handoff_ok: false, reason: Some("deleted while going to sleep".to_string()) };
    };
    let _ = ctx.tmux.send_literal(&name, "/exit");
    let _ = ctx.tmux.send_keys(&name, &["Enter"]);
    if !wait_for(t.exit_grace, t.poll, || live().is_none_or(|n| !running(ctx).contains(&n))) {
        let _ = ctx.tmux.kill_session(&live().unwrap_or(name.clone()));
    }

    let info = SleepInfo { slept_at: Utc::now(), handoff_path: path, was_working, handoff_ok };
    let kept = Store::update(&ctx.paths, |s| {
        Ok(s.by_id_mut(&rec.id).map(|r| {
            r.sleep = Some(info);
            r.name.clone()
        }))
    });
    let Ok(Some(name)) = kept else {
        let _ = std::fs::remove_dir_all(&dir);
        crate::status::remove_status(&ctx.paths, &rec.id);
        return SleepOutcome { name, handoff_ok: false, reason: Some("deleted while going to sleep".to_string()) };
    };
    let prev = read_status(&ctx.paths, &rec.id);
    let _ = write_status(&ctx.paths, &rec.id, &Status::after(prev.as_ref(), State::Asleep));
    prune_handoffs(&dir, ctx.config.sleep.keep_handoffs);
    SleepOutcome { name, handoff_ok, reason }
}

pub fn sleep_sessions(ctx: &Ctx, names: Option<&[String]>, t: &SleepTimings) -> Result<Vec<SleepOutcome>> {
    let store = Store::load(&ctx.paths)?;
    let alive = running(ctx);
    let targets: Vec<&SessionRecord> = store
        .sessions
        .iter()
        .filter(|r| alive.contains(&r.name))
        .filter(|r| r.kind != Kind::Shell)
        .filter(|r| names.is_none_or(|n| n.contains(&r.name)))
        .collect();
    let claim = Claim::take(targets.iter().map(|r| r.id.clone()));
    let outcomes = std::thread::scope(|sc| {
        let handles: Vec<_> = targets
            .iter()
            .filter(|r| claim.has(&r.id))
            .map(|r| sc.spawn(move || sleep_one(ctx, r, t)))
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    Ok(outcomes)
}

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

pub fn duration_text(secs: u64) -> String {
    match secs {
        60 => "1 minute".to_string(),
        s if s % 60 == 0 => format!("{} minutes", s / 60),
        s => format!("{s} seconds"),
    }
}
