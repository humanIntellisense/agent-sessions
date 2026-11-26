//! Rendering. Works from ~20 columns (phone) up; a preview pane appears from 100 columns.
use super::app::{App, Confirm, Mode};
use crate::status::State;
use crate::view::{glyph, needs_you, Row};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use ratatui::Frame;

pub const WIDE: u16 = 100;

/// Cut `s` to at most `w` characters, ending in "…" when shortened.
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

fn state_style(s: State) -> Style {
    match s {
        State::Waiting => Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        State::Done => Style::default().fg(Color::Green),
        State::Working => Style::default().fg(Color::Cyan),
        State::Stopped | State::Asleep => Style::default().fg(Color::DarkGray),
    }
}

fn row_lines(row: &Row, width: usize, selected: bool) -> Vec<Line<'static>> {
    let age = row.age.clone();
    // " ⚠ " + name + "  " + dir + pad + " " + age
    let avail = width.saturating_sub(3 + age.chars().count() + 1);
    let name = truncate(&row.name, avail);
    let dir_space = avail.saturating_sub(name.chars().count() + 2);
    let dir = if dir_space >= 3 { truncate(&row.dir_short, dir_space) } else { String::new() };
    let used = 3 + name.chars().count() + if dir.is_empty() { 0 } else { 2 + dir.chars().count() };
    let pad = width.saturating_sub(used + age.chars().count()).max(1);
    let mut first = vec![
        Span::raw(" "),
        Span::styled(glyph(row.state).to_string(), state_style(row.state)),
        Span::raw(" "),
        Span::styled(name, Style::default().add_modifier(Modifier::BOLD)),
    ];
    if !dir.is_empty() {
        first.push(Span::raw("  "));
        first.push(Span::styled(dir, Style::default().fg(Color::Gray)));
    }
    first.push(Span::raw(" ".repeat(pad)));
    first.push(Span::styled(age, Style::default().fg(Color::Gray)));
    let mut line = Line::from(first);
    if selected {
        line = line.style(Style::default().add_modifier(Modifier::REVERSED));
    }
    let mut lines = vec![line];

    let mut detail: Vec<String> = row.tags.clone();
    if let Some(m) = &row.message {
        detail.push(format!("\"{m}\""));
    } else if let Some(e) = &row.restore_error {
        detail.push(e.clone());
    }
    if !detail.is_empty() {
        let text = truncate(&detail.join(" · "), width.saturating_sub(3));
        let style = if row.restore_error.is_some() && row.message.is_none() {
            Style::default().fg(Color::Red)
        } else {
            Style::default().fg(Color::Gray)
        };
        lines.push(Line::from(vec![Span::raw("   "), Span::styled(text, style)]));
    }
    lines
}

fn draw_list(f: &mut Frame, app: &App, area: Rect) {
    let rows = app.visible_rows();
    if rows.is_empty() {
        let msg = if app.rows.is_empty() { "No sessions yet — press n to create one." } else { "No sessions match the filter." };
        f.render_widget(Paragraph::new(truncate(msg, area.width as usize)), area);
        return;
    }
    let per_row: Vec<Vec<Line>> =
        rows.iter().enumerate().map(|(i, r)| row_lines(r, area.width as usize, i == app.selected)).collect();
    // scroll so the selected row is fully visible
    let height = area.height as usize;
    let mut start = 0;
    while start < app.selected && per_row[start..=app.selected].iter().map(Vec::len).sum::<usize>() > height {
        start += 1;
    }
    let lines: Vec<Line> = per_row[start..].iter().flatten().cloned().collect();
    f.render_widget(Paragraph::new(lines), area);
}

fn draw_preview(f: &mut Frame, app: &App, area: Rect, preview: Option<&str>) {
    let title = app.selected_row().map(|r| format!(" {} ", r.name)).unwrap_or_default();
    let block = Block::default().borders(Borders::LEFT | Borders::TOP).title(title);
    let inner = block.inner(area);
    let text = preview.unwrap_or("");
    let all: Vec<&str> = text.trim_end().lines().collect();
    let shown = &all[all.len().saturating_sub(inner.height as usize)..];
    let lines: Vec<Line> = shown.iter().map(|l| Line::from(truncate(l, inner.width as usize))).collect();
    f.render_widget(block, area);
    f.render_widget(Paragraph::new(lines), inner);
}

fn status_line(app: &App) -> Option<(String, Style)> {
    let ask = Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD);
    match &app.mode {
        Mode::Filter => Some((format!("/{}▏", app.filter), Style::default())),
        Mode::Confirm(Confirm::Delete(n)) => Some((format!("Delete {n}? This stops Claude. y/n"), ask)),
        Mode::Confirm(Confirm::Sleep(v)) if v.is_empty() => Some(("Sleep all running sessions? y/n".into(), ask)),
        Mode::Confirm(Confirm::Sleep(v)) => Some((format!("Sleep {}? y/n", v.join(", ")), ask)),
        Mode::Rename { input, error, .. } => Some(match error {
            Some(e) => (format!("Rename to: {}▏  {e}", input.text), Style::default().fg(Color::Red)),
            None => (format!("Rename to: {}▏", input.text), Style::default()),
        }),
        _ => app.flash.clone().map(|m| (m, Style::default().fg(Color::Magenta))),
    }
}

const HELP: &[(&str, &str)] = &[
    ("j/k ↑/↓", "move"),
    ("Enter", "attach (starts it if stopped)"),
    ("1–9", "attach to row N"),
    ("n", "new session"),
    ("r", "rename"),
    ("d", "delete (y to confirm)"),
    ("s", "start stopped / wake asleep"),
    ("S", "start fresh (new conversation)"),
    ("z / Z", "sleep selected / all (y)"),
    ("/", "filter by name"),
    ("?", "this help"),
    ("q", "quit (sessions keep running)"),
    ("Ctrl+Q", "inside a session: back to the list"),
];

fn draw_help(f: &mut Frame, area: Rect) {
    let mut lines = vec![Line::from(Span::styled(" keys", Style::default().add_modifier(Modifier::BOLD)))];
    for (k, d) in HELP {
        let text = format!(" {k:<8} {d}");
        lines.push(Line::from(truncate(&text, area.width as usize)));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(truncate(" press any key", area.width as usize)));
    f.render_widget(Clear, area);
    f.render_widget(Paragraph::new(lines), area);
}

pub fn draw(f: &mut Frame, app: &App, preview: Option<&str>) {
    let area = f.area();
    if area.height < 3 || area.width < 8 {
        f.render_widget(Paragraph::new(truncate("sessions", area.width as usize)), area);
        return;
    }
    if matches!(app.mode, Mode::Help) {
        draw_help(f, area);
        return;
    }
    if let Mode::New(flow) = &app.mode {
        flow.draw(f, area);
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
    f.render_widget(Paragraph::new(head).style(Style::default().add_modifier(Modifier::BOLD)), header);

    if area.width >= WIDE {
        let [list, side] = Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(body);
        draw_list(f, app, list);
        draw_preview(f, app, side, preview);
    } else {
        draw_list(f, app, body);
    }

    if let Some((text, style)) = status_line(app) {
        f.render_widget(Paragraph::new(truncate(&format!(" {text}"), w)).style(style), status);
    }
    let mut keys = String::from(" ↵ attach  n new  r rename  d delete  ? help");
    if w >= keys.chars().count() + 9 {
        keys.push_str("  z sleep");
    }
    f.render_widget(Paragraph::new(truncate(&keys, w)).style(Style::default().fg(Color::Gray)), footer);
}
