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

/// What Tab does in a folder path.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Completion {
    /// New input text, when completion moves it forward.
    pub text: Option<String>,
    /// Matching folder names, when more than one matches (shown as a list to pick from).
    pub candidates: Vec<String>,
}

/// Complete a folder path, ignoring case: a unique match → "…/Name/" (in the folder's own
/// spelling); several → their longest common prefix, plus the list of them. Hidden folders only
/// when the typed part starts with '.'. Tab right after a '/' lists every folder there.
pub fn complete_path(input: &str, home: &Path) -> Completion {
    let expanded = expand_tilde(input, home).display().to_string();
    let (parent, prefix) = match expanded.rfind('/') {
        Some(i) => (&expanded[..=i], &expanded[i + 1..]),
        None => ("./", expanded.as_str()),
    };
    let wanted = prefix.to_lowercase();
    let Ok(entries) = std::fs::read_dir(parent) else { return Completion::default() };
    let mut matches: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_lowercase().starts_with(&wanted) && (prefix.starts_with('.') || !n.starts_with('.')))
        .collect();
    matches.sort_by_key(|n| (n.to_lowercase(), n.clone()));
    let base = if expanded.contains('/') { parent } else { "" };
    match matches.as_slice() {
        [] => Completion::default(),
        [one] => Completion { text: Some(format!("{base}{one}/")), candidates: vec![] },
        many => {
            // longest prefix (in characters) the matches share, ignoring case
            let first: Vec<char> = many[0].chars().collect();
            let shared = |i: usize| {
                many.iter().all(|m| m.chars().nth(i).is_some_and(|c| c.to_lowercase().eq(first[i].to_lowercase())))
            };
            let lcp_len = (0..first.len()).take_while(|&i| shared(i)).count();
            let text = (lcp_len > prefix.chars().count())
                .then(|| format!("{base}{}", first[..lcp_len].iter().collect::<String>()));
            Completion { text, candidates: matches }
        }
    }
}
