//! Terminal UI: list of sessions, attach with Enter, back with Ctrl+Q.
pub mod app;
pub mod input;
pub mod newflow;
pub mod ui;

use crate::ops::{self, Ctx};
use crate::sleep;
use anyhow::{Context, Result};
use app::{Action, App};
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::DefaultTerminal;
use std::sync::mpsc;
use std::time::Duration;

const TICK: Duration = Duration::from_secs(1);

fn refresh(ctx: &Ctx, app: &mut App) {
    match ops::load_rows(ctx) {
        Ok((rows, store)) => {
            app.set_rows(rows);
            app.recent_dirs = store.recent_dirs.into_iter().filter(|d| d.is_dir()).collect();
        }
        Err(e) => app.flash = Some(format!("{e:#}")),
    }
}

fn preview(ctx: &Ctx, app: &App, width: u16) -> Option<String> {
    if width < ui::WIDE {
        return None;
    }
    let row = app.selected_row()?;
    if !app::is_running(row.state) {
        return None;
    }
    ctx.tmux.capture_pane(&row.name).ok()
}

fn draw(term: &mut DefaultTerminal, ctx: &Ctx, app: &App) -> Result<()> {
    let width = term.size()?.width;
    let pv = preview(ctx, app, width);
    term.draw(|f| ui::draw(f, app, pv.as_deref()))?;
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

pub fn run(ctx: Ctx) -> Result<()> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut app = App::new(vec![], cwd);
    let mut term = ratatui::init();
    let (tx, rx) = mpsc::channel::<String>();
    refresh(&ctx, &mut app);
    let result = (|| -> Result<()> {
        loop {
            draw(&mut term, &ctx, &app)?;
            if event::poll(TICK)? {
                let Event::Key(key) = event::read()? else { continue };
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                let action = app.on_key(key);
                if !matches!(action, Action::None) {
                    app.flash = None;
                }
                if !perform(&mut term, &ctx, &mut app, action, &tx)? {
                    return Ok(());
                }
            }
            while let Ok(msg) = rx.try_recv() {
                app.flash = Some(msg);
                app.sleeping = false;
            }
            refresh(&ctx, &mut app);
        }
    })();
    ratatui::restore();
    result
}

fn busy(term: &mut DefaultTerminal, ctx: &Ctx, app: &mut App, msg: String) -> Result<()> {
    app.flash = Some(msg);
    draw(term, ctx, app)
}

/// Returns false to quit.
fn perform(term: &mut DefaultTerminal, ctx: &Ctx, app: &mut App, action: Action, tx: &mpsc::Sender<String>) -> Result<bool> {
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
            busy(term, ctx, app, format!("starting {name}…"))?;
            match ops::start(ctx, &name, mode) {
                Ok(()) if then_attach => report(app, attach(term, ctx, &name)),
                Ok(()) => app.flash = Some(format!("{name} started")),
                Err(e) => app.flash = Some(format!("{name}: {e:#}")),
            }
        }
        Action::Create { name, dir, prompt, attach: then_attach } => {
            busy(term, ctx, app, format!("starting {name}…"))?;
            match ops::create(ctx, &name, &dir, prompt.as_deref()) {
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
                let msg = match sleep::sleep_sessions(&ctx, names.as_deref(), &sleep::SleepTimings::default()) {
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
