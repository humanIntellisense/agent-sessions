pub mod app;
pub mod colors;
pub mod input;
pub mod keymap;
pub mod newflow;
pub mod settings;
pub mod ui;

use crate::ops::{self, Ctx};
use crate::sleep;
use anyhow::{Context, Result};
use app::{Action, App};
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::DefaultTerminal;
use std::sync::mpsc;
use std::time::Duration;

const FRAME: Duration = Duration::from_millis(250);
static DEPTH: std::sync::OnceLock<colors::Depth> = std::sync::OnceLock::new();

fn refresh(ctx: &Ctx, app: &mut App) {
    match ops::load_rows(ctx) {
        Ok((rows, store)) => {
            app.set_rows(rows);
            app.last_kind = store.last_kind;
            app.recent_dirs = store.recent_dirs.into_iter().filter(|d| d.is_dir()).collect();
        }
        Err(e) => app.flash = Some(format!("{e:#}")),
    }
}

pub type Stamp = Option<(std::time::SystemTime, u64)>;

pub fn config_mtime(ctx: &Ctx) -> Stamp {
    let m = std::fs::metadata(ctx.paths.config_file()).ok()?;
    Some((m.modified().ok()?, m.len()))
}

fn reload_config(ctx: &mut Ctx, app: &mut App) -> Result<Vec<String>> {
    let loaded = crate::config::load(&ctx.paths.config_file())?;
    if loaded.unreadable {
        return Ok(loaded.warnings);
    }
    ctx.apply_config(loaded.config.clone());
    app.set_config(loaded.config);
    app.codex_available = ctx.codex_bin.is_some();
    apply_tmux(ctx, app)?;
    Ok(loaded.warnings)
}

fn apply_tmux(ctx: &Ctx, app: &mut App) -> Result<()> {
    if app.tmux_applied.as_ref() == Some(&ctx.config.tmux) {
        return Ok(());
    }
    app.tmux_applied = None;
    crate::install::apply_tmux_settings(ctx)?;
    app.tmux_applied = Some(ctx.config.tmux.clone());
    Ok(())
}

fn warnings_text(w: &[String]) -> Option<String> {
    let first = w.first()?;
    let more = if w.len() > 1 { format!(" (+{} more: sessions config check)", w.len() - 1) } else { String::new() };
    Some(format!("settings: {first}{more}"))
}

pub fn reload_if_changed(ctx: &mut Ctx, app: &mut App, seen: &mut Stamp) -> bool {
    let now = config_mtime(ctx);
    if now == *seen {
        return false;
    }
    *seen = now;
    match reload_config(ctx, app) {
        Ok(w) => app.flash = Some(warnings_text(&w).unwrap_or_else(|| "settings reloaded".to_string())),
        Err(e) => app.flash = Some(format!("settings: {e:#}")),
    }
    true
}

pub fn save_setting(ctx: &mut Ctx, app: &mut App, key: &str, value: Option<&crate::config::Value>) -> Result<String> {
    let file = ctx.paths.config_file();
    match value {
        Some(v) => crate::config::set_value(&file, key, v)?,
        None => crate::config::reset_value(&file, key)?,
    }
    let warnings = reload_config(ctx, app)?;
    let applies = crate::config::find(key).map(|s| s.applies.text()).unwrap_or("");
    let done = if value.is_some() { "saved" } else { "back to default" };
    Ok(warnings_text(&warnings).unwrap_or_else(|| format!("{done} · {applies}")))
}

fn edit_external(term: &mut DefaultTerminal, ctx: &Ctx, key: &str) -> Result<Option<String>> {
    let current = ctx.config.value(key).map(|v| settings::value_text(&v)).unwrap_or_default();
    let tmp = ctx.paths.state_dir.join(format!("edit-{}.txt", key.replace('.', "-")));
    std::fs::create_dir_all(&ctx.paths.state_dir)?;
    std::fs::write(&tmp, format!("{current}\n"))?;
    ratatui::restore();
    let ran = crate::config::open_in_editor(&tmp);
    *term = ratatui::init();
    term.clear()?;
    let text = std::fs::read_to_string(&tmp);
    let _ = std::fs::remove_file(&tmp);
    ran.context("nothing saved")?;
    let mut text = text?;
    if text.ends_with('\n') {
        text.pop();
    }
    Ok((text != current).then_some(text))
}

fn preview(ctx: &Ctx, app: &App) -> Option<String> {
    let row = app.selected_row()?;
    if !app::is_running(row.state) {
        return None;
    }
    ctx.tmux.capture_pane(&row.name).ok()
}

fn depth() -> colors::Depth {
    *DEPTH.get_or_init(colors::Depth::detect)
}

fn draw(term: &mut DefaultTerminal, app: &App, pv: Option<&str>) -> Result<()> {
    paint(term, app, pv, depth())
}

fn paint<B: ratatui::backend::Backend>(term: &mut ratatui::Terminal<B>, app: &App, pv: Option<&str>, depth: colors::Depth) -> Result<()>
where
    B::Error: Send + Sync + 'static,
{
    term.draw(|f| {
        ui::draw(f, app, pv);
        colors::adapt(f.buffer_mut(), depth, &app.theme);
    })?;
    Ok(())
}

fn attach(term: &mut DefaultTerminal, ctx: &Ctx, name: &str) -> Result<()> {
    ratatui::restore();
    let status = ctx.tmux.attach_command(name).status();
    *term = ratatui::init();
    term.clear()?;
    status.context("running tmux attach")?;
    Ok(())
}

enum Done {
    Slept(String),
    Started { name: String, created: bool, attached: bool, result: Result<()> },
    UpdateChecked(Result<crate::update::Check>),
    UpdateInstalled(Result<String>),
}

struct Work {
    tx: mpsc::Sender<Done>,
    sleeps: usize,
}

const CODEX_EVERY: Duration = Duration::from_secs(30);

fn selected_name(app: &App) -> Option<String> {
    app.selected_row().map(|r| r.name.clone())
}

fn finished(app: &mut App, work: &mut Work, done: Done) {
    match done {
        Done::Slept(msg) => {
            work.sleeps = work.sleeps.saturating_sub(1);
            app.sleeping = work.sleeps > 0;
            app.flash = Some(msg);
        }
        Done::UpdateChecked(result) => {
            app.updating = None;
            match result {
                Ok(crate::update::Check::UpToDate { current }) => app.flash = Some(format!("{current} is the latest version")),
                Ok(crate::update::Check::Available { latest, .. }) if matches!(app.mode, app::Mode::List) => {
                    app.mode = app::Mode::Confirm(app::Confirm::Update(latest));
                }
                Ok(crate::update::Check::Available { latest, .. }) => {
                    let u = app.keys.label(keymap::ListAction::Update);
                    app.flash = Some(if u.is_empty() {
                        format!("{latest} is available: run sessions update")
                    } else {
                        format!("{latest} is available: press {u} to update")
                    });
                }
                Err(e) => app.flash = Some(format!("update: {e}")),
            }
        }
        Done::UpdateInstalled(result) => {
            app.updating = None;
            app.flash = Some(match result {
                Ok(v) => {
                    app.installed = Some(v.clone());
                    format!("installed {v} — quit and reopen sessions to use it")
                }
                Err(e) => format!("update failed: {e}"),
            });
        }
        Done::Started { name, created, attached, result } => match result {
            Ok(()) if !attached => app.flash = Some(format!("{name} started")),
            Ok(()) => {}
            Err(e) => {
                if created && matches!(&app.mode, app::Mode::New(newflow::NewFlow::Created { name: n }) if *n == name) {
                    app.mode = app::Mode::List;
                }
                app.flash = Some(format!("{name}: {e:#}"));
            }
        },
    }
}

pub fn run(mut ctx: Ctx) -> Result<()> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut app = App::new(vec![], cwd);
    app.set_config(ctx.config.clone());
    app.codex_available = ctx.codex_bin.is_some();
    DEPTH.get_or_init(|| colors::Depth::from_setting(&ctx.config.ui.colors));
    let data_every = Duration::from_millis(ctx.config.ui.refresh_ms);
    app.flash = warnings_text(&ctx.config_warnings);
    if let Err(e) = apply_tmux(&ctx, &mut app) {
        app.flash = Some(format!("tmux settings: {e:#}"));
    }
    let mut seen = config_mtime(&ctx);
    let mut term = ratatui::init();
    let (tx, rx) = mpsc::channel::<Done>();
    let mut work = Work { tx, sleeps: 0 };
    refresh(&ctx, &mut app);
    let mut pv = preview(&ctx, &app);
    let mut pv_for = selected_name(&app);
    let mut last_data = std::time::Instant::now();
    let mut last_codex = std::time::Instant::now();
    let result = (|| -> Result<()> {
        loop {
            draw(&mut term, &app, pv.as_deref())?;
            let mut stale_preview = false;
            if event::poll(FRAME)? {
                let Event::Key(key) = event::read()? else { continue };
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                let action = app.on_key(key);
                let reloads = action.reloads();
                if reloads {
                    app.flash = None;
                }
                if !perform(&mut term, &mut ctx, &mut app, action, &mut work, pv.as_deref(), &mut seen)? {
                    return Ok(());
                }
                stale_preview = reloads || selected_name(&app) != pv_for;
            }
            while let Ok(done) = rx.try_recv() {
                finished(&mut app, &mut work, done);
                stale_preview = true;
            }
            if last_data.elapsed() >= data_every {
                reload_if_changed(&mut ctx, &mut app, &mut seen);
                if ctx.codex_bin.is_none() && last_codex.elapsed() >= CODEX_EVERY {
                    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
                    let path = std::env::var_os("PATH");
                    ctx.codex_bin = ops::locate_codex(None, path.as_deref(), &home, &ctx.paths, &ctx.config);
                    app.codex_available = ctx.codex_bin.is_some();
                    last_codex = std::time::Instant::now();
                }
                refresh(&ctx, &mut app);
                last_data = std::time::Instant::now();
                stale_preview = true;
            }
            if stale_preview {
                pv = preview(&ctx, &app);
                pv_for = selected_name(&app);
            }
        }
    })();
    ratatui::restore();
    result
}

pub fn busy<B: ratatui::backend::Backend>(
    term: &mut ratatui::Terminal<B>,
    app: &mut App,
    msg: String,
    pv: Option<&str>,
    depth: colors::Depth,
) -> Result<()>
where
    B::Error: Send + Sync + 'static,
{
    app.flash = Some(msg);
    paint(term, app, pv, depth)
}

fn perform(
    term: &mut DefaultTerminal,
    ctx: &mut Ctx,
    app: &mut App,
    action: Action,
    work: &mut Work,
    pv: Option<&str>,
    seen: &mut Stamp,
) -> Result<bool> {
    let report = |app: &mut App, r: Result<()>| {
        if let Err(e) = r {
            app.flash = Some(format!("{e:#}"));
        }
    };
    let reloads = action.reloads();
    match action {
        Action::None => {}
        Action::Quit => return Ok(false),
        Action::SaveSetting { key, value } => {
            app.flash = Some(save_setting(ctx, app, &key, Some(&value)).unwrap_or_else(|e| format!("{e:#}")));
            *seen = config_mtime(ctx);
        }
        Action::ResetSetting { key } => {
            app.flash = Some(save_setting(ctx, app, &key, None).unwrap_or_else(|e| format!("{e:#}")));
            *seen = config_mtime(ctx);
        }
        Action::EditExternal { key } => match edit_external(term, ctx, &key) {
            Ok(Some(text)) => {
                let value = crate::config::Value::Text(text);
                app.flash = Some(save_setting(ctx, app, &key, Some(&value)).unwrap_or_else(|e| format!("{e:#}")));
                *seen = config_mtime(ctx);
            }
            Ok(None) => app.flash = Some("no change".to_string()),
            Err(e) => app.flash = Some(format!("{e:#}")),
        },
        Action::Attach(name) => report(app, attach(term, ctx, &name)),
        Action::Start { name, mode, attach: then_attach } => {
            busy(term, app, format!("starting {name}…"), pv, depth())?;
            match ops::begin_start(ctx, &name, mode) {
                Ok(pending) => {
                    confirm_in_background(ctx, work, &name, pending, false, then_attach);
                    if then_attach {
                        report(app, attach(term, ctx, &name));
                    }
                }
                Err(e) => app.flash = Some(format!("{name}: {e:#}")),
            }
        }
        Action::Create { kind, name, dir, prompt, attach: then_attach } => {
            busy(term, app, format!("starting {name}…"), pv, depth())?;
            match ops::begin_create(ctx, kind, &name, &dir, prompt.as_deref()) {
                Ok((_, pending)) => {
                    confirm_in_background(ctx, work, &name, pending, true, then_attach);
                    if then_attach {
                        report(app, attach(term, ctx, &name));
                    }
                }
                Err(e) => {
                    app.mode = app::Mode::List;
                    app.flash = Some(format!("{name}: {e:#}"));
                }
            }
        }
        Action::Delete(name) => match ops::delete(ctx, &name) {
            Ok(()) => app.flash = Some(format!("{name} deleted")),
            Err(e) => app.flash = Some(format!("{e:#}")),
        },
        Action::Rename { old, new } => match ops::rename(ctx, &old, &new) {
            Ok(()) => app.flash = Some(format!("{old} → {new}")),
            Err(e) => app.flash = Some(format!("{e:#}")),
        },
        Action::CheckUpdate => {
            app.updating = Some(app::Updating::Checking);
            app.flash = Some("checking for updates…".to_string());
            let tx = work.tx.clone();
            std::thread::spawn(move || {
                let result = check_update();
                let _ = tx.send(Done::UpdateChecked(result));
            });
        }
        Action::InstallUpdate(version) => {
            app.updating = Some(app::Updating::Installing(version.clone()));
            app.flash = Some(format!("installing {version}…"));
            let tx = work.tx.clone();
            std::thread::spawn(move || {
                let result = install_update(&version).map(|()| version);
                let _ = tx.send(Done::UpdateInstalled(result));
            });
        }
        Action::Sleep(names) => {
            let n = names.as_ref().map(Vec::len);
            app.flash = Some(match n {
                Some(1) => "sleeping 1 session… (writing hand-off notes)".to_string(),
                Some(k) => format!("sleeping {k} sessions… (writing hand-off notes)"),
                None => "sleeping all sessions… (writing hand-off notes)".to_string(),
            });
            app.sleeping = true;
            work.sleeps += 1;
            let ctx = ctx.clone();
            let tx = work.tx.clone();
            std::thread::spawn(move || {
                let msg = match sleep::sleep_sessions(&ctx, names.as_deref(), &sleep::SleepTimings::from_config(&ctx.config)) {
                    Ok(out) => sleep::summary(&out),
                    Err(e) => format!("sleep failed: {e:#}"),
                };
                let _ = tx.send(Done::Slept(msg));
            });
        }
    }
    if reloads {
        refresh(ctx, app);
    }
    Ok(true)
}

fn check_update() -> Result<crate::update::Check> {
    let found = crate::update::check(&crate::update::Source::from_env(), env!("CARGO_PKG_VERSION"))?;
    if matches!(found, crate::update::Check::Available { .. }) {
        crate::update::preflight_here()?;
    }
    Ok(found)
}

fn install_update(version: &str) -> Result<()> {
    let plan = crate::update::preflight_here()?;
    crate::update::install(&crate::update::Source::from_env(), version, plan.target, &plan.exe)
}

fn confirm_in_background(ctx: &Ctx, work: &Work, name: &str, pending: ops::Pending, created: bool, attached: bool) {
    let ctx = ctx.clone();
    let tx = work.tx.clone();
    let name = name.to_string();
    std::thread::spawn(move || {
        let result = ops::finish_start(&ctx, pending);
        let _ = tx.send(Done::Started { name, created, attached, result });
    });
}
