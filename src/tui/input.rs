//! Single-line text input and folder path completion.
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LineInput {
    pub text: String,
    /// Cursor position in characters.
    pub cursor: usize,
}

impl LineInput {
    pub fn new(text: &str) -> LineInput {
        LineInput { text: text.to_string(), cursor: text.chars().count() }
    }

    pub fn set(&mut self, text: &str) {
        *self = LineInput::new(text);
    }

    fn byte_at(&self, char_idx: usize) -> usize {
        self.text.char_indices().nth(char_idx).map(|(b, _)| b).unwrap_or(self.text.len())
    }

    /// Returns true if the key edited or moved within the input.
    pub fn handle_key(&mut self, key: KeyEvent) -> bool {
        if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            return false;
        }
        let len = self.text.chars().count();
        match key.code {
            KeyCode::Char(c) => {
                let b = self.byte_at(self.cursor);
                self.text.insert(b, c);
                self.cursor += 1;
            }
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                let b = self.byte_at(self.cursor);
                self.text.remove(b);
            }
            KeyCode::Delete if self.cursor < len => {
                let b = self.byte_at(self.cursor);
                self.text.remove(b);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(len),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = len,
            KeyCode::Backspace | KeyCode::Delete => {}
            _ => return false,
        }
        true
    }

    /// Text with a cursor bar inserted, for display.
    pub fn display(&self) -> String {
        let b = self.byte_at(self.cursor);
        format!("{}▏{}", &self.text[..b], &self.text[b..])
    }
}

/// Expand a leading `~` to `home`.
pub fn expand_tilde(input: &str, home: &Path) -> PathBuf {
    if input == "~" {
        home.to_path_buf()
    } else if let Some(rest) = input.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(input)
    }
}

/// Complete a folder path: unique match → "…/name/", several → their longest common prefix.
/// Hidden folders only when the typed part starts with '.'. None when nothing would change.
pub fn complete_path(input: &str, home: &Path) -> Option<String> {
    let expanded = expand_tilde(input, home).display().to_string();
    let (parent, prefix) = match expanded.rfind('/') {
        Some(i) => (&expanded[..=i], &expanded[i + 1..]),
        None => ("./", expanded.as_str()),
    };
    let mut matches: Vec<String> = std::fs::read_dir(parent)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(prefix) && (prefix.starts_with('.') || !n.starts_with('.')))
        .collect();
    matches.sort();
    let base = if expanded.contains('/') { parent } else { "" };
    match matches.as_slice() {
        [] => None,
        [one] => Some(format!("{base}{one}/")),
        many => {
            let first = &many[0];
            let lcp_len = first
                .char_indices()
                .map(|(i, c)| i + c.len_utf8())
                .take_while(|&end| many.iter().all(|m| m.starts_with(&first[..end])))
                .last()
                .unwrap_or(0);
            let lcp = &first[..lcp_len];
            (lcp.len() > prefix.len()).then(|| format!("{base}{lcp}"))
        }
    }
}
