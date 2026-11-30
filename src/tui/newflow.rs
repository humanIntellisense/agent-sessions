//! New-session flow: type → folder → name → optional first task (not for shells) → (created) attach?
use super::input::{complete_path, expand_tilde, LineInput};
use super::ui::truncate;
use crate::store::{suggest_name, validate_name, Kind, SessionRecord, Store};
use crate::view::shorten_dir;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Clear, Paragraph};
use ratatui::Frame;
use std::path::{Path, PathBuf};

/// Where the flow started, kept so Esc can walk back to the type step.
#[derive(Debug, Clone, PartialEq)]
pub struct Origin {
    pub cwd: PathBuf,
    pub codex_available: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NewFlow {
    Type { highlighted: Kind, origin: Origin, recent: Vec<PathBuf> },
    Folder {
        origin: Origin,
        kind: Kind,
        input: LineInput,
        highlighted: usize,
        recent: Vec<PathBuf>,
        error: Option<String>,
        /// Folders matching the typed path after Tab; picked one (↑/↓) is filled in by Enter.
        candidates: Vec<String>,
        picked: Option<usize>,
    },
    Name { origin: Origin, kind: Kind, dir: PathBuf, input: LineInput, error: Option<String>, recent: Vec<PathBuf> },
    Prompt { origin: Origin, kind: Kind, dir: PathBuf, name: String, input: LineInput, recent: Vec<PathBuf> },
    Created { name: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum FlowResult {
    Continue,
    Cancel,
    Create { kind: Kind, dir: PathBuf, name: String, prompt: Option<String> },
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

/// The kinds in the order the type step lists them.
const KINDS: [Kind; 3] = [Kind::Claude, Kind::Codex, Kind::Shell];

fn kind_title(k: Kind) -> &'static str {
    match k {
        Kind::Claude => "Claude Code",
        Kind::Codex => "Codex",
        Kind::Shell => "shell",
    }
}

fn kind_key(k: Kind) -> char {
    match k {
        Kind::Claude => 'c',
        Kind::Codex => 'x',
        Kind::Shell => 's',
    }
}

/// Step numbering: shells have no first-task step.
fn steps(kind: Kind) -> usize {
    if kind == Kind::Shell { 3 } else { 4 }
}

impl NewFlow {
    /// Starts at the type step, with `last_kind` highlighted (Claude if Codex is unavailable).
    pub fn start(recent: &[PathBuf], cwd: &Path, last_kind: Kind, codex_available: bool) -> NewFlow {
        let highlighted = if last_kind == Kind::Codex && !codex_available { Kind::Claude } else { last_kind };
        let origin = Origin { cwd: cwd.to_path_buf(), codex_available };
        NewFlow::Type { highlighted, origin, recent: recent.to_vec() }
    }

    fn to_folder(origin: Origin, kind: Kind, recent: Vec<PathBuf>) -> NewFlow {
        let input = if recent.is_empty() { LineInput::new(&origin.cwd.display().to_string()) } else { LineInput::default() };
        NewFlow::Folder { origin, kind, input, highlighted: 0, recent, error: None, candidates: vec![], picked: None }
    }

    fn to_name(origin: Origin, kind: Kind, dir: PathBuf, names: &[String], recent: Vec<PathBuf>) -> NewFlow {
        let suggested = suggest_name(&dir, &names_store(names));
        NewFlow::Name { origin, kind, dir, input: LineInput::new(&suggested), error: None, recent }
    }

    pub fn on_key(&mut self, key: KeyEvent, names: &[String]) -> FlowResult {
        let state = std::mem::replace(self, NewFlow::Created { name: String::new() });
        let (next, result) = match state {
            NewFlow::Type { mut highlighted, origin, recent } => {
                let usable = |k: &Kind| *k != Kind::Codex || origin.codex_available;
                let pos = KINDS.iter().position(|k| *k == highlighted).unwrap_or(0);
                match key.code {
                    KeyCode::Esc => return FlowResult::Cancel,
                    KeyCode::Up => {
                        if let Some(k) = KINDS[..pos].iter().rev().find(|k| usable(k)) {
                            highlighted = *k;
                        }
                    }
                    KeyCode::Down => {
                        if let Some(k) = KINDS[pos + 1..].iter().find(|k| usable(k)) {
                            highlighted = *k;
                        }
                    }
                    KeyCode::Char(c) => {
                        if let Some(k) = KINDS.iter().find(|k| kind_key(**k) == c && usable(k)) {
                            highlighted = *k;
                        }
                    }
                    KeyCode::Enter => {
                        *self = NewFlow::to_folder(origin, highlighted, recent);
                        return FlowResult::Continue;
                    }
                    _ => {}
                }
                (NewFlow::Type { highlighted, origin, recent }, FlowResult::Continue)
            }
            NewFlow::Folder { origin, kind, mut input, mut highlighted, recent, mut error, mut candidates, mut picked } => {
                let mut next_dir: Option<PathBuf> = None;
                match key.code {
                    KeyCode::Esc if !candidates.is_empty() => {
                        candidates.clear();
                        picked = None;
                    }
                    KeyCode::Esc => {
                        *self = NewFlow::Type { highlighted: kind, origin, recent };
                        return FlowResult::Continue;
                    }
                    // with a candidate list showing, ↑/↓ move through it
                    KeyCode::Up if !candidates.is_empty() => picked = picked.map(|p| p.saturating_sub(1)),
                    KeyCode::Down if !candidates.is_empty() => {
                        picked = Some(picked.map_or(0, |p| (p + 1).min(candidates.len() - 1)));
                    }
                    KeyCode::Up => highlighted = highlighted.saturating_sub(1),
                    KeyCode::Down => {
                        if highlighted + 1 < recent.len() {
                            highlighted += 1;
                        }
                    }
                    KeyCode::Char(c @ '1'..='9') if input.text.is_empty() && (c as usize - '1' as usize) < recent.len() => {
                        next_dir = Some(recent[c as usize - '1' as usize].clone());
                    }
                    KeyCode::Tab => {
                        let done = complete_path(&input.text, &home());
                        if let Some(text) = done.text {
                            input.set(&text);
                        }
                        candidates = done.candidates;
                        picked = None;
                        error = None;
                    }
                    KeyCode::Enter if picked.is_some() => {
                        let name = &candidates[picked.unwrap_or(0)];
                        let text = &input.text;
                        let parent = text.rfind('/').map_or("", |i| &text[..=i]);
                        input.set(&format!("{parent}{name}/"));
                        candidates.clear();
                        picked = None;
                    }
                    KeyCode::Enter => {
                        let dir = if input.text.trim().is_empty() {
                            recent.get(highlighted).cloned()
                        } else {
                            Some(expand_tilde(input.text.trim(), &home()))
                        };
                        match dir.map(|d| d.canonicalize().unwrap_or(d)) {
                            Some(d) if d.is_dir() => next_dir = Some(d),
                            Some(d) => error = Some(format!("{} is not a folder", d.display())),
                            None => error = Some("type a folder path".into()),
                        }
                    }
                    _ => {
                        input.handle_key(key);
                        error = None;
                        candidates.clear();
                        picked = None;
                    }
                }
                match next_dir {
                    Some(d) => (NewFlow::to_name(origin, kind, d, names, recent), FlowResult::Continue),
                    None => (
                        NewFlow::Folder { origin, kind, input, highlighted, recent, error, candidates, picked },
                        FlowResult::Continue,
                    ),
                }
            }
            NewFlow::Name { origin, kind, dir, mut input, recent, .. } => match key.code {
                KeyCode::Esc => {
                    let back = NewFlow::Folder {
                        origin,
                        kind,
                        input: LineInput::new(&dir.display().to_string()),
                        highlighted: 0,
                        recent,
                        error: None,
                        candidates: vec![],
                        picked: None,
                    };
                    (back, FlowResult::Continue)
                }
                KeyCode::Enter => {
                    let name = input.text.trim().to_string();
                    match validate_name(&name, &names_store(names), None) {
                        Ok(()) if kind == Kind::Shell => {
                            let result = FlowResult::Create { kind, dir, name: name.clone(), prompt: None };
                            (NewFlow::Created { name }, result)
                        }
                        Ok(()) => (NewFlow::Prompt { origin, kind, dir, name, input: LineInput::default(), recent }, FlowResult::Continue),
                        Err(e) => (NewFlow::Name { origin, kind, dir, input, error: Some(e), recent }, FlowResult::Continue),
                    }
                }
                _ => {
                    input.handle_key(key);
                    (NewFlow::Name { origin, kind, dir, input, error: None, recent }, FlowResult::Continue)
                }
            },
            NewFlow::Prompt { origin, kind, dir, name, mut input, recent } => match key.code {
                KeyCode::Esc => {
                    let back = NewFlow::Name { origin, kind, dir, input: LineInput::new(&name), error: None, recent };
                    (back, FlowResult::Continue)
                }
                KeyCode::Enter => {
                    let prompt = Some(input.text.trim().to_string()).filter(|p| !p.is_empty());
                    let result = FlowResult::Create { kind, dir, name: name.clone(), prompt };
                    (NewFlow::Created { name }, result)
                }
                _ => {
                    input.handle_key(key);
                    (NewFlow::Prompt { origin, kind, dir, name, input, recent }, FlowResult::Continue)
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

    pub fn draw(&self, f: &mut Frame, area: Rect, theme: &crate::tui::ui::Theme) {
        let w = area.width as usize;
        let bold = Style::default().add_modifier(Modifier::BOLD);
        let hint = Style::default().fg(theme.muted);
        let err = Style::default().fg(theme.error);
        let t = |s: &str| truncate(s, w);
        let mut lines: Vec<Line> = Vec::new();
        match self {
            NewFlow::Type { highlighted, origin, .. } => {
                lines.push(Line::styled(t(" new session · type (1/4)"), bold));
                for k in KINDS {
                    let mark = if k == *highlighted { "›" } else { " " };
                    if k == Kind::Codex && !origin.codex_available {
                        lines.push(Line::styled(t(&format!(" {mark} {}  Codex (codex not found)", kind_key(k))), hint));
                    } else {
                        let style = if k == *highlighted { bold } else { Style::default() };
                        lines.push(Line::styled(t(&format!(" {mark} {}  {}", kind_key(k), kind_title(k))), style));
                    }
                }
                lines.push(Line::from(""));
                lines.push(Line::styled(t(" ↑/↓ or c/x/s · Enter next · Esc cancel"), hint));
            }
            NewFlow::Folder { kind, input, highlighted, recent, error, candidates, picked, .. } => {
                lines.push(Line::styled(t(&format!(" new session · {} folder (2/{})", kind.label(), steps(*kind))), bold));
                lines.push(Line::from(t(&format!(" path: {}", input.display()))));
                if let Some(e) = error {
                    lines.push(Line::styled(t(&format!(" {e}")), err));
                }
                let home = home();
                if !candidates.is_empty() {
                    // keep the list short on a phone: a window around the picked one
                    const SHOWN: usize = 8;
                    let first = picked.map_or(0, |p| p.saturating_sub(SHOWN - 1));
                    for (i, c) in candidates.iter().enumerate().skip(first).take(SHOWN) {
                        let style = if Some(i) == *picked {
                            Style::default().add_modifier(Modifier::REVERSED)
                        } else {
                            Style::default()
                        };
                        lines.push(Line::styled(t(&format!("  {c}/")), style));
                    }
                    let more = candidates.len().saturating_sub(first + SHOWN);
                    if more > 0 {
                        lines.push(Line::styled(t(&format!("  … {more} more, type to narrow")), hint));
                    }
                    lines.push(Line::from(""));
                    lines.push(Line::styled(t(" ↑/↓ pick · Enter fill in · Tab completes"), hint));
                    lines.push(Line::styled(t(" Esc hide list"), hint));
                    f.render_widget(Clear, area);
                    f.render_widget(Paragraph::new(lines), area);
                    return;
                }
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
                lines.push(Line::styled(t(" Enter next · Esc back"), hint));
            }
            NewFlow::Name { origin: _, kind, dir, input, error, .. } => {
                lines.push(Line::styled(t(&format!(" new session · name (3/{})", steps(*kind))), bold));
                lines.push(Line::from(t(&format!(" folder: {}", shorten_dir(dir, &home())))));
                lines.push(Line::from(t(&format!(" name: {}", input.display()))));
                if let Some(e) = error {
                    lines.push(Line::styled(t(&format!(" {e}")), err));
                }
                lines.push(Line::from(""));
                let next = if *kind == Kind::Shell { "create" } else { "next" };
                lines.push(Line::styled(t(&format!(" Enter {next} · Esc back")), hint));
            }
            NewFlow::Prompt { name, input, .. } => {
                lines.push(Line::styled(t(" new session · first task (4/4)"), bold));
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
