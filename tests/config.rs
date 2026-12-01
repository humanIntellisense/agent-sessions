use sessions::config::{default_file, ensure_file, load, Config, SETTINGS};
use std::path::Path;

fn write(dir: &Path, text: &str) -> std::path::PathBuf {
    let p = dir.join("sessions.conf");
    std::fs::write(&p, text).unwrap();
    p
}

#[test]
fn default_file_parses_to_defaults() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), &default_file());
    let l = load(&p).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    assert_eq!(l.config, Config::default());
}

#[test]
fn table_matches_struct() {
    let c = Config::default();
    assert_eq!(c.ui.phone_tabs, 5);
    assert_eq!(c.ui.wide_columns, 100);
    assert_eq!(c.sleep.handoff_timeout_secs, 300);
    assert_eq!(c.sleep.keep_handoffs, 5);
    assert_eq!(c.general.recent_folders, 20);
    assert_eq!(c.tmux.detach_key, "ctrl+q");
    assert_eq!(c.keys.settings, "ctrl+s");
    assert_eq!(c.theme.background, "#1e1e2e");
    assert!(c.claude.remote_control);
    assert!(c.sleep.handoff_prompt.contains("Write the notes to: {path}"));
    let unread = sessions::config::unread_keys();
    assert!(unread.is_empty(), "table keys Config never reads: {unread:?}");
    let mut keys: Vec<_> = SETTINGS.iter().map(|s| s.key).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), SETTINGS.len(), "duplicate keys in the table");
}

#[test]
fn missing_file_is_defaults() {
    let d = tempfile::tempdir().unwrap();
    let l = load(&d.path().join("none.conf")).unwrap();
    assert_eq!(l.config, Config::default());
    assert!(l.warnings.is_empty());
}

#[test]
fn ensure_file_creates_once() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("sub/sessions.conf");
    assert!(ensure_file(&p).unwrap());
    std::fs::write(&p, "# mine\n").unwrap();
    assert!(!ensure_file(&p).unwrap());
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "# mine\n");
}

#[test]
fn invalid_values_fall_back() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), "[ui]\nphone_tabs = \"five\"\n[theme]\nwaiting = \"#zzz\"\n[sleeep]\nx = 1\n");
    let l = load(&p).unwrap();
    assert_eq!(l.config.ui.phone_tabs, 5);
    assert_eq!(l.config.theme.waiting, Config::default().theme.waiting);
    assert_eq!(l.warnings.len(), 3, "{:?}", l.warnings);
    for k in ["ui.phone_tabs", "theme.waiting", "sleeep"] {
        assert!(l.warnings.iter().any(|w| w.contains(k)), "{k}: {:?}", l.warnings);
    }
}

#[test]
fn int_range_checked() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), "[ui]\nphone_tabs = 0\n");
    let l = load(&p).unwrap();
    assert_eq!(l.config.ui.phone_tabs, 5);
    assert_eq!(l.warnings.len(), 1);
}

#[test]
fn valid_values_are_used() {
    let d = tempfile::tempdir().unwrap();
    let p = write(
        d.path(),
        "[ui]\nphone_tabs = 3\n[claude]\nremote_control = false\nextra_args = [\"--model\", \"x\"]\n[theme]\nwaiting = \"#112233\"\n",
    );
    let l = load(&p).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    assert_eq!(l.config.ui.phone_tabs, 3);
    assert!(!l.config.claude.remote_control);
    assert_eq!(l.config.claude.extra_args, ["--model", "x"]);
    assert_eq!(l.config.theme.waiting, "#112233");
}

#[test]
fn unparsable_file_is_defaults_with_warning() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), "[ui\nphone_tabs = 3");
    let l = load(&p).unwrap();
    assert_eq!(l.config, Config::default());
    assert_eq!(l.warnings.len(), 1);
}

#[test]
fn default_file_comments_every_setting() {
    let f = default_file();
    let lines: Vec<&str> = f.lines().collect();
    for s in SETTINGS {
        let name = s.key.split_once('.').unwrap().1;
        let i = lines
            .iter()
            .position(|l| l.starts_with(&format!("{name} =")))
            .unwrap_or_else(|| panic!("{} missing", s.key));
        assert!(lines[i - 1].starts_with('#'), "{} has no comment above it", s.key);
    }
}

use sessions::config::{reset_value, set_value, value_for, Value};

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn save_keeps_comments_and_unknown_keys() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), "# mine\n[ui]\n# tabs\nphone_tabs = 5 # trailing\nfoo = 1\n");
    set_value(&p, "ui.phone_tabs", &Value::Int(3)).unwrap();
    let t = read(&p);
    for s in ["# mine", "# tabs", "# trailing", "foo = 1", "phone_tabs = 3"] {
        assert!(t.contains(s), "{s} missing in:\n{t}");
    }
}

#[test]
fn save_sees_concurrent_hand_edit() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), &default_file());
    let _loaded = load(&p).unwrap();
    let hand = read(&p).replace("wide_columns = 100", "wide_columns = 120");
    std::fs::write(&p, hand).unwrap();
    set_value(&p, "ui.phone_tabs", &Value::Int(3)).unwrap();
    let c = load(&p).unwrap().config;
    assert_eq!(c.ui.wide_columns, 120);
    assert_eq!(c.ui.phone_tabs, 3);
}

#[test]
fn save_missing_key_and_section() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), "[ui]\nphone_tabs = 4\n");
    set_value(&p, "sleep.keep_handoffs", &Value::Int(2)).unwrap();
    let t = read(&p);
    let lines: Vec<&str> = t.lines().collect();
    let i = lines.iter().position(|l| l.starts_with("keep_handoffs = 2")).expect(&t);
    assert!(lines[i - 1].starts_with('#'), "{t}");
    assert!(t.contains("[sleep]"));
    let c = load(&p).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    assert_eq!(c.config.sleep.keep_handoffs, 2);
    assert_eq!(c.config.ui.phone_tabs, 4);
}

#[test]
fn save_missing_key_in_existing_section() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), "[ui]\nphone_tabs = 4\n\n[tmux]\nmouse = true\n");
    set_value(&p, "ui.spinner", &Value::Bool(false)).unwrap();
    let c = load(&p).unwrap().config;
    assert!(!c.ui.spinner);
    assert!(c.tmux.mouse);
}

#[test]
fn save_creates_missing_file() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("sessions.conf");
    set_value(&p, "ui.phone_tabs", &Value::Int(2)).unwrap();
    let t = read(&p);
    assert!(t.contains("phone_tabs = 2"));
    assert!(t.contains("wide_columns = 100"), "full file first");
}

#[test]
fn save_rejects_invalid() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), "[ui]\nphone_tabs = 4\n");
    assert!(set_value(&p, "ui.phone_tabs", &Value::Text("x".into())).is_err());
    assert!(set_value(&p, "ui.phone_tabs", &Value::Int(0)).is_err());
    assert!(set_value(&p, "ui.nope", &Value::Int(1)).is_err());
    assert_eq!(read(&p), "[ui]\nphone_tabs = 4\n");
}

#[test]
fn save_multiline_prompt_round_trips() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), &default_file());
    let text = "line one\nline \"two\" with 'quotes'\n{path}";
    set_value(&p, "sleep.handoff_prompt", &Value::Text(text.into())).unwrap();
    assert_eq!(load(&p).unwrap().config.sleep.handoff_prompt, text);
}

#[test]
fn reset_restores_default() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), "[ui]\n# keep me\nphone_tabs = 2\n");
    reset_value(&p, "ui.phone_tabs").unwrap();
    let t = read(&p);
    assert!(t.contains("# keep me"));
    assert_eq!(load(&p).unwrap().config.ui.phone_tabs, 5);
}

#[test]
fn value_for_kinds() {
    let s = |k| sessions::config::find(k).unwrap();
    assert_eq!(value_for(s("ui.spinner"), "false"), Ok(Value::Bool(false)));
    assert!(value_for(s("ui.spinner"), "maybe").is_err());
    assert_eq!(value_for(s("ui.phone_tabs"), " 7 "), Ok(Value::Int(7)));
    assert!(value_for(s("ui.phone_tabs"), "0").is_err());
    assert!(value_for(s("ui.phone_tabs"), "x").is_err());
    assert_eq!(value_for(s("theme.text"), "#AbCdEf"), Ok(Value::Text("#AbCdEf".into())));
    assert!(value_for(s("theme.text"), "red").is_err());
    assert_eq!(value_for(s("ui.colors"), "256"), Ok(Value::Text("256".into())));
    assert!(value_for(s("ui.colors"), "16").is_err());
    assert_eq!(
        value_for(s("shell.idle_names"), "a, b ,c"),
        Ok(Value::List(vec!["a".into(), "b".into(), "c".into()]))
    );
    assert_eq!(value_for(s("claude.extra_args"), ""), Ok(Value::List(vec![])));
    assert_eq!(value_for(s("claude.program"), ""), Ok(Value::Text("".into())));
}

#[test]
fn manual_lists_every_setting() {
    let manual = include_str!("../docs/MANUAL.md");
    for s in SETTINGS {
        assert!(manual.contains(&format!("`{}`", s.key)), "{} is not in docs/MANUAL.md", s.key);
    }
}

#[test]
fn save_into_inline_table_section_stays_valid() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), "ui = { phone_tabs = 3 }\n");
    set_value(&p, "ui.spinner", &Value::Bool(false)).unwrap();
    let l = load(&p).unwrap();
    assert!(l.warnings.is_empty(), "{:?}\n{}", l.warnings, read(&p));
    assert!(!l.config.ui.spinner);
    assert_eq!(l.config.ui.phone_tabs, 3);
    assert!(!read(&p).contains('#'), "no comment inside {{ }} (invalid in TOML 1.0): {}", read(&p));
}

#[test]
fn duration_text() {
    assert_eq!(sessions::sleep::duration_text(300), "5 minutes");
    assert_eq!(sessions::sleep::duration_text(60), "1 minute");
    assert_eq!(sessions::sleep::duration_text(90), "90 seconds");
}

#[test]
fn retired_sleep_all_key_is_ignored_quietly() {
    let d = tempfile::tempdir().unwrap();
    let p = write(d.path(), "[keys]\nsleep_all = \"Z\"\n");
    let l = load(&p).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    assert!(SETTINGS.iter().all(|s| s.key != "keys.sleep_all"));
}

#[test]
fn update_key_defaults_to_u() {
    assert_eq!(Config::default().keys.update, "u");
    assert!(SETTINGS.iter().any(|s| s.key == "keys.update"));
}
