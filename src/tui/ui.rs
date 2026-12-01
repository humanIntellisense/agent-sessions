//! Rendering. Works from ~20 columns (phone) up. Below 100 columns the preview sits under the
//! list of tabs; from 100 columns it sits to the right.
use super::app::{App, Confirm, Mode};
use crate::status::State;
use crate::store::Kind;
use crate::view::{format_tokens, glyph, needs_you, Row};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;


/// Cut `s` to at most `w` characters, ending in "…" when shortened.
/// Keep the end of a path: "…/projects/sessions", cut at a "/" when one fits.
pub fn truncate_left(s: &str, w: usize) -> String {
    let n = s.chars().count();
    if n <= w {
        return s.to_string();
    }
    if w == 0 {
        return String::new();
    }
    let chars: Vec<char> = s.chars().collect();
    let tail = &chars[n - (w - 1)..];
    let cut = tail.iter().position(|c| *c == '/').filter(|&i| i + 1 < tail.len()).unwrap_or(0);
    std::iter::once('…').chain(tail[cut..].iter().copied()).collect()
}

/// Width of the shortest useful form of a path: "…/<folder name>".
fn short_dir_len(s: &str) -> usize {
    let name = s.rsplit('/').next().unwrap_or(s).chars().count();
    (name + 2).min(s.chars().count())
}

pub fn truncate(s: &str, w: usize) -> String {
    let n = s.chars().count();
    if n <= w {
        return s.to_string();
    }
    if w == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(w - 1).collect();
    out.push('…');
    out
}

/// The colours the list is drawn with (`[theme]` in sessions.conf). Defaults: Catppuccin Mocha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub background: Color,
    /// a little lighter than the background; with 256 colours see tui::colors
    pub selected: Color,
    pub text: Color,
    pub name: Color,
    pub folder: Color,
    pub waiting: Color,
    pub working: Color,
    pub done: Color,
    pub muted: Color,
    pub error: Color,
    pub claude: Color,
}

impl Theme {
    pub fn from_config(t: &crate::config::Theme) -> Theme {
        let d = crate::config::Config::default().theme;
        let c = |v: &str, dflt: &str| {
            let (r, g, b) = crate::config::parse_color(v).or_else(|| crate::config::parse_color(dflt)).unwrap_or((0, 0, 0));
            Color::Rgb(r, g, b)
        };
        Theme {
            background: c(&t.background, &d.background),
            selected: c(&t.selected, &d.selected),
            text: c(&t.text, &d.text),
            name: c(&t.name, &d.name),
            folder: c(&t.folder, &d.folder),
            waiting: c(&t.waiting, &d.waiting),
            working: c(&t.working, &d.working),
            done: c(&t.done, &d.done),
            muted: c(&t.muted, &d.muted),
            error: c(&t.error, &d.error),
            claude: c(&t.claude, &d.claude),
        }
    }
}

impl Default for Theme {
    fn default() -> Theme {
        Theme::from_config(&crate::config::Config::default().theme)
    }
}

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
pub const SELECTED_BAR: &str = "▌";

pub fn spinner_frame(now_ms: u128) -> &'static str {
    // one frame per redraw (tui::FRAME is 250 ms)
    SPINNER[(now_ms / 250 % SPINNER.len() as u128) as usize]
}

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

pub fn status_label(s: State) -> &'static str {
    match s {
        State::Done => "finished",
        State::Working => "working",
        State::Waiting => "waiting feedback",
        State::Stopped => "stopped",
        State::Asleep => "asleep",
    }
}

fn status_color(s: State, t: &Theme) -> Color {
    match s {
        State::Done => t.done,
        State::Working => t.working,
        State::Waiting => t.waiting,
        State::Stopped | State::Asleep => t.muted,
    }
}

fn status_glyph(s: State, spinner: bool) -> &'static str {
    if s == State::Working && spinner { spinner_frame(now_ms()) } else { glyph(s) }
}

/// How many 2-line tabs to show on a phone, given the rows shared by the list and the preview.
pub fn list_tabs_visible(height: u16, n: usize, max_tabs: usize) -> usize {
    let h = height as usize;
    let min_preview = if h >= 2 + 8 { 8 } else { 3 };
    max_tabs.max(1).min(n.max(1)).min(h.saturating_sub(min_preview) / 2).max(1)
}

fn tab_lines(row: &Row, width: usize, selected: bool, t: &Theme, spinner: bool) -> Vec<Line<'static>> {
    let bg = if selected { t.selected } else { t.background };
    let base = Style::default().bg(bg);
    let color = status_color(row.state, t);
    // the left edge of a tab: a thick purple bar down both lines of the selected one
    let edge = || if selected { Span::styled(SELECTED_BAR, Style::default().fg(t.folder)) } else { Span::raw(" ") };

    // line 1: " name  ✻ 48k ……… 2m "
    // the token count is Claude-only; other kinds show a dim kind marker before the name
    let claude = row.kind == Kind::Claude;
    let tokens = if claude { format!("  ✻ {}", format_tokens(row.tokens)) } else { String::new() };
    let marker = if claude { String::new() } else { format!("{} ", row.kind.marker()) };
    let age = row.age.clone();
    let tail = tokens.chars().count() + age.chars().count() + 1; // "  ✻ 48k" + age + " "
    let name = truncate(&row.name, width.saturating_sub(2 + marker.chars().count() + tail).max(1));
    let pad1 = width.saturating_sub(1 + marker.chars().count() + name.chars().count() + tail).max(1);
    let mut spans = vec![
        edge(),
        Span::styled(marker, Style::default().fg(t.muted)),
        Span::styled(name, Style::default().fg(t.name).add_modifier(Modifier::BOLD)),
    ];
    if claude {
        spans.push(Span::raw("  "));
        spans.push(Span::styled("✻", Style::default().fg(t.claude)));
        spans.push(Span::styled(tokens.trim_start_matches("  ✻").to_string(), Style::default().fg(t.text)));
    }
    spans.push(Span::raw(" ".repeat(pad1)));
    spans.push(Span::styled(format!("{age} "), Style::default().fg(t.muted)));
    let line1 = Line::from(spans).style(base);

    // line 2: " ~/dir ……… ● waiting feedback · tag "
    // Priority when space is short: status, then the folder's own name, then tags and errors,
    // then the rest of the path.
    let label = match row.kind {
        // a shell shows "idle" or the program running in it
        Kind::Shell if row.state == State::Working => row.message.as_deref().unwrap_or("running"),
        Kind::Shell if row.state == State::Done => "idle",
        _ => status_label(row.state),
    };
    let status = truncate(&format!("{} {label}", status_glyph(row.state, spinner)), width.saturating_sub(2).max(1));
    let avail = width.saturating_sub(2 + status.chars().count() + 2); // edges + a gap of 2
    let dir_min = if avail >= 5 { truncate_left(&row.dir_short, short_dir_len(&row.dir_short).min(avail)).chars().count() } else { 0 };
    let mut extra_room = avail - dir_min;
    let mut fit_extra = |text: String| -> Option<String> {
        if extra_room < 5 {
            return None;
        }
        let t = truncate(&text, extra_room);
        extra_room -= t.chars().count();
        Some(t)
    };
    let tags = if row.tags.is_empty() { None } else { fit_extra(row.tags.iter().map(|t| format!(" · {t}")).collect()) };
    let error = row.restore_error.as_ref().and_then(|e| fit_extra(format!(" · {e}")));
    let status = format!("{status}{}", tags.unwrap_or_default());
    let used = status.chars().count() + error.as_ref().map_or(0, |e| e.chars().count());
    let dir = truncate_left(&row.dir_short, width.saturating_sub(2 + used + 2));
    let dir = if dir.chars().count() >= 3 { dir } else { String::new() };
    let pad2 = width.saturating_sub(1 + dir.chars().count() + used + 1).max(1);
    let mut spans = vec![edge(), Span::styled(dir, Style::default().fg(t.folder)), Span::raw(" ".repeat(pad2))];
    spans.push(Span::styled(status, Style::default().fg(color)));
    if let Some(e) = error {
        spans.push(Span::styled(e, Style::default().fg(t.error)));
    }
    spans.push(Span::raw(" "));
    vec![line1, Line::from(spans).style(base)]
}

/// Draw up to `max_tabs` tabs (None: as many as fit), scrolled so the selection is visible.
fn draw_list(f: &mut Frame, app: &App, area: Rect, max_tabs: Option<usize>) {
    let t = &app.theme;
    let rows = app.visible_rows();
    if rows.is_empty() {
        let new_key = app.keys.label(super::keymap::ListAction::New);
        let msg = if app.rows.is_empty() {
            format!("No sessions yet — press {new_key} to create one.")
        } else {
            "No sessions match the filter.".to_string()
        };
        let p = Paragraph::new(truncate(&format!(" {msg}"), area.width as usize)).style(Style::default().fg(t.muted));
        f.render_widget(p, area);
        return;
    }
    let fit = (area.height as usize / 2).max(1);
    let visible = max_tabs.unwrap_or(fit).min(fit);
    let start = (app.selected + 1).saturating_sub(visible);
    let lines: Vec<Line> = rows
        .iter()
        .enumerate()
        .skip(start)
        .take(visible)
        .flat_map(|(i, r)| tab_lines(r, area.width as usize, i == app.selected, t, app.config.ui.spinner))
        .collect();
    f.render_widget(Paragraph::new(lines), area);
}

fn draw_preview(f: &mut Frame, app: &App, area: Rect, preview: Option<&str>, side: bool) {
    let t = &app.theme;
    let title = app.selected_row().map(|r| format!(" {} ", r.name)).unwrap_or_default();
    let borders = if side { Borders::LEFT | Borders::TOP } else { Borders::TOP };
    let block = Block::default()
        .borders(borders)
        .border_style(Style::default().fg(t.muted))
        .title(Span::styled(title, Style::default().fg(t.muted)));
    let inner = block.inner(area);
    let text = preview.unwrap_or("");
    let all: Vec<&str> = text.trim_end().lines().collect();
    let shown = &all[all.len().saturating_sub(inner.height as usize)..];
    let lines: Vec<Line> = shown.iter().map(|l| Line::from(truncate(l, inner.width as usize))).collect();
    f.render_widget(block, area);
    f.render_widget(Paragraph::new(lines).style(Style::default().fg(t.text)), inner);
}

fn status_line(app: &App) -> Option<(String, Style)> {
    let t = &app.theme;
    let ask = Style::default().fg(t.waiting).add_modifier(Modifier::BOLD);
    match &app.mode {
        Mode::Filter => Some((format!("/{}▏", app.filter), Style::default())),
        Mode::Confirm(Confirm::Delete(n)) => Some((format!("Delete {n}? This stops Claude. y/n"), ask)),
        Mode::Confirm(Confirm::Sleep(v)) if v.is_empty() => Some(("Sleep all running sessions? y/n".into(), ask)),
        Mode::Confirm(Confirm::Sleep(v)) => {
            let z = app.keys.label(crate::tui::keymap::ListAction::Sleep);
            Some((format!("Sleep {}? y/n ({z} again: all)", v.join(", ")), ask))
        }
        Mode::Rename { input, error, .. } => Some(match error {
            Some(e) => (format!("Rename to: {}▏  {e}", input.text), Style::default().fg(t.error)),
            None => (format!("Rename to: {}▏", input.text), Style::default()),
        }),
        _ => app.flash.clone().map(|m| (m, Style::default().fg(t.folder))),
    }
}

fn help_lines(app: &App) -> Vec<(String, &'static str)> {
    use super::keymap::ListAction as A;
    let k = |a| app.keys.label(a);
    let detach = crate::tui::keymap::parse_key(&app.config.tmux.detach_key).map(|s| s.label()).unwrap_or_default();
    vec![
        (format!("{}/{} ↑/↓", k(A::Down), k(A::Up)), "move"),
        ("Enter".into(), "attach (starts it if stopped)"),
        ("1–9".into(), "attach to row N"),
        (k(A::New), "new session"),
        (k(A::Rename), "rename"),
        (k(A::Delete), "delete (y to confirm)"),
        (k(A::Start), "start stopped / wake asleep"),
        (k(A::StartFresh), "start fresh (new conversation)"),
        (format!("{} / {}", k(A::Sleep), k(A::SleepAll)), "sleep selected / all (y)"),
        (format!("{0}{0}", k(A::Sleep)), "sleep all, no question"),
        (k(A::Filter), "filter by name"),
        (k(A::Settings), "settings"),
        (k(A::Help), "this help"),
        (k(A::Quit), "quit (sessions keep running)"),
        (detach, "inside a session: back to the list"),
        ("marks".into(), "cx = Codex, $ = shell"),
    ]
}

fn draw_help(f: &mut Frame, app: &App, area: Rect) {
    let mut lines = vec![Line::from(Span::styled(" keys", Style::default().add_modifier(Modifier::BOLD)))];
    for (k, d) in help_lines(app) {
        let text = format!(" {k:<8} {d}");
        lines.push(Line::from(truncate(&text, area.width as usize)));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(truncate(" press any key", area.width as usize)));
    f.render_widget(Clear, area);
    f.render_widget(Paragraph::new(lines), area);
}

pub fn draw(f: &mut Frame, app: &App, preview: Option<&str>) {
    let t = &app.theme;
    let area = f.area();
    f.render_widget(Block::default().style(Style::default().bg(t.background).fg(t.text)), area);
    if area.height < 3 || area.width < 8 {
        f.render_widget(Paragraph::new(truncate("sessions", area.width as usize)), area);
        return;
    }
    if matches!(app.mode, Mode::Help) {
        draw_help(f, app, area);
        return;
    }
    if let Mode::Settings(view) = &app.mode {
        super::settings::draw(f, area, app, view);
        return;
    }
    if let Mode::New(flow) = &app.mode {
        flow.draw(f, area, t);
        return;
    }
    let w = area.width as usize;
    let [header, body, status, footer] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(1), Constraint::Length(1), Constraint::Length(1)])
            .areas(area);

    let count = format!("{} need you ", needs_you(&app.rows));
    let title = " sessions";
    let gap = w.saturating_sub(title.len() + count.chars().count());
    let head = if gap == 0 { truncate(&format!("{title} {count}"), w) } else { format!("{title}{}{count}", " ".repeat(gap)) };
    f.render_widget(Paragraph::new(head).style(Style::default().fg(t.text).add_modifier(Modifier::BOLD)), header);

    if area.width >= app.config.ui.wide_columns {
        let [list, side] = Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(body);
        draw_list(f, app, list, None);
        draw_preview(f, app, side, preview, true);
    } else {
        let n = app.visible_rows().len();
        let tabs = list_tabs_visible(body.height, n, app.config.ui.phone_tabs);
        let list_h = if n == 0 { 1 } else { (tabs * 2) as u16 };
        let [list, below] = Layout::vertical([Constraint::Length(list_h), Constraint::Min(0)]).areas(body);
        draw_list(f, app, list, Some(tabs));
        if below.height >= 2 {
            draw_preview(f, app, below, preview, false);
        }
    }

    if let Some((text, style)) = status_line(app) {
        f.render_widget(Paragraph::new(truncate(&format!(" {text}"), w)).style(style), status);
    }
    let km = &app.keys;
    use super::keymap::ListAction as A;
    let mut keys = format!(
        " ↵ attach  {} new  {} rename  {} delete  {} help",
        km.label(A::New),
        km.label(A::Rename),
        km.label(A::Delete),
        km.label(A::Help)
    );
    let sleep = format!("  {} sleep", km.label(A::Sleep));
    if w >= keys.chars().count() + sleep.chars().count() {
        keys.push_str(&sleep);
    }
    f.render_widget(Paragraph::new(truncate(&keys, w)).style(Style::default().fg(t.muted)), footer);
}
