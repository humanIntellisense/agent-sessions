use chrono::Utc;
use sessions::paths::Paths;
use sessions::store::{suggest_name, validate_name, Kind, SessionRecord, Store};
use std::path::{Path, PathBuf};

fn paths(root: &Path) -> Paths {
    Paths::from_xdg(&root.join("config"), &root.join("state"))
}

fn rec(name: &str) -> SessionRecord {
    SessionRecord {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.to_string(),
        dir: PathBuf::from("/tmp"),
        kind: Default::default(),
        agent_session_id: uuid::Uuid::new_v4().to_string(),
        created_at: Utc::now(),
        last_restore_error: None,
        sleep: None,
        pending_rename: None,
        started: true,
    }
}

#[test]
fn load_missing_file_is_empty() {
    let t = tempfile::tempdir().unwrap();
    let s = Store::load(&paths(t.path())).unwrap();
    assert!(s.sessions.is_empty());
    assert!(s.recent_dirs.is_empty());
}

#[test]
fn update_roundtrips_record() {
    let t = tempfile::tempdir().unwrap();
    let p = paths(t.path());
    let r = rec("demo");
    let r2 = r.clone();
    Store::update(&p, |s| {
        s.sessions.push(r2);
        Ok(())
    })
    .unwrap();
    let s = Store::load(&p).unwrap();
    assert_eq!(s.sessions, vec![r]);
    assert_eq!(s.find("demo").unwrap().name, "demo");
}

#[test]
fn concurrent_updates_lose_nothing() {
    let t = tempfile::tempdir().unwrap();
    let p = paths(t.path());
    std::thread::scope(|sc| {
        for th in 0..8 {
            let p = p.clone();
            sc.spawn(move || {
                for i in 0..25 {
                    Store::update(&p, |s| {
                        s.sessions.push(rec(&format!("t{th}-{i}")));
                        Ok(())
                    })
                    .unwrap();
                }
            });
        }
    });
    let raw = std::fs::read_to_string(p.sessions_file()).unwrap();
    let _: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(Store::load(&p).unwrap().sessions.len(), 200);
}

#[test]
fn validate_name_rules() {
    let mut s = Store::default();
    for ok in ["server-admin", "a_b-c1"] {
        assert!(validate_name(ok, &s, None).is_ok(), "{ok}");
    }
    // no dots: tmux before 3.5 silently renames "a.b" to "a_b"
    for bad in ["", "has space", "x/y", "ä", "a:b", "example.com"] {
        assert!(validate_name(bad, &s, None).is_err(), "{bad}");
    }
    let r = rec("taken");
    let id = r.id.clone();
    s.sessions.push(r);
    assert!(validate_name("taken", &s, None).is_err());
    assert!(validate_name("taken", &s, Some(&id)).is_ok());
}

#[test]
fn suggest_name_sanitises_and_uniquifies() {
    let mut s = Store::default();
    assert_eq!(suggest_name(Path::new("/home/u/My Project"), &s), "My-Project");
    s.sessions.push(rec("My-Project"));
    assert_eq!(suggest_name(Path::new("/home/u/My Project"), &s), "My-Project-2");
    assert_eq!(suggest_name(Path::new("/"), &s), "session");
    assert_eq!(suggest_name(Path::new("/srv/example.com"), &s), "example-com");
}

#[test]
fn push_recent_dir_dedupes_and_caps() {
    let mut s = Store::default();
    s.push_recent_dir(Path::new("/a"), 20);
    s.push_recent_dir(Path::new("/b"), 20);
    s.push_recent_dir(Path::new("/a"), 20);
    assert_eq!(s.recent_dirs, vec![PathBuf::from("/a"), PathBuf::from("/b")]);
    for i in 0..25 {
        s.push_recent_dir(Path::new(&format!("/d{i}")), 20);
    }
    assert_eq!(s.recent_dirs.len(), 20);
    assert_eq!(s.recent_dirs[0], PathBuf::from("/d24"));
}

#[test]
fn from_xdg_appends_sessions() {
    let p = Paths::from_xdg(Path::new("/x/config"), Path::new("/x/state"));
    assert!(p.config_dir.ends_with("config/sessions"));
    assert!(p.state_dir.ends_with("state/sessions"));
    assert!(p.status_file("abc").ends_with("state/sessions/status/abc.json"));
    assert!(p.handoff_dir("abc").ends_with("state/sessions/handoffs/abc"));
}

#[test]
fn loads_024_file_as_claude() {
    let raw = r#"{"sessions":[{"id":"i1","name":"web","dir":"/tmp","claude_session_id":"abc",
        "created_at":"2026-11-26T10:00:00Z"}],"recent_dirs":[]}"#;
    let s: Store = serde_json::from_str(raw).unwrap();
    let r = &s.sessions[0];
    assert_eq!(r.kind, Kind::Claude);
    assert_eq!(r.agent_session_id, "abc");
    assert!(r.started);
    assert_eq!(s.last_kind, Kind::Claude);
}

#[test]
fn kind_roundtrips_lowercase() {
    let mut r = rec("cx");
    r.kind = Kind::Codex;
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.contains(r#""kind":"codex""#), "{json}");
    assert!(json.contains(r#""agent_session_id""#), "{json}");
    let back: SessionRecord = serde_json::from_str(&json).unwrap();
    assert_eq!(back, r);
}

#[test]
fn markers() {
    assert_eq!(Kind::Claude.marker(), "");
    assert_eq!(Kind::Codex.marker(), "cx");
    assert_eq!(Kind::Shell.marker(), "$");
    assert_eq!(Kind::Shell.label(), "shell");
}

#[test]
fn recent_folders_cap_setting() {
    let mut s = Store::default();
    for i in 0..5 {
        s.push_recent_dir(Path::new(&format!("/d{i}")), 2);
    }
    assert_eq!(s.recent_dirs, vec![PathBuf::from("/d4"), PathBuf::from("/d3")]);
}
