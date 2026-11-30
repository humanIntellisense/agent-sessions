use crate::agent::{find_program, launch_argv, login_shell, Launch};
use crate::config::Config;
use crate::install::ensure_generated;
use crate::paths::Paths;
use crate::status::{read_status, remove_status, write_status, State, Status};
use crate::store::{validate_name, Kind, SessionRecord, Store};
use crate::tmux::Tmux;
use anyhow::{anyhow, bail, Context, Result};
use chrono::Utc;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Everything operations need; tests swap in a fake claude, a throwaway tmux socket and a short grace.
#[derive(Debug, Clone)]
pub struct Ctx {
    pub paths: Paths,
    pub tmux: Tmux,
    pub shell: String,
    pub claude_bin: String,
    /// None when codex is not installed: Codex sessions then cannot start.
    pub codex_bin: Option<String>,
    pub sessions_bin: PathBuf,
    pub start_grace: Duration,
    pub extra_env: Vec<(String, String)>,
    /// Settings from sessions.conf (defaults where the file has none or a bad value).
    pub config: Config,
    /// What was wrong in sessions.conf, if anything.
    pub config_warnings: Vec<String>,
}

/// The shell sessions run in: `shell.program` if set, else the login shell.
pub fn configured_shell(config: &Config) -> String {
    Some(config.shell.program.trim()).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(login_shell)
}

/// A program's path: the environment override, else the configured path, else a PATH/cache/
/// search-folder lookup.
pub fn resolve_program(
    name: &str,
    env_override: Option<String>,
    configured: &str,
    path_var: Option<&std::ffi::OsStr>,
    home: &Path,
    cache: &Path,
    dirs: &[String],
) -> Option<String> {
    env_override
        .filter(|s| !s.is_empty())
        .or_else(|| {
            Some(configured.trim())
                .filter(|s| !s.is_empty())
                .map(|s| crate::agent::expand_home(s, home).display().to_string())
        })
        .or_else(|| find_program(name, path_var, home, cache, dirs).map(|p| p.display().to_string()))
}

impl Ctx {
    pub fn from_env() -> Result<Ctx> {
        let paths = Paths::from_env()?;
        let tmux = Tmux::from_env(&paths);
        let file = paths.config_file();
        let mut warnings = Vec::new();
        if let Err(e) = crate::config::ensure_file(&file) {
            warnings.push(format!("could not create {}: {e:#}", file.display()));
        }
        let loaded = crate::config::load(&file)?;
        warnings.extend(loaded.warnings);
        let mut ctx = Ctx {
            paths,
            tmux,
            shell: String::new(),
            claude_bin: String::new(),
            codex_bin: None,
            sessions_bin: std::env::current_exe().context("locating the sessions binary")?,
            start_grace: Duration::ZERO,
            extra_env: Vec::new(),
            config: Config::default(),
            config_warnings: warnings,
        };
        ctx.apply_config(loaded.config);
        Ok(ctx)
    }

    /// Use new settings: program paths, shell and start timeout are worked out again
    /// (environment variables still win).
    pub fn apply_config(&mut self, config: Config) {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let path_var = std::env::var_os("PATH");
        self.claude_bin = resolve_program(
            "claude",
            std::env::var("SESSIONS_CLAUDE_BIN").ok(),
            &config.claude.program,
            path_var.as_deref(),
            &home,
            &self.paths.claude_path_cache(),
            &config.program_search.dirs,
        )
        .unwrap_or_else(|| "claude".to_string());
        self.codex_bin =
            locate_codex(std::env::var("SESSIONS_CODEX_BIN").ok(), path_var.as_deref(), &home, &self.paths, &config);
        self.shell = configured_shell(&config);
        self.start_grace = std::env::var("SESSIONS_START_GRACE_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .map(Duration::from_millis)
            .unwrap_or(Duration::from_millis(config.general.start_timeout_ms));
        self.config = config;
    }
}

/// The codex program: `override_bin` (SESSIONS_CODEX_BIN) if non-empty, else `codex.program`,
/// else a PATH/cache/search-folder lookup.
pub fn locate_codex(
    override_bin: Option<String>,
    path_var: Option<&std::ffi::OsStr>,
    home: &Path,
    paths: &Paths,
    config: &Config,
) -> Option<String> {
    resolve_program(
        "codex",
        override_bin,
        &config.codex.program,
        path_var,
        home,
        &paths.program_path_cache("codex"),
        &config.program_search.dirs,
    )
}

/// Status for a Codex session as it starts. Codex sends no hook until its first prompt, so a stale
/// state must not linger: working when it starts with a task, otherwise ready. Keeps `interrupted`.
pub fn codex_start_status(prev: Option<&Status>, has_prompt: bool) -> Status {
    let state = if has_prompt { State::Working } else { State::Done };
    Status { interrupted: prev.is_some_and(|s| s.interrupted), ..Status::after(prev, state) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartMode {
    /// Wake from a hand-off if the session is asleep with one, otherwise resume.
    Auto,
    Resume,
    /// New, empty conversation in the same folder.
    Fresh,
}

#[derive(Debug, Default, PartialEq)]
pub struct RestoreReport {
    pub started: Vec<String>,
    pub failed: Vec<(String, String)>,
}

pub fn running(ctx: &Ctx) -> HashSet<String> {
    ctx.tmux.list_sessions().unwrap_or_default()
}

fn spawn(ctx: &Ctx, rec: &SessionRecord, launch: &Launch) -> Result<()> {
    if !rec.dir.is_dir() {
        bail!("folder {} no longer exists", rec.dir.display());
    }
    let argv = launch_argv(ctx, rec, launch)?;
    if rec.kind == Kind::Codex {
        // Codex's sandbox fails to start if a writable root is missing.
        let root = ctx.paths.handoffs_root();
        std::fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
        // Codex sends no hook until its first prompt: start it as ready, not with a stale
        // working/stopped/asleep state, keeping the interrupted mark.
        let has_prompt = matches!(launch, Launch::New { prompt: Some(_), .. });
        let prev = read_status(&ctx.paths, &rec.id);
        write_status(&ctx.paths, &rec.id, &codex_start_status(prev.as_ref(), has_prompt))?;
    }
    let mut env = vec![
        ("SESSIONS_ID".to_string(), rec.id.clone()),
        ("SESSIONS_TMUX_SOCKET".to_string(), ctx.tmux.socket.clone()),
    ];
    env.extend(ctx.extra_env.iter().cloned());
    ctx.tmux.new_session(&rec.name, &rec.dir, &env, &argv)
}

fn set_error(ctx: &Ctx, id: &str, err: Option<String>) {
    let _ = Store::update(&ctx.paths, |s| {
        if let Some(r) = s.by_id_mut(id) {
            r.last_restore_error = err;
            if r.last_restore_error.is_none() {
                r.pending_rename = None;
            }
        }
        Ok(())
    });
}

/// After spawning, wait once for `start_grace`; anything gone by then failed to start.
fn confirm(ctx: &Ctx, spawned: Vec<(String, String)>, results: &mut Vec<(String, Result<()>)>) {
    if spawned.is_empty() {
        return;
    }
    std::thread::sleep(ctx.start_grace);
    let alive = running(ctx);
    for (name, id) in spawned {
        if alive.contains(&name) {
            set_error(ctx, &id, None);
            results.push((name, Ok(())));
        } else {
            let msg = format!("{name} exited right after starting");
            set_error(ctx, &id, Some(msg.clone()));
            results.push((name, Err(anyhow!(msg))));
        }
    }
}

pub fn create(ctx: &Ctx, kind: Kind, name: &str, dir: &Path, prompt: Option<&str>) -> Result<SessionRecord> {
    // Checked before the record is saved, so a refusal leaves nothing behind.
    if kind == Kind::Shell && prompt.is_some() {
        bail!("shell sessions take no first task");
    }
    if kind == Kind::Codex && ctx.codex_bin.is_none() {
        bail!("codex not found — install it or set SESSIONS_CODEX_BIN");
    }
    ensure_generated(&ctx.paths, &ctx.sessions_bin, &ctx.config)?;
    let dir = dir
        .canonicalize()
        .ok()
        .filter(|d| d.is_dir())
        .ok_or_else(|| anyhow!("folder {} does not exist", dir.display()))?;
    let rec = Store::update(&ctx.paths, |s| {
        validate_name(name, s, None).map_err(|e| anyhow!(e))?;
        let rec = SessionRecord {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_string(),
            dir: dir.clone(),
            kind,
            // Claude takes the id we choose; Codex reports its own from its first hook.
            agent_session_id: if kind == Kind::Claude { uuid::Uuid::new_v4().to_string() } else { String::new() },
            created_at: Utc::now(),
            last_restore_error: None,
            sleep: None,
            pending_rename: None,
            started: false,
        };
        s.sessions.push(rec.clone());
        s.push_recent_dir(&dir, ctx.config.general.recent_folders);
        s.last_kind = kind;
        Ok(rec)
    })?;
    let launch = Launch::New { claude_id: rec.agent_session_id.clone(), prompt: prompt.map(str::to_string) };
    if let Err(e) = spawn(ctx, &rec, &launch) {
        set_error(ctx, &rec.id, Some(e.to_string()));
        return Err(e);
    }
    let mut results = Vec::new();
    confirm(ctx, vec![(rec.name.clone(), rec.id.clone())], &mut results);
    results.pop().map(|(_, r)| r).unwrap_or(Ok(()))?;
    Ok(rec)
}

pub fn start(ctx: &Ctx, name: &str, mode: StartMode) -> Result<()> {
    start_many(ctx, &[name.to_string()], mode)
        .pop()
        .map(|(_, r)| r)
        .unwrap_or_else(|| Err(anyhow!("no session named {name}")))
}

/// Decide the launch for one record, persisting any new Claude session id before spawning.
fn plan_launch(ctx: &Ctx, name: &str, mode: StartMode) -> Result<(SessionRecord, Launch)> {
    Store::update(&ctx.paths, |s| {
        let rec = s.find_mut(name).ok_or_else(|| anyhow!("no session named {name}"))?;
        if rec.kind == Kind::Shell {
            return Ok((rec.clone(), Launch::New { claude_id: String::new(), prompt: None }));
        }
        let wake = mode == StartMode::Auto && rec.sleep.as_ref().is_some_and(|sl| sl.handoff_ok);
        let launch = if wake {
            let sl = rec.sleep.clone().expect("checked");
            rec.agent_session_id = fresh_id(rec.kind);
            rec.started = false;
            Launch::New {
                claude_id: rec.agent_session_id.clone(),
                prompt: Some(crate::sleep::wake_prompt(&ctx.config.sleep, &sl.handoff_path, sl.was_working)),
            }
        } else if mode == StartMode::Fresh {
            rec.agent_session_id = fresh_id(rec.kind);
            rec.sleep = None;
            rec.started = false;
            Launch::New { claude_id: rec.agent_session_id.clone(), prompt: None }
        } else if !rec.started || rec.agent_session_id.is_empty() {
            // Claude never got going under this id (e.g. the first start failed): create it.
            Launch::New { claude_id: rec.agent_session_id.clone(), prompt: None }
        } else {
            Launch::Resume { claude_id: rec.agent_session_id.clone() }
        };
        Ok((rec.clone(), launch))
    })
}

/// A new conversation id: ours for Claude, empty for Codex (it reports its own).
fn fresh_id(kind: Kind) -> String {
    if kind == Kind::Claude { uuid::Uuid::new_v4().to_string() } else { String::new() }
}

pub fn start_many(ctx: &Ctx, names: &[String], mode: StartMode) -> Vec<(String, Result<()>)> {
    let mut results = Vec::new();
    if let Err(e) = ensure_generated(&ctx.paths, &ctx.sessions_bin, &ctx.config) {
        return names.iter().map(|n| (n.clone(), Err(anyhow!("{e:#}")))).collect();
    }
    let alive = running(ctx);
    let mut spawned = Vec::new();
    for name in names {
        if alive.contains(name) {
            results.push((name.clone(), Ok(())));
            continue;
        }
        let outcome = plan_launch(ctx, name, mode).and_then(|(rec, launch)| {
            spawn(ctx, &rec, &launch).inspect_err(|e| set_error(ctx, &rec.id, Some(e.to_string())))?;
            Ok(rec.id)
        });
        match outcome {
            Ok(id) => spawned.push((name.clone(), id)),
            Err(e) => results.push((name.clone(), Err(e))),
        }
    }
    confirm(ctx, spawned, &mut results);
    results
}

/// Start every saved session that is not running. Never stops at one failure.
pub fn restore_all(ctx: &Ctx) -> RestoreReport {
    let store = match Store::load(&ctx.paths) {
        Ok(s) => s,
        Err(e) => {
            return RestoreReport { started: vec![], failed: vec![("sessions.json".into(), format!("{e:#}"))] };
        }
    };
    let alive = running(ctx);
    let mut names = Vec::new();
    for rec in store.sessions.iter().filter(|r| !alive.contains(&r.name)) {
        // shells have no agent turn to interrupt
        if rec.sleep.is_none() && rec.kind != Kind::Shell {
            let prev = read_status(&ctx.paths, &rec.id);
            let was_busy = prev.as_ref().is_some_and(|s| matches!(s.state, State::Working | State::Waiting));
            if was_busy {
                let st = Status { interrupted: true, ..Status::after(prev.as_ref(), State::Stopped) };
                let _ = write_status(&ctx.paths, &rec.id, &st);
            }
        }
        names.push(rec.name.clone());
    }
    let mut report = RestoreReport::default();
    for (name, r) in start_many(ctx, &names, StartMode::Auto) {
        match r {
            Ok(()) => report.started.push(name),
            Err(e) => report.failed.push((name, format!("{e:#}"))),
        }
    }
    report
}

pub fn delete(ctx: &Ctx, name: &str) -> Result<()> {
    let rec = Store::update(&ctx.paths, |s| {
        let i = s
            .sessions
            .iter()
            .position(|r| r.name == name)
            .ok_or_else(|| anyhow!("no session named {name}"))?;
        // tmux first: if stopping Claude fails, the record stays so nothing is orphaned.
        if running(ctx).contains(name) {
            ctx.tmux.kill_session(name)?;
        }
        Ok(s.sessions.remove(i))
    })?;
    remove_status(&ctx.paths, &rec.id);
    Ok(())
}

pub fn rename(ctx: &Ctx, old: &str, new: &str) -> Result<()> {
    let is_running = running(ctx).contains(old);
    let rec = Store::update(&ctx.paths, |s| {
        let id = s.find(old).ok_or_else(|| anyhow!("no session named {old}"))?.id.clone();
        validate_name(new, s, Some(&id)).map_err(|e| anyhow!(e))?;
        // tmux first: the store is saved only if the tmux rename worked.
        if is_running {
            ctx.tmux.rename_session(old, new)?;
        }
        let r = s.by_id_mut(&id).expect("found above");
        r.name = new.to_string();
        Ok(r.clone())
    })?;
    if !is_running {
        return Ok(());
    }
    // `/rename` is a Claude command; other kinds are renamed in tmux and the store only.
    if rec.kind != Kind::Claude {
        return Ok(());
    }
    let idle = read_status(&ctx.paths, &rec.id).is_some_and(|s| s.state == State::Done);
    if idle {
        ctx.tmux.send_literal(new, &format!("/rename {new}"))?;
        ctx.tmux.send_keys(new, &["Enter"])?;
    } else {
        Store::update(&ctx.paths, |s| {
            if let Some(r) = s.by_id_mut(&rec.id) {
                r.pending_rename = Some(new.to_string());
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// Current list rows plus the store they came from.
pub fn load_rows(ctx: &Ctx) -> Result<(Vec<crate::view::Row>, Store)> {
    let store = Store::load(&ctx.paths)?;
    let alive = running(ctx);
    let mut statuses = std::collections::HashMap::new();
    for r in &store.sessions {
        match read_status(&ctx.paths, &r.id) {
            Some(s) => {
                statuses.insert(r.id.clone(), s);
            }
            // Started but no hook has run yet: Claude may be showing a screen that needs the user.
            // (shells never show such screens: skip the tmux call)
            None if alive.contains(&r.name) && r.kind != Kind::Shell => {
                let pane = ctx.tmux.capture_pane(&r.name).unwrap_or_default();
                if let Some(msg) = crate::view::pane_blocker(&pane, r.kind) {
                    let st = Status { message: Some(msg), ..Status::new(State::Waiting) };
                    statuses.insert(r.id.clone(), st);
                }
            }
            None => {}
        }
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let pane_cmds = if store.sessions.iter().any(|r| r.kind == Kind::Shell) {
        ctx.tmux.pane_commands().unwrap_or_default()
    } else {
        Default::default()
    };
    let rows = crate::view::build_rows(&store, &statuses, &alive, &pane_cmds, &ctx.shell, &ctx.config.shell.idle_names, Utc::now(), &home);
    Ok((rows, store))
}
