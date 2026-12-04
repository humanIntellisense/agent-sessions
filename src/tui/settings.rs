use super::app::App;
use super::input::LineInput;
use super::ui::truncate;
use crate::config::{self, Config, Setting, SettingKind, Value, SETTINGS};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Padding, Paragraph, Wrap};
use ratatui::Frame;

#[derive(Debug, Clone, PartialEq)]
pub enum SettingsResult {
    Continue,
    Close,
    Save { key: String, value: Value },
    Reset { key: String },
    EditExternal { key: String },
}

#[derive(Debug, Clone, Default, PartialEq)]
enum Sub {
    #[default]
    Browse,
    Filter,
    Edit { input: LineInput },
    Capture,
    ConfirmReset,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingsView {
    section: usize,
    row: usize,
    filter: String,
    sub: Sub,
    error: Option<String>,
}

pub fn sections() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for s in SETTINGS {
        if !v.contains(&s.section()) {
            v.push(s.section());
        }
    }
    v
}

pub fn value_text(v: &Value) -> String {
    match v {
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Text(t) => t.clone(),
        Value::List(l) => l.join(", "),
    }
}

fn shown_value(s: &Setting, v: &Value) -> String {
    match (s.kind, v) {
        (SettingKind::MultilineText, Value::Text(t)) => {
            format!("{}…", t.lines().next().unwrap_or("").chars().take(12).collect::<String>())
        }
        (SettingKind::Path, Value::Text(t)) if t.is_empty() => "(automatic)".into(),
        (SettingKind::TextList, Value::List(l)) if l.is_empty() => "(none)".into(),
        (SettingKind::Key, Value::Text(t)) if t.is_empty() => "(none)".into(),
        (SettingKind::Key, Value::Text(t)) => super::keymap::parse_key(t).map(|k| k.label()).unwrap_or_else(|_| t.clone()),
        _ => value_text(v),
    }
}

fn key_name(key: &KeyEvent) -> Option<String> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    Some(match key.code {
        KeyCode::Char(c) if ctrl => format!("ctrl+{}", c.to_ascii_lowercase()),
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "enter".into(),
        KeyCode::Tab => "tab".into(),
        KeyCode::Up => "up".into(),
        KeyCode::Down => "down".into(),
        _ => return None,
    })
}

fn check_key_clash(config: &Config, key: &str, value: &str) -> Result<(), String> {
    if !key.starts_with("keys.") {
        return Ok(());
    }
    let mut keys = config.keys.clone();
    let slot = match key {
        "keys.new" => &mut keys.new,
        "keys.rename" => &mut keys.rename,
        "keys.delete" => &mut keys.delete,
        "keys.start" => &mut keys.start,
        "keys.start_fresh" => &mut keys.start_fresh,
        "keys.sleep" => &mut keys.sleep,
        "keys.update" => &mut keys.update,
        "keys.filter" => &mut keys.filter,
        "keys.help" => &mut keys.help,
        "keys.settings" => &mut keys.settings,
        "keys.quit" => &mut keys.quit,
        "keys.down" => &mut keys.down,
        _ => &mut keys.up,
    };
    *slot = value.to_string();
    let (_, warnings) = super::keymap::validate_keys(&keys);
    match warnings.into_iter().next() {
        Some(w) if w.contains("twice") => {
            Err(format!("{value} is used twice — pick another key"))
        }
        Some(w) => Err(w),
        None => Ok(()),
    }
}

const MIN_WIDTH: u16 = 44;
const MIN_HEIGHT: u16 = 14;

pub fn overlay(area: Rect) -> Rect {
    let w = (area.width * 3 / 5).max(MIN_WIDTH.min(area.width));
    let h = (area.height * 3 / 5).max(MIN_HEIGHT.min(area.height));
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

impl SettingsView {
    pub fn browsing(&self) -> bool {
        self.sub == Sub::Browse
    }

    pub fn visible(&self) -> Vec<&'static Setting> {
        let f = self.filter.to_ascii_lowercase();
        if f.is_empty() {
            let sec = sections()[self.section.min(sections().len() - 1)];
            SETTINGS.iter().filter(|s| s.section() == sec).collect()
        } else {
            SETTINGS.iter().filter(|s| s.key.contains(&f)).collect()
        }
    }

    pub fn selected(&self) -> Option<&'static Setting> {
        self.visible().get(self.row).copied()
    }

    fn clamp(&mut self) {
        let n = self.visible().len();
        self.row = self.row.min(n.saturating_sub(1));
    }

    pub fn on_key(&mut self, key: KeyEvent, config: &Config) -> SettingsResult {
        use SettingsResult::*;
        match std::mem::take(&mut self.sub) {
            Sub::Filter => {
                match key.code {
                    KeyCode::Esc => self.filter.clear(),
                    KeyCode::Enter => {}
                    KeyCode::Backspace => {
                        self.filter.pop();
                        self.sub = Sub::Filter;
                    }
                    KeyCode::Char(c) => {
                        self.filter.push(c);
                        self.row = 0;
                        self.sub = Sub::Filter;
                    }
                    _ => self.sub = Sub::Filter,
                }
                self.clamp();
                Continue
            }
            Sub::ConfirmReset => match (key.code, self.selected()) {
                (KeyCode::Char('y'), Some(s)) => Reset { key: s.key.to_string() },
                _ => Continue,
            },
            Sub::Capture => {
                let Some(s) = self.selected() else { return Continue };
                if key.code == KeyCode::Esc {
                    self.error = None;
                    return Continue;
                }
                let Some(name) = key_name(&key) else {
                    self.sub = Sub::Capture;
                    return Continue;
                };
                match config::value_for(s, &name).and_then(|v| check_key_clash(config, s.key, &name).map(|_| v)) {
                    Ok(v) => {
                        self.error = None;
                        Save { key: s.key.to_string(), value: v }
                    }
                    Err(e) => {
                        self.error = Some(e);
                        self.sub = Sub::Capture;
                        Continue
                    }
                }
            }
            Sub::Edit { mut input } => {
                let Some(s) = self.selected() else { return Continue };
                match key.code {
                    KeyCode::Esc => {
                        self.error = None;
                        Continue
                    }
                    KeyCode::Enter if config.value(s.key).is_some_and(|v| value_text(&v) == input.text) => {
                        self.error = None;
                        Continue
                    }
                    KeyCode::Enter => match config::value_for(s, &input.text) {
                        Ok(v) => {
                            self.error = None;
                            Save { key: s.key.to_string(), value: v }
                        }
                        Err(e) => {
                            self.error = Some(e);
                            self.sub = Sub::Edit { input };
                            Continue
                        }
                    },
                    _ => {
                        input.handle_key(key);
                        self.error = None;
                        self.sub = Sub::Edit { input };
                        Continue
                    }
                }
            }
            Sub::Browse => self.on_browse_key(key, config),
        }
    }

    fn on_browse_key(&mut self, key: KeyEvent, config: &Config) -> SettingsResult {
        use SettingsResult::*;
        let n = sections().len();
        self.error = None;
        match key.code {
            KeyCode::Esc if !self.filter.is_empty() => {
                self.filter.clear();
                self.row = 0;
            }
            KeyCode::Esc => return Close,
            KeyCode::Char('q') if !key.modifiers.contains(KeyModifiers::CONTROL) => return Close,
            KeyCode::Down | KeyCode::Char('j') => {
                if self.row + 1 < self.visible().len() {
                    self.row += 1;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => self.row = self.row.saturating_sub(1),
            KeyCode::Right | KeyCode::Tab | KeyCode::Char('l') if self.filter.is_empty() => {
                self.section = (self.section + 1) % n;
                self.row = 0;
            }
            KeyCode::Left | KeyCode::BackTab | KeyCode::Char('h') if self.filter.is_empty() => {
                self.section = (self.section + n - 1) % n;
                self.row = 0;
            }
            KeyCode::Char('/') => self.sub = Sub::Filter,
            KeyCode::Char('d') if self.selected().is_some() => self.sub = Sub::ConfirmReset,
            KeyCode::Enter => {
                let Some(s) = self.selected() else { return Continue };
                let current = config.value(s.key).unwrap_or_else(|| Value::from(s.default));
                match (s.kind, &current) {
                    (SettingKind::Bool, Value::Bool(b)) => return Save { key: s.key.to_string(), value: Value::Bool(!b) },
                    (SettingKind::Choice(choices), Value::Text(t)) => {
                        let i = choices.iter().position(|c| c == t).map_or(0, |i| (i + 1) % choices.len());
                        return Save { key: s.key.to_string(), value: Value::Text(choices[i].to_string()) };
                    }
                    (SettingKind::Key, _) => self.sub = Sub::Capture,
                    (SettingKind::MultilineText, _) => return EditExternal { key: s.key.to_string() },
                    _ => self.sub = Sub::Edit { input: LineInput::new(&value_text(&current)) },
                }
            }
            _ => {}
        }
        Continue
    }
}

fn swatch(v: &Value) -> Option<Color> {
    let Value::Text(t) = v else { return None };
    config::parse_color(t).map(|(r, g, b)| Color::Rgb(r, g, b))
}

pub fn draw(f: &mut Frame, outer: Rect, app: &App, view: &SettingsView) {
    let t = &app.theme;
    f.render_widget(Clear, outer);
    let frame = Block::bordered()
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(t.folder))
        .style(Style::default().bg(t.background).fg(t.text))
        .title_top(Line::from(" settings ").style(Style::default().fg(t.text).add_modifier(Modifier::BOLD)))
        .title_top(Line::from(" Esc ✕ ").right_aligned())
        .title_bottom(Line::from(" ↵ edit  d default ").right_aligned().style(Style::default().fg(t.muted)));
    let area = frame.inner(outer);
    f.render_widget(frame, outer);
    let w = area.width as usize;
    let [tabs, body, status] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(1), Constraint::Length(1)]).areas(area);

    let secs = sections();
    let tab_line = if view.filter.is_empty() && view.sub != Sub::Filter {
        format!(" ‹ {} ›  {}/{}", secs[view.section.min(secs.len() - 1)], view.section + 1, secs.len())
    } else {
        format!(" /{}{}", view.filter, if view.sub == Sub::Filter { "▏" } else { "" })
    };
    f.render_widget(Paragraph::new(truncate(&tab_line, w)).style(Style::default().fg(t.folder)), tabs);

    let wide = area.width >= app.config.ui.wide_columns;
    let help_lines = |width: usize| -> u16 {
        let width = width.saturating_sub(2).max(1);
        view.selected().map_or(0, |s| {
            let default = shown_value(s, &Value::from(s.default));
            let a = s.help.chars().count().div_ceil(width);
            let b = format!("Default {default} · {}", s.applies.text()).chars().count().div_ceil(width);
            (a + b) as u16
        })
    };
    let (list_area, help_area) = if wide {
        let [l, r] = Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(body);
        (l, r)
    } else {
        let help_h = (help_lines(w) + 2).min(body.height / 2);
        let [l, r] = Layout::vertical([Constraint::Min(1), Constraint::Length(help_h)]).areas(body);
        (l, r)
    };

    let items = view.visible();
    let lw = list_area.width as usize;
    let h = list_area.height as usize;
    let first = view.row.saturating_sub(h.saturating_sub(1));
    let defaults = Config::default();
    let mut lines = Vec::new();
    if items.is_empty() {
        lines.push(Line::from(Span::styled(" no setting matches", Style::default().fg(t.muted))));
    }
    for (i, s) in items.iter().enumerate().skip(first).take(h) {
        let selected = i == view.row;
        let bg = if selected { t.selected } else { t.background };
        let v = app.config.value(s.key).unwrap_or_else(|| Value::from(s.default));
        let changed = defaults.value(s.key) != Some(v.clone());
        let name = if view.filter.is_empty() { s.name().to_string() } else { s.key.to_string() };
        let sw = swatch(&v).filter(|_| s.kind == SettingKind::Color);
        let sw_w = if sw.is_some() { 3 } else { 0 };
        let val = truncate(&shown_value(s, &v), lw.saturating_sub(name.chars().count() + 4 + sw_w).max(6));
        let right = val.chars().count() + sw_w;
        let mark = if changed { "•" } else { " " };
        let name = truncate(&name, lw.saturating_sub(right + 4).max(1));
        let pad = lw.saturating_sub(2 + name.chars().count() + right + 1);
        let mut spans = vec![
            Span::styled(if selected { super::ui::SELECTED_BAR } else { " " }, Style::default().fg(t.folder)),
            Span::styled(mark, Style::default().fg(t.waiting)),
            Span::styled(name, Style::default().fg(t.text)),
            Span::raw(" ".repeat(pad)),
        ];
        if let Some(c) = sw {
            spans.push(Span::styled("██ ", Style::default().fg(c)));
        }
        spans.push(Span::styled(val, Style::default().fg(t.name)));
        lines.push(Line::from(spans).style(Style::default().bg(bg)));
    }
    f.render_widget(Paragraph::new(lines), list_area);

    if let Some(s) = view.selected() {
        let default = shown_value(s, &Value::from(s.default));
        let help = vec![
            Line::from(Span::styled(s.help, Style::default().fg(t.text))),
            Line::from(Span::styled(format!("Default {default} · {}", s.applies.text()), Style::default().fg(t.muted))),
        ];
        let mut block = Block::default().padding(Padding::horizontal(1));
        if !wide {
            block = block.borders(ratatui::widgets::Borders::TOP).border_style(Style::default().fg(t.muted));
        }
        f.render_widget(Paragraph::new(help).block(block).wrap(Wrap { trim: true }), help_area);
    }

    let sel_name = view.selected().map(|s| s.name()).unwrap_or("");
    let (text, style) = match (&view.sub, &view.error) {
        (_, Some(e)) if !matches!(view.sub, Sub::Edit { .. }) => (e.clone(), Style::default().fg(t.error)),
        (Sub::Edit { input }, Some(e)) => (format!("{}▏  {e}", input.text), Style::default().fg(t.error)),
        (Sub::Edit { input }, None) => (format!("{}▏", input.text), Style::default().fg(t.text)),
        (Sub::Capture, _) => ("press the new key (Esc cancels)".into(), Style::default().fg(t.waiting)),
        (Sub::ConfirmReset, _) => (format!("Reset {sel_name} to its default? y/n"), Style::default().fg(t.waiting)),
        _ => (app.flash.clone().unwrap_or_default(), Style::default().fg(t.folder)),
    };
    f.render_widget(Paragraph::new(truncate(&format!(" {text}"), w)).style(style), status);
}
