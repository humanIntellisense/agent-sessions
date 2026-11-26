//! New-session flow (completed in its own task).
use super::input::LineInput;
use ratatui::crossterm::event::KeyEvent;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub enum NewFlow {
    Folder { input: LineInput, highlighted: usize, recent: Vec<PathBuf>, error: Option<String> },
}

#[derive(Debug, Clone, PartialEq)]
pub enum FlowResult {
    Continue,
    Cancel,
}

impl NewFlow {
    pub fn start(recent: &[PathBuf], _cwd: &Path) -> NewFlow {
        NewFlow::Folder { input: LineInput::default(), highlighted: 0, recent: recent.to_vec(), error: None }
    }

    pub fn on_key(&mut self, _key: KeyEvent, _names: &[String]) -> FlowResult {
        FlowResult::Cancel
    }
}

impl NewFlow {
    pub fn draw(&self, f: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        f.render_widget(ratatui::widgets::Paragraph::new(" new session"), area);
    }
}
