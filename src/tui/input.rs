//! Single-line text input (completed in the new-session flow task).
use ratatui::crossterm::event::KeyEvent;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LineInput {
    pub text: String,
    pub cursor: usize,
}

impl LineInput {
    pub fn new(text: &str) -> LineInput {
        LineInput { text: text.to_string(), cursor: text.chars().count() }
    }

    pub fn handle_key(&mut self, _key: KeyEvent) -> bool {
        false
    }
}
