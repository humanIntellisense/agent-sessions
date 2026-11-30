//! Terminal UI: list of sessions, attach with Enter, back with Ctrl+Q.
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

/// Redraw often enough for the spinner; data and the preview reload every `ui.refresh_ms`.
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

fn preview(ctx: &Ctx, app: &App) -> Option<String> {
    let row = app.selected_row()?;
    if !app::is_running(row.state) {
        return None;
    }
    ctx.tmux.capture_pane(&row.name).ok()
}

fn draw(term: &mut DefaultTerminal, app: &App, pv: Option<&str>) -> Result<()> {
    let depth = *DEPTH.get_or_init(colors::Depth::detect);
    term.draw(|f| {
        ui::draw(f, app, pv);
        colors::adapt(f.buffer_mut(), depth, &app.theme);
    })?;
    Ok(())
}

/// Hand the terminal to `tmux attach`; take it back when the user detaches (Ctrl+Q).
fn attach(term: &mut DefaultTerminal, ctx: &Ctx, name: &str) -> Result<()> {
    ratatui::restore();
    let status = ctx.tmux.attach_command(name).status();
    *term = ratatui::init();
    term.clear()?;
    status.context("running tmux attach")?;
    Ok(())
}

pub fn run(mut ctx: Ctx) -> Result<()> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut app = App::new(vec![], cwd);
    app.set_config(ctx.config.clone());
    app.codex_available = ctx.codex_bin.is_some();
    DEPTH.get_or_init(|| colors::Depth::from_setting(&ctx.config.ui.colors));
    let data_every = Duration::from_millis(ctx.config.ui.refresh_ms);
    let mut term = ratatui::init();
    let (tx, rx) = mpsc::channel::<String>();
    refresh(&ctx, &mut app);
    let mut pv = preview(&ctx, &app);
    let mut last_data = std::time::Instant::now();
    let result = (|| -> Result<()> {
        loop {
            draw(&mut term, &app, pv.as_deref())?;
            let mut key_pressed = false;
            if event::poll(FRAME)? {
                key_pressed = true;
                let Event::Key(key) = event::read()? else { continue };
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                let action = app.on_key(key);
                if !matches!(action, Action::None) {
                    app.flash = None;
                }
                if !perform(&mut term, &ctx, &mut app, action, &tx, pv.as_deref())? {
                    return Ok(());
                }
            }
            while let Ok(msg) = rx.try_recv() {
                app.flash = Some(msg);
                app.sleeping = false;
            }
            if last_data.elapsed() >= data_every {
                // codex may have been installed while the list is open
                if ctx.codex_bin.is_none() {
                    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
                    let path = std::env::var_os("PATH");
                    ctx.codex_bin = ops::locate_codex(None, path.as_deref(), &home, &ctx.paths, &ctx.config);
                    app.codex_available = ctx.codex_bin.is_some();
                }
                refresh(&ctx, &mut app);
                last_data = std::time::Instant::now();
                pv = preview(&ctx, &app);
            } else if key_pressed {
                pv = preview(&ctx, &app);
            }
        }
    })();
    ratatui::restore();
    result
}

/// Show a message while a slow action runs, keeping the last preview on screen.
pub fn busy<B: ratatui::backend::Backend>(term: &mut ratatui::Terminal<B>, app: &mut App, msg: String, pv: Option<&str>) -> Result<()>
where
    B::Error: Send + Sync + 'static,
{
    app.flash = Some(msg);
    term.draw(|f| ui::draw(f, app, pv))?;
    Ok(())
}

/// Returns false to quit.
fn perform(
    term: &mut DefaultTerminal,
    ctx: &Ctx,
    app: &mut App,
    action: Action,
    tx: &mpsc::Sender<String>,
    pv: Option<&str>,
) -> Result<bool> {
    let report = |app: &mut App, r: Result<()>| {
        if let Err(e) = r {
            app.flash = Some(format!("{e:#}"));
        }
    };
    match action {
        Action::None => {}
        Action::Quit => return Ok(false),
        Action::Attach(name) => report(app, attach(term, ctx, &name)),
        Action::Start { name, mode, attach: then_attach } => {
            busy(term, app, format!("starting {name}…"), pv)?;
            match ops::start(ctx, &name, mode) {
                Ok(()) if then_attach => report(app, attach(term, ctx, &name)),
                Ok(()) => app.flash = Some(format!("{name} started")),
                Err(e) => app.flash = Some(format!("{name}: {e:#}")),
            }
        }
        Action::Create { kind, name, dir, prompt, attach: then_attach } => {
            busy(term, app, format!("starting {name}…"), pv)?;
            match ops::create(ctx, kind, &name, &dir, prompt.as_deref()) {
                Ok(_) if then_attach => report(app, attach(term, ctx, &name)),
                Ok(_) => app.flash = Some(format!("{name} started")),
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
        Action::Sleep(names) => {
            let n = names.as_ref().map(Vec::len);
            app.flash = Some(match n {
                Some(1) => "sleeping 1 session… (writing hand-off notes)".to_string(),
                Some(k) => format!("sleeping {k} sessions… (writing hand-off notes)"),
                None => "sleeping all sessions… (writing hand-off notes)".to_string(),
            });
            app.sleeping = true;
            let ctx = ctx.clone();
            let tx = tx.clone();
            std::thread::spawn(move || {
                let msg = match sleep::sleep_sessions(&ctx, names.as_deref(), &sleep::SleepTimings::from_config(&ctx.config)) {
                    Ok(out) => sleep::summary(&out),
                    Err(e) => format!("sleep failed: {e:#}"),
                };
                let _ = tx.send(msg);
            });
        }
    }
    refresh(ctx, app);
    Ok(true)
}
