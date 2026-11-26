use chrono::{Duration, Utc};
use sessions::paths::Paths;
use sessions::status::{read_status, write_status, State, Status};
use sessions::store::{SessionRecord, SleepInfo, Store};
use sessions::view::{build_rows, effective_state, format_age, needs_you, shorten_dir};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn rec(name: &str) -> SessionRecord {
    SessionRecord {
        id: format!("id-{name}"),
        name: name.into(),
        dir: PathBuf::from("/home/u/infra"),
        claude_session_id: "c".into(),
        created_at: Utc::now() - Duration::hours(5),
        last_restore_error: None,
        sleep: None,
        pending_rename: None,
        started: true,
    }
}

fn st(state: State, ago_s: i64) -> Status {
    Status { state, message: None, updated_at: Utc::now() - Duration::seconds(ago_s), interrupted: false }
}

fn sleep_info(ok: bool) -> SleepInfo {
    SleepInfo { slept_at: Utc::now(), handoff_path: "/x.md".into(), was_working: false, handoff_ok: ok }
}

struct Fx {
    store: Store,
    statuses: HashMap<String, Status>,
    running: HashSet<String>,
}

impl Fx {
    fn new() -> Self {
        Fx { store: Store::default(), statuses: HashMap::new(), running: HashSet::new() }
    }
    fn add(&mut self, r: SessionRecord, s: Option<Status>, running: bool) {
        if let Some(s) = s {
            self.statuses.insert(r.id.clone(), s);
        }
        if running {
            self.running.insert(r.name.clone());
        }
        self.store.sessions.push(r);
    }
    fn rows(&self) -> Vec<sessions::view::Row> {
        build_rows(&self.store, &self.statuses, &self.running, Utc::now(), Path::new("/home/u"))
    }
}

#[test]
fn sort_order_waiting_done_working_stopped() {
    let mut f = Fx::new();
    f.add(rec("stopped"), None, false);
    f.add(rec("working"), Some(st(State::Working, 1)), true);
    f.add(rec("done"), Some(st(State::Done, 1)), true);
    f.add(rec("waiting"), Some(st(State::Waiting, 1)), true);
    let names: Vec<_> = f.rows().into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["waiting", "done", "working", "stopped"]);
}

#[test]
fn within_group_most_recent_first() {
    let mut f = Fx::new();
    f.add(rec("old"), Some(st(State::Done, 600)), true);
    f.add(rec("new"), Some(st(State::Done, 5)), true);
    let names: Vec<_> = f.rows().into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["new", "old"]);
}

#[test]
fn not_running_means_stopped_or_asleep() {
    let r = rec("a");
    assert_eq!(effective_state(&r, Some(&st(State::Working, 1)), false), State::Stopped);
    let mut r2 = rec("b");
    r2.sleep = Some(sleep_info(true));
    assert_eq!(effective_state(&r2, Some(&st(State::Asleep, 1)), false), State::Asleep);
    assert_eq!(effective_state(&r, None, true), State::Working);
    assert_eq!(effective_state(&r, Some(&st(State::Waiting, 1)), true), State::Waiting);
}

#[test]
fn needs_you_counts_waiting_and_done() {
    let mut f = Fx::new();
    f.add(rec("w"), Some(st(State::Waiting, 1)), true);
    f.add(rec("d"), Some(st(State::Done, 1)), true);
    f.add(rec("k"), Some(st(State::Working, 1)), true);
    assert_eq!(needs_you(&f.rows()), 2);
}

#[test]
fn tags() {
    let mut f = Fx::new();
    let mut s = st(State::Done, 1);
    s.interrupted = true;
    f.add(rec("int"), Some(s), true);
    let mut a = rec("ok");
    a.sleep = Some(sleep_info(true));
    f.add(a, None, false);
    let mut b = rec("nok");
    b.sleep = Some(sleep_info(false));
    f.add(b, None, false);
    let rows = f.rows();
    let tags = |n: &str| rows.iter().find(|r| r.name == n).unwrap().tags.clone();
    assert!(tags("int").contains(&"interrupted".to_string()));
    assert_eq!(tags("ok"), vec!["hand-off".to_string()]);
    assert_eq!(tags("nok"), vec!["no hand-off".to_string()]);
}

#[test]
fn waiting_row_carries_message() {
    let mut f = Fx::new();
    let mut s = st(State::Waiting, 1);
    s.message = Some("Allow bash?".into());
    f.add(rec("w"), Some(s), true);
    let mut r = rec("e");
    r.last_restore_error = Some("folder gone".into());
    f.add(r, None, false);
    let rows = f.rows();
    assert_eq!(rows[0].message.as_deref(), Some("Allow bash?"));
    assert_eq!(rows[1].restore_error.as_deref(), Some("folder gone"));
}

#[test]
fn shorten_dir_uses_tilde() {
    let home = Path::new("/home/u");
    assert_eq!(shorten_dir(Path::new("/home/u/infra"), home), "~/infra");
    assert_eq!(shorten_dir(Path::new("/home/u"), home), "~");
    assert_eq!(shorten_dir(Path::new("/etc"), home), "/etc");
    assert_eq!(shorten_dir(Path::new("/home/user2"), home), "/home/user2");
}

#[test]
fn format_age_buckets() {
    assert_eq!(format_age(Duration::seconds(30)), "now");
    assert_eq!(format_age(Duration::minutes(2)), "2m");
    assert_eq!(format_age(Duration::hours(3)), "3h");
    assert_eq!(format_age(Duration::days(2)), "2d");
}

#[test]
fn status_roundtrip_and_corrupt_is_none() {
    let t = tempfile::tempdir().unwrap();
    let p = Paths::from_xdg(&t.path().join("c"), &t.path().join("s"));
    assert!(read_status(&p, "x").is_none());
    let s = st(State::Waiting, 0);
    write_status(&p, "x", &s).unwrap();
    assert_eq!(read_status(&p, "x").unwrap(), s);
    std::fs::write(p.status_file("x"), "{broken").unwrap();
    assert!(read_status(&p, "x").is_none());
}

#[test]
fn trust_prompt_detection() {
    use sessions::view::pane_blocker;
    let pane = " Quick safety check: Is this a project you created or one you trust? (Like your\n own code...)\n ❯ No, exit\n   Yes, I trust this folder\n";
    assert_eq!(pane_blocker(pane).as_deref(), Some("Claude asks whether you trust this folder — attach to answer"));
    assert_eq!(pane_blocker("❯ hello\n● hi"), None);
}
