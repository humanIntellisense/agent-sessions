//! New-session flow: folder → name → optional first task → (created) attach?
use super::input::{complete_path, expand_tilde, LineInput};
use super::ui::truncate;
use crate::store::{suggest_name, validate_name, SessionRecord, Store};
use crate::view::shorten_dir;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Clear, Paragraph};
use ratatui::Frame;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub enum NewFlow {
    Folder { input: LineInput, highlighted: usize, recent: Vec<PathBuf>, error: Option<String> },
    Name { dir: PathBuf, input: LineInput, error: Option<String>, recent: Vec<PathBuf> },
    Prompt { dir: PathBuf, name: String, input: LineInput, recent: Vec<PathBuf> },
    Created { name: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum FlowResult {
    Continue,
    Cancel,
    Create { dir: PathBuf, name: String, prompt: Option<String> },
    Attach(String),
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// A store holding just these names, for name validation and suggestion.
pub(crate) fn names_store(names: &[String]) -> Store {
    Store {
        sessions: names
            .iter()
            .map(|n| SessionRecord {
                id: n.clone(),
                name: n.clone(),
                dir: PathBuf::new(),
                kind: Default::default(),
                agent_session_id: String::new(),
                created_at: chrono::Utc::now(),
                last_restore_error: None,
                sleep: None,
                pending_rename: None,
                started: true,
            })
            .collect(),
        ..Default::default()
    }
}

impl NewFlow {
    pub fn start(recent: &[PathBuf], cwd: &Path) -> NewFlow {
        let input = if recent.is_empty() { LineInput::new(&cwd.display().to_string()) } else { LineInput::default() };
        NewFlow::Folder { input, highlighted: 0, recent: recent.to_vec(), error: None }
    }

    fn to_name(dir: PathBuf, names: &[String], recent: Vec<PathBuf>) -> NewFlow {
        let suggested = suggest_name(&dir, &names_store(names));
        NewFlow::Name { dir, input: LineInput::new(&suggested), error: None, recent }
    }

    pub fn on_key(&mut self, key: KeyEvent, names: &[String]) -> FlowResult {
        let state = std::mem::replace(self, NewFlow::Created { name: String::new() });
        let (next, result) = match state {
            NewFlow::Folder { mut input, mut highlighted, recent, mut error } => match key.code {
                KeyCode::Esc => return FlowResult::Cancel,
                KeyCode::Up => {
                    highlighted = highlighted.saturating_sub(1);
                    (NewFlow::Folder { input, highlighted, recent, error }, FlowResult::Continue)
                }
                KeyCode::Down => {
                    if highlighted + 1 < recent.len() {
                        highlighted += 1;
                    }
                    (NewFlow::Folder { input, highlighted, recent, error }, FlowResult::Continue)
                }
                KeyCode::Char(c @ '1'..='9') if input.text.is_empty() && (c as usize - '1' as usize) < recent.len() => {
                    let dir = recent[c as usize - '1' as usize].clone();
                    (NewFlow::to_name(dir, names, recent), FlowResult::Continue)
                }
                KeyCode::Tab => {
                    if let Some(done) = complete_path(&input.text, &home()) {
                        input.set(&done);
                    }
                    (NewFlow::Folder { input, highlighted, recent, error: None }, FlowResult::Continue)
                }
                KeyCode::Enter => {
                    let dir = if input.text.trim().is_empty() {
                        recent.get(highlighted).cloned()
                    } else {
                        Some(expand_tilde(input.text.trim(), &home()))
                    };
                    match dir.map(|d| d.canonicalize().unwrap_or(d)) {
                        Some(d) if d.is_dir() => (NewFlow::to_name(d, names, recent), FlowResult::Continue),
                        Some(d) => {
                            error = Some(format!("{} is not a folder", d.display()));
                            (NewFlow::Folder { input, highlighted, recent, error }, FlowResult::Continue)
                        }
                        None => {
                            error = Some("type a folder path".into());
                            (NewFlow::Folder { input, highlighted, recent, error }, FlowResult::Continue)
                        }
                    }
                }
                _ => {
                    input.handle_key(key);
                    (NewFlow::Folder { input, highlighted, recent, error: None }, FlowResult::Continue)
                }
            },
            NewFlow::Name { dir, mut input, recent, .. } => match key.code {
                KeyCode::Esc => {
                    let back = NewFlow::Folder {
                        input: LineInput::new(&dir.display().to_string()),
                        highlighted: 0,
                        recent,
                        error: None,
                    };
                    (back, FlowResult::Continue)
                }
                KeyCode::Enter => {
                    let name = input.text.trim().to_string();
                    match validate_name(&name, &names_store(names), None) {
                        Ok(()) => (NewFlow::Prompt { dir, name, input: LineInput::default(), recent }, FlowResult::Continue),
                        Err(e) => (NewFlow::Name { dir, input, error: Some(e), recent }, FlowResult::Continue),
                    }
                }
                _ => {
                    input.handle_key(key);
                    (NewFlow::Name { dir, input, error: None, recent }, FlowResult::Continue)
                }
            },
            NewFlow::Prompt { dir, name, mut input, recent } => match key.code {
                KeyCode::Esc => {
                    let back = NewFlow::Name { dir, input: LineInput::new(&name), error: None, recent };
                    (back, FlowResult::Continue)
                }
                KeyCode::Enter => {
                    let prompt = Some(input.text.trim().to_string()).filter(|p| !p.is_empty());
                    let result = FlowResult::Create { dir, name: name.clone(), prompt };
                    (NewFlow::Created { name }, result)
                }
                _ => {
                    input.handle_key(key);
                    (NewFlow::Prompt { dir, name, input, recent }, FlowResult::Continue)
                }
            },
            NewFlow::Created { name } => match key.code {
                KeyCode::Enter => return FlowResult::Attach(name),
                KeyCode::Esc | KeyCode::Char('q') => return FlowResult::Cancel,
                _ => (NewFlow::Created { name }, FlowResult::Continue),
            },
        };
        *self = next;
        result
    }

    pub fn draw(&self, f: &mut Frame, area: Rect) {
        let w = area.width as usize;
        let bold = Style::default().add_modifier(Modifier::BOLD);
        let hint = Style::default().fg(Color::Gray);
        let err = Style::default().fg(Color::Red);
        let t = |s: &str| truncate(s, w);
        let mut lines: Vec<Line> = Vec::new();
        match self {
            NewFlow::Folder { input, highlighted, recent, error } => {
                lines.push(Line::styled(t(" new session · folder (1/3)"), bold));
                lines.push(Line::from(t(&format!(" path: {}", input.display()))));
                if let Some(e) = error {
                    lines.push(Line::styled(t(&format!(" {e}")), err));
                }
                let home = home();
                for (i, d) in recent.iter().enumerate().take(9) {
                    let l = t(&format!("  {} {}", i + 1, shorten_dir(d, &home)));
                    let style = if i == *highlighted && input.text.is_empty() {
                        Style::default().add_modifier(Modifier::REVERSED)
                    } else {
                        Style::default()
                    };
                    lines.push(Line::styled(l, style));
                }
                lines.push(Line::from(""));
                lines.push(Line::styled(t(" ↑/↓ or 1–9 pick · type a path, Tab completes"), hint));
                lines.push(Line::styled(t(" Enter next · Esc cancel"), hint));
            }
            NewFlow::Name { dir, input, error, .. } => {
                lines.push(Line::styled(t(" new session · name (2/3)"), bold));
                lines.push(Line::from(t(&format!(" folder: {}", shorten_dir(dir, &home())))));
                lines.push(Line::from(t(&format!(" name: {}", input.display()))));
                if let Some(e) = error {
                    lines.push(Line::styled(t(&format!(" {e}")), err));
                }
                lines.push(Line::from(""));
                lines.push(Line::styled(t(" Enter next · Esc back"), hint));
            }
            NewFlow::Prompt { name, input, .. } => {
                lines.push(Line::styled(t(" new session · first task (3/3)"), bold));
                lines.push(Line::from(t(&format!(" {name}: optional, empty = none"))));
                lines.push(Line::from(t(&format!(" > {}", input.display()))));
                lines.push(Line::from(""));
                lines.push(Line::styled(t(" Enter create · Esc back"), hint));
            }
            NewFlow::Created { name } => {
                lines.push(Line::styled(t(&format!(" ✓ {name} started")), bold));
                lines.push(Line::from(""));
                lines.push(Line::styled(t(" Enter attach · Esc back to list"), hint));
            }
        }
        f.render_widget(Clear, area);
        f.render_widget(Paragraph::new(lines), area);
    }
}
