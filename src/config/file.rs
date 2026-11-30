//! The settings file on disk: generating it with defaults and comments.
use super::schema::{DefaultValue, SettingKind, SETTINGS};
use anyhow::{Context, Result};
use std::path::Path;

const HEADER: &str = "# sessions settings.
# Edit here or in the app (Ctrl+S in the list). A value that can't be used is reported
# and its default is used instead. Delete a line to go back to its default.
";

fn render_default(kind: SettingKind, d: DefaultValue) -> String {
    match d {
        DefaultValue::Bool(b) => b.to_string(),
        DefaultValue::Int(i) => i.to_string(),
        DefaultValue::Text(t) if kind == SettingKind::MultilineText && t.contains('\n') => format!("'''\n{t}'''"),
        DefaultValue::Text(t) => crate::agent::toml_string(t),
        DefaultValue::List(l) => {
            format!("[{}]", l.iter().map(|s| crate::agent::toml_string(s)).collect::<Vec<_>>().join(", "))
        }
    }
}

/// The full settings file with every setting at its default, each with a comment.
pub fn default_file() -> String {
    let mut out = String::from(HEADER);
    let mut section = "";
    for s in SETTINGS {
        if s.section() != section {
            section = s.section();
            out.push_str(&format!("\n[{section}]\n"));
        }
        out.push_str(&format!("# {} ({})\n", s.help, s.applies.text()));
        out.push_str(&format!("{} = {}\n", s.name(), render_default(s.kind, s.default)));
    }
    out
}

/// Write the default file if there is none. Returns whether it was created.
pub fn ensure_file(path: &Path) -> Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    crate::fsutil::write_atomic(path, default_file().as_bytes())?;
    Ok(true)
}
