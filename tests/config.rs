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
    // every table key is read by Config, and the defaults agree with today's behaviour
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
