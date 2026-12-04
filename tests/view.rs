use chrono::{DateTime, Duration, Utc};
use sessions::paths::Paths;
use sessions::status::{read_status, write_status, State, Status};
use sessions::store::{Kind, SessionRecord, SleepInfo, Store};
use sessions::view::{build_rows, effective_state, format_age, needs_you, shell_state, shorten_dir};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn idle() -> Vec<String> {
    sessions::config::Config::default().shell.idle_names
}

fn rec(name: &str) -> SessionRecord {
    SessionRecord {
        id: format!("id-{name}"),
        name: name.into(),
        dir: PathBuf::from("/home/u/infra"),
        kind: Default::default(),
        agent_session_id: "c".into(),
        created_at: Utc::now() - Duration::hours(5),
        last_restore_error: None,
        sleep: None,
        pending_rename: None,
        started: true,
    }
}

fn st(state: State, ago_s: i64) -> Status {
    Status { state, message: None, updated_at: Utc::now() - Duration::seconds(ago_s), interrupted: false, transcript_path: None }
}

fn sleep_info(ok: bool) -> SleepInfo {
    SleepInfo { slept_at: Utc::now(), handoff_path: "/x.md".into(), was_working: false, handoff_ok: ok }
}

struct Fx {
    store: Store,
    statuses: HashMap<String, Status>,
    running: HashMap<String, DateTime<Utc>>,
    cmds: HashMap<String, String>,
}

impl Fx {
    fn new() -> Self {
        Fx { store: Store::default(), statuses: HashMap::new(), running: HashMap::new(), cmds: HashMap::new() }
    }
    fn add(&mut self, r: SessionRecord, s: Option<Status>, running: bool) {
        if let Some(s) = s {
            self.statuses.insert(r.id.clone(), s);
        }
        if running {
            self.running.insert(r.name.clone(), Utc::now() - Duration::days(30));
        }
        self.store.sessions.push(r);
    }
    fn rows(&self) -> Vec<sessions::view::Row> {
        build_rows(&self.store, &self.statuses, &self.running, &self.cmds, "/usr/bin/zsh", &idle(), Utc::now(), Path::new("/home/u"))
    }

    fn touch(&mut self, name: &str, ago_s: i64) {
        self.running.insert(name.into(), Utc::now() - Duration::seconds(ago_s));
    }
    fn names(&self) -> Vec<String> {
        self.rows().into_iter().map(|r| r.name).collect()
    }
}

#[test]
fn in_progress_first_then_other_running_then_stopped() {
    let mut f = Fx::new();
    f.add(rec("stopped"), None, false);
    f.add(rec("done"), Some(st(State::Done, 1)), true);
    f.add(rec("working"), Some(st(State::Working, 100)), true);
    f.add(rec("waiting"), Some(st(State::Waiting, 2)), true);
    assert_eq!(f.names(), ["working", "done", "waiting", "stopped"]);
}

#[test]
fn most_recently_used_first_within_a_group() {
    let mut f = Fx::new();
    f.add(rec("old"), Some(st(State::Done, 50)), true);
    f.add(rec("new"), Some(st(State::Done, 3000)), true);
    f.touch("new", 5);
    f.add(rec("a"), Some(st(State::Working, 10)), true);
    f.add(rec("b"), Some(st(State::Working, 20)), true);
    f.touch("b", 1);
    assert_eq!(f.names(), ["b", "a", "new", "old"]);
}

#[test]
fn stopped_sessions_by_last_activity() {
    let mut f = Fx::new();
    f.add(rec("long-ago"), Some(st(State::Stopped, 9000)), false);
    f.add(rec("recent"), Some(st(State::Stopped, 60)), false);
    let mut slept = rec("slept");
    slept.sleep = Some(sleep_info(true));
    f.add(slept, None, false);
    assert_eq!(f.names(), ["slept", "recent", "long-ago"]);
}

#[test]
fn busy_shell_counts_as_in_progress() {
    let mut f = Fx::new();
    f.add(kinded("sh", Kind::Shell), None, true);
    f.cmds.insert("sh".into(), "npm".into());
    f.add(rec("agent"), Some(st(State::Waiting, 1)), true);
    assert_eq!(f.names(), ["sh", "agent"]);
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
    assert_eq!(pane_blocker(pane, Kind::Claude).as_deref(), Some("Claude asks whether you trust this folder — attach to answer"));
    assert_eq!(pane_blocker("❯ hello\n● hi", Kind::Claude), None);
}

fn line(kind: &str, usage: &str) -> String {
    format!(r#"{{"type":"{kind}","message":{{"role":"x","usage":{usage}}}}}"#)
}

#[test]
fn context_tokens_from_tail() {
    use sessions::view::context_tokens;
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("t.jsonl");
    let body = [
        line("assistant", r#"{"input_tokens":1,"output_tokens":2}"#),
        line("user", r#"{"input_tokens":999999}"#),
        line(
            "assistant",
            r#"{"input_tokens":4,"cache_creation_input_tokens":1428,"cache_read_input_tokens":33972,"output_tokens":2703}"#,
        ),
        r#"{"type":"assistant","isSidechain":true,"message":{"usage":{"input_tokens":5}}}"#.to_string(),
        r#"{"type":"assist"#.to_string(),
    ]
    .join("\n");
    let filler = format!("{}\n", "x".repeat(400_000));
    std::fs::write(&p, format!("{filler}{body}")).unwrap();
    assert_eq!(context_tokens(&p), Some(4 + 1428 + 33972 + 2703));
}

#[test]
fn context_tokens_missing_or_garbage_is_none() {
    use sessions::view::context_tokens;
    let d = tempfile::tempdir().unwrap();
    assert_eq!(context_tokens(&d.path().join("nope.jsonl")), None);
    let p = d.path().join("g.jsonl");
    std::fs::write(&p, "garbage\n{\"type\":\"user\"}\n").unwrap();
    assert_eq!(context_tokens(&p), None);
}

#[test]
fn format_tokens_buckets() {
    use sessions::view::format_tokens;
    assert_eq!(format_tokens(Some(999)), "999");
    assert_eq!(format_tokens(Some(48_213)), "48k");
    assert_eq!(format_tokens(Some(1_234_567)), "1.2M");
    assert_eq!(format_tokens(None), "–");
}

#[test]
fn old_status_without_transcript_loads() {
    let t = tempfile::tempdir().unwrap();
    let p = Paths::from_xdg(&t.path().join("c"), &t.path().join("s"));
    std::fs::create_dir_all(p.status_dir()).unwrap();
    std::fs::write(p.status_file("x"), r#"{"state":"done","updated_at":"2026-11-26T11:11:04Z"}"#).unwrap();
    let s = read_status(&p, "x").unwrap();
    assert_eq!(s.state, State::Done);
    assert!(s.transcript_path.is_none());
}

#[test]
fn rows_carry_tokens() {
    let d = tempfile::tempdir().unwrap();
    let tp = d.path().join("t.jsonl");
    std::fs::write(&tp, line("assistant", r#"{"input_tokens":48213}"#)).unwrap();
    let mut f = Fx::new();
    let mut s = st(State::Done, 1);
    s.transcript_path = Some(tp);
    f.add(rec("a"), Some(s), true);
    assert_eq!(f.rows()[0].tokens, Some(48213));
}

#[test]
fn context_tokens_skips_synthetic_zero_entries() {
    use sessions::view::context_tokens;
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("t.jsonl");
    let body = [
        line("assistant", r#"{"input_tokens":5000,"output_tokens":10}"#),
        r#"{"type":"assistant","message":{"model":"<synthetic>","usage":{"input_tokens":0,"output_tokens":0}}}"#.to_string(),
    ]
    .join("\n");
    std::fs::write(&p, body).unwrap();
    assert_eq!(context_tokens(&p), Some(5010));
}

#[test]
fn context_tokens_reads_only_when_the_file_changes() {
    use sessions::view::context_tokens;
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("t.jsonl");
    std::fs::write(&p, line("assistant", r#"{"input_tokens":11111}"#)).unwrap();
    let mtime = std::fs::metadata(&p).unwrap().modified().unwrap();
    assert_eq!(context_tokens(&p), Some(11111));

    std::fs::write(&p, line("assistant", r#"{"input_tokens":22222}"#)).unwrap();
    std::fs::File::options().write(true).open(&p).unwrap().set_modified(mtime).unwrap();
    assert_eq!(context_tokens(&p), Some(11111));

    let mut body = std::fs::read_to_string(&p).unwrap();
    body.push('\n');
    body.push_str(&line("assistant", r#"{"input_tokens":33333}"#));
    std::fs::write(&p, body).unwrap();
    assert_eq!(context_tokens(&p), Some(33333));

    std::fs::remove_file(&p).unwrap();
    assert_eq!(context_tokens(&p), None);
}

fn kinded(name: &str, kind: Kind) -> SessionRecord {
    SessionRecord { kind, ..rec(name) }
}

#[test]
fn shell_state_cases() {
    assert_eq!(shell_state(&idle(), "/usr/bin/zsh", "zsh"), (State::Done, None));
    assert_eq!(shell_state(&idle(), "/usr/bin/zsh", "-zsh"), (State::Done, None));
    assert_eq!(shell_state(&idle(), "/bin/bash", "npm"), (State::Working, Some("npm".to_string())));
}

#[test]
fn shell_rows_from_pane_command() {
    let mut f = Fx::new();
    f.add(kinded("idle", Kind::Shell), None, true);
    f.add(kinded("busy", Kind::Shell), None, true);
    f.add(kinded("off", Kind::Shell), None, false);
    f.cmds.insert("idle".into(), "zsh".into());
    f.cmds.insert("busy".into(), "npm".into());
    let rows = f.rows();
    let get = |n: &str| rows.iter().find(|r| r.name == n).unwrap().clone();
    assert_eq!(get("idle").state, State::Done);
    assert_eq!(get("idle").label(), "idle");
    assert_eq!(get("busy").state, State::Working);
    assert_eq!(get("busy").message.as_deref(), Some("npm"));
    assert_eq!(get("off").state, State::Stopped);
    assert_eq!(get("idle").kind, Kind::Shell);
    assert_eq!(needs_you(&rows), 0, "shells never need you");
}

#[test]
fn shell_row_has_no_tokens_or_interrupted() {
    let mut f = Fx::new();
    let s = Status { interrupted: true, transcript_path: Some("/nope.jsonl".into()), ..st(State::Waiting, 1) };
    f.add(kinded("sh", Kind::Shell), Some(s), true);
    f.cmds.insert("sh".into(), "zsh".into());
    let r = &f.rows()[0];
    assert!(r.tags.is_empty(), "{:?}", r.tags);
    assert_eq!(r.tokens, None);
    assert_eq!(r.state, State::Done);
}

#[test]
fn idle_shell_sorts_by_use_with_other_idle_sessions() {
    let mut f = Fx::new();
    f.add(kinded("sh", Kind::Shell), None, true);
    f.cmds.insert("sh".into(), "zsh".into());
    f.add(rec("agent"), Some(st(State::Done, 500)), true);
    assert_eq!(f.names(), ["agent", "sh"]);
    f.touch("sh", 1);
    assert_eq!(f.names(), ["sh", "agent"]);
}

#[test]
fn codex_row_has_no_tokens() {
    let t = tempfile::tempdir().unwrap();
    let tr = t.path().join("rollout.jsonl");
    std::fs::write(&tr, line("assistant", r#"{"input_tokens":5,"output_tokens":5}"#)).unwrap();
    assert_eq!(sessions::view::context_tokens(&tr), Some(10), "fixture is readable");
    let mut f = Fx::new();
    let s = Status { transcript_path: Some(tr), ..st(State::Done, 1) };
    f.add(kinded("cx", Kind::Codex), Some(s), true);
    assert_eq!(f.rows()[0].tokens, None);
}

#[test]
fn codex_pane_blocker() {
    use sessions::view::pane_blocker;
    let pane = "  Trust this folder? Codex can read, edit, and run files here\n› 1. Trust and continue";
    assert!(pane_blocker(pane, Kind::Codex).unwrap().contains("Codex"));
    assert_eq!(pane_blocker(pane, Kind::Shell), None);
}

#[test]
fn codex_without_status_is_ready_not_working() {
    let r = kinded("cx", Kind::Codex);
    assert_eq!(effective_state(&r, None, true), State::Done);
    assert_eq!(effective_state(&rec("cl"), None, true), State::Working);
}

#[test]
fn codex_login_screen_blocks() {
    use sessions::view::pane_blocker;
    let pane = "  Welcome to Codex, OpenAI's command-line coding agent\n> 1. Sign in with ChatGPT";
    let msg = pane_blocker(pane, Kind::Codex).unwrap();
    assert!(msg.contains("sign in"), "{msg}");
}

#[test]
fn idle_names_configurable() {
    let names = vec!["xonsh".to_string()];
    assert_eq!(shell_state(&names, "/bin/zsh", "xonsh"), (State::Done, None));
    assert_eq!(shell_state(&names, "/bin/zsh", "bash").0, State::Working);
    assert_eq!(shell_state(&names, "/bin/zsh", "zsh").0, State::Done, "the login shell is always idle");
}
