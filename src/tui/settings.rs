//! The settings screen (opened with `keys.settings`, Ctrl+S by default).

/// State of the settings screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingsView {}

use super::app::App;
use ratatui::layout::Rect;
use ratatui::widgets::Paragraph;
use ratatui::Frame;

pub fn draw(f: &mut Frame, area: Rect, _app: &App, _view: &SettingsView) {
    f.render_widget(Paragraph::new(" settings   Esc back"), area);
}
