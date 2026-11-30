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

use super::schema::{find, Setting};
use super::{check, Value};
use toml_edit::{DocumentMut, Item, Table};

/// A setting value as TOML. Multi-line text is written as a `'''` block when it can be.
pub fn to_toml(v: &Value) -> toml_edit::Value {
    match v {
        Value::Bool(b) => (*b).into(),
        Value::Int(i) => (*i).into(),
        Value::Text(t) => {
            let literal_ok = t.contains('\n')
                && !t.contains("'''")
                && !t.ends_with('\'')
                && !t.chars().any(|c| c.is_control() && c != '\n' && c != '\t');
            if let Some(v) = literal_ok.then(|| format!("'''\n{t}'''").parse::<toml_edit::Value>().ok()).flatten() {
                return v;
            }
            t.as_str().into()
        }
        Value::List(l) => l.iter().map(String::as_str).collect::<toml_edit::Array>().into(),
    }
}

/// Parse what the user typed for a setting. Errors are short, user-facing sentences.
pub fn value_for(setting: &Setting, input: &str) -> Result<Value, String> {
    let t = input.trim();
    let v = match setting.kind {
        SettingKind::Bool => match t {
            "true" | "yes" | "on" => Value::Bool(true),
            "false" | "no" | "off" => Value::Bool(false),
            _ => return Err("type true or false".into()),
        },
        SettingKind::Int { .. } => Value::Int(t.parse().map_err(|_| "type a whole number".to_string())?),
        SettingKind::TextList => {
            Value::List(t.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect())
        }
        SettingKind::MultilineText => Value::Text(input.to_string()),
        _ => Value::Text(t.to_string()),
    };
    check(setting, &Item::Value(to_toml(&v)))
}

fn help_comment(s: &Setting) -> String {
    format!("# {} ({})\n", s.help, s.applies.text())
}

/// Change one setting in the file, leaving everything else (comments, order, unknown keys)
/// as it is. Reads the file fresh, so edits made by hand meanwhile are kept.
pub fn set_value(path: &Path, key: &str, value: &Value) -> Result<()> {
    let setting = find(key).ok_or_else(|| anyhow::anyhow!("{key}: unknown setting"))?;
    let mut new = to_toml(value);
    check(setting, &Item::Value(new.clone())).map_err(|why| anyhow::anyhow!("{key}: {why}"))?;
    ensure_file(path)?;
    let raw = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut doc: DocumentMut = raw
        .parse()
        .map_err(|e| anyhow::anyhow!("{} has a mistake that must be fixed by hand first: {e}", path.display()))?;
    let (section, name) = (setting.section(), setting.name());
    if !doc.contains_key(section) {
        let mut t = Table::new();
        t.decor_mut().set_prefix("\n");
        doc.insert(section, Item::Table(t));
    }
    let inline = doc[section].is_inline_table();
    let table = doc[section]
        .as_table_like_mut()
        .ok_or_else(|| anyhow::anyhow!("{section} in {} is not a section", path.display()))?;
    match table.get_mut(name).and_then(Item::as_value_mut) {
        Some(old) => {
            *new.decor_mut() = old.decor().clone();
            *old = new;
        }
        None => {
            table.insert(name, Item::Value(new));
            // comments can't go inside { … } (TOML 1.0)
            if !inline && let Some(mut k) = table.key_mut(name) {
                k.leaf_decor_mut().set_prefix(help_comment(setting));
            }
        }
    }
    let out = doc.to_string();
    if out.parse::<DocumentMut>().is_err() {
        anyhow::bail!("{key}: saving would break {}; change it by hand", path.display());
    }
    crate::fsutil::write_atomic(path, out.as_bytes())
}

/// Put one setting back to its default in the file.
pub fn reset_value(path: &Path, key: &str) -> Result<()> {
    let setting = find(key).ok_or_else(|| anyhow::anyhow!("{key}: unknown setting"))?;
    set_value(path, key, &Value::from(setting.default))
}

/// Every setting as a Markdown table (for the manual).
pub fn markdown_table() -> String {
    let mut out = String::from("| Setting | Default | What it does |\n|---|---|---|\n");
    for s in SETTINGS {
        let d = match (s.kind, s.default) {
            (SettingKind::MultilineText, _) => "(text)".to_string(),
            (_, DefaultValue::Text("")) => "`\"\"`".to_string(),
            (k, d) => format!("`{}`", render_default(k, d)),
        };
        let applies = match s.applies {
            super::Applies::Now => "",
            a => a.text(),
        };
        let help = if applies.is_empty() { s.help.to_string() } else { format!("{} *({applies})*", s.help) };
        out.push_str(&format!("| `{}` | {} | {} |\n", s.key, d, help.replace('|', "\\|")));
    }
    out
}
