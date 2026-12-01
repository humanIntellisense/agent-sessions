mod common;
use chrono::Utc;
use common::TestEnv;
use sessions::hook::{handle, Agent, HookEvent};
use sessions::status::{read_status, write_status, State, Status};
use sessions::store::{SessionRecord, SleepInfo, Store};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn seed(t: &TestEnv) -> SessionRecord {
    let r = SessionRecord {
        id: "sid".into(),
        name: "demo".into(),
        dir: t.root.path().to_path_buf(),
        kind: Default::default(),
        agent_session_id: "old".into(),
        created_at: Utc::now(),
        last_restore_error: None,
        sleep: Some(SleepInfo { slept_at: Utc::now(), handoff_path: "/h.md".into(), was_working: true, handoff_ok: true }),
        pending_rename: None,
        started: true,
    };
    let r2 = r.clone();
    Store::update(&t.paths, |s| {
        s.sessions.push(r2);
        Ok(())
    })
    .unwrap();
    r
}

fn fire(t: &TestEnv, ev: HookEvent, stdin: &str) {
    handle(&t.paths, &t.tmux, ev, Agent::Claude, Some("sid"), stdin, Utc::now()).unwrap();
}

fn fire_cx(t: &TestEnv, ev: HookEvent, stdin: &str) {
    handle(&t.paths, &t.tmux, ev, Agent::Codex, Some("sid"), stdin, Utc::now()).unwrap();
}

fn state(t: &TestEnv) -> Status {
    read_status(&t.paths, "sid").unwrap()
}

#[test]
fn session_start_updates_claude_id_and_clears_sleep() {
    let t = TestEnv::new();
    seed(&t);
    fire(&t, HookEvent::SessionStart, r#"{"session_id":"new-id","source":"clear"}"#);
    let s = Store::load(&t.paths).unwrap();
    let r = s.by_id("sid").unwrap();
    assert_eq!(r.agent_session_id, "new-id");
    assert!(r.sleep.is_none());
    assert_eq!(state(&t).state, State::Done);
}

#[test]
fn session_start_keeps_interrupted() {
    let t = TestEnv::new();
    seed(&t);
    write_status(&t.paths, "sid", &Status { interrupted: true, ..Status::new(State::Stopped) }).unwrap();
    fire(&t, HookEvent::SessionStart, r#"{"session_id":"x"}"#);
    assert!(state(&t).interrupted);
    fire(&t, HookEvent::PreToolUse, "{}");
    assert!(state(&t).interrupted);
}

#[test]
fn prompt_submit_clears_interrupted_sets_working() {
    let t = TestEnv::new();
    seed(&t);
    write_status(&t.paths, "sid", &Status { interrupted: true, ..Status::new(State::Done) }).unwrap();
    fire(&t, HookEvent::UserPromptSubmit, r#"{"prompt":"hi"}"#);
    let s = state(&t);
    assert_eq!(s.state, State::Working);
    assert!(!s.interrupted);
}

#[test]
fn notification_permission_sets_waiting_with_message() {
    let t = TestEnv::new();
    seed(&t);
    fire(
        &t,
        HookEvent::Notification,
        r#"{"notification_type":"permission_prompt","message":"Claude needs your permission to use Bash"}"#,
    );
    let s = state(&t);
    assert_eq!(s.state, State::Waiting);
    assert_eq!(s.message.as_deref(), Some("Claude needs your permission to use Bash"));
    fire(&t, HookEvent::PostToolUse, "{}");
    let s = state(&t);
    assert_eq!(s.state, State::Working);
    assert!(s.message.is_none());
}

#[test]
fn notification_idle_is_ignored() {
    let t = TestEnv::new();
    seed(&t);
    fire(&t, HookEvent::Stop, "{}");
    fire(&t, HookEvent::Notification, r#"{"notification_type":"idle_prompt","message":"Claude is waiting for your input"}"#);
    assert_eq!(state(&t).state, State::Done);
    fire(&t, HookEvent::Notification, r#"{"message":"Claude is waiting for your input"}"#);
    assert_eq!(state(&t).state, State::Done);
}

#[test]
fn stop_sets_done() {
    let t = TestEnv::new();
    seed(&t);
    fire(&t, HookEvent::UserPromptSubmit, "{}");
    fire(&t, HookEvent::Stop, "{}");
    assert_eq!(state(&t).state, State::Done);
}

#[test]
fn session_end_keeps_last_state() {
    let t = TestEnv::new();
    seed(&t);
    fire(&t, HookEvent::UserPromptSubmit, "{}");
    let before = state(&t);
    fire(&t, HookEvent::SessionEnd, r#"{"reason":"other"}"#);
    assert_eq!(state(&t), before);
}

#[test]
fn stop_applies_pending_rename() {
    let t = TestEnv::new();
    seed(&t);
    Store::update(&t.paths, |s| {
        s.by_id_mut("sid").unwrap().pending_rename = Some("demo".into());
        Ok(())
    })
    .unwrap();
    t.tmux.new_session("demo", t.root.path(), &[], &["cat".to_string()]).unwrap();
    fire(&t, HookEvent::Stop, "{}");
    assert!(Store::load(&t.paths).unwrap().by_id("sid").unwrap().pending_rename.is_none());
    assert!(TestEnv::wait_until(Duration::from_secs(3), || t
        .tmux
        .capture_pane("demo")
        .unwrap_or_default()
        .contains("/rename demo")));
}

fn run_bin(t: &TestEnv, args: &[&str], id: Option<&str>, stdin: &str) -> (i32, Duration) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_sessions"));
    c.args(args).envs(t.env.iter().cloned()).env_remove("SESSIONS_ID");
    if let Some(id) = id {
        c.env("SESSIONS_ID", id);
    }
    let start = Instant::now();
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    if let Err(e) = child.stdin.take().unwrap().write_all(stdin.as_bytes()) {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
    }
    let code = child.wait().unwrap().code().unwrap_or(-1);
    (code, start.elapsed())
}

#[test]
fn garbage_and_unknown_ids_are_noops() {
    let t = TestEnv::new();
    let (code, _) = run_bin(&t, &["hook", "SessionStart"], Some("sid"), "not json");
    assert_eq!(code, 0);
    assert!(!t.paths.sessions_file().exists());

    seed(&t);
    let before = std::fs::read(t.paths.sessions_file()).unwrap();
    for id in [None, Some("unknown")] {
        let (code, took) = run_bin(&t, &["hook", "SessionStart"], id, r#"{"session_id":"zzz"}"#);
        assert_eq!(code, 0);
        assert!(took < Duration::from_secs(1));
        assert_eq!(std::fs::read(t.paths.sessions_file()).unwrap(), before);
    }
    let (code, _) = run_bin(&t, &["hook", "SessionStart"], Some("sid"), "not json");
    assert_eq!(code, 0);
    assert_eq!(std::fs::read(t.paths.sessions_file()).unwrap(), before);
    let (code, _) = run_bin(&t, &["hook", "Bogus"], Some("sid"), "{}");
    assert_eq!(code, 0);
    let (code, _) = run_bin(&t, &["hook", "Bogus"], Some("sid"), &"x".repeat(1 << 20));
    assert_eq!(code, 0);
    let (code, _) = run_bin(&t, &["hook", "Stop"], Some("sid"), "");
    assert_eq!(code, 0);
    assert_eq!(state(&t).state, State::Done);
}

#[test]
fn transcript_path_recorded_and_kept() {
    let t = TestEnv::new();
    seed(&t);
    fire(&t, HookEvent::SessionStart, r#"{"session_id":"x","transcript_path":"/t/x.jsonl"}"#);
    assert_eq!(state(&t).transcript_path.as_deref(), Some(std::path::Path::new("/t/x.jsonl")));
    for ev in [HookEvent::UserPromptSubmit, HookEvent::PreToolUse, HookEvent::Stop] {
        fire(&t, ev, "{}");
    }
    fire(&t, HookEvent::Notification, r#"{"notification_type":"permission_prompt","message":"m"}"#);
    assert_eq!(state(&t).transcript_path.as_deref(), Some(std::path::Path::new("/t/x.jsonl")));
}

#[test]
fn codex_session_start_records_id_without_transcript() {
    let t = TestEnv::new();
    seed(&t);
    Store::update(&t.paths, |s| {
        s.by_id_mut("sid").unwrap().started = false;
        Ok(())
    })
    .unwrap();
    fire_cx(&t, HookEvent::SessionStart, r#"{"session_id":"019d-x","transcript_path":"/c/rollout.jsonl","source":"startup"}"#);
    let s = Store::load(&t.paths).unwrap();
    let r = s.by_id("sid").unwrap();
    assert_eq!(r.agent_session_id, "019d-x");
    assert!(r.started);
    assert!(r.sleep.is_none());
    assert_eq!(state(&t).transcript_path, None);
}

#[test]
fn codex_permission_request_waits() {
    let t = TestEnv::new();
    seed(&t);
    fire_cx(&t, HookEvent::PermissionRequest, r#"{"tool_name":"Bash","tool_input":{"command":"curl x"}}"#);
    assert_eq!(state(&t).state, State::Waiting);
    assert_eq!(state(&t).message.as_deref(), Some("needs permission: Bash"));
    fire_cx(
        &t,
        HookEvent::PermissionRequest,
        r#"{"tool_name":"Bash","tool_input":{"description":"Allow curl to access example.com?"}}"#,
    );
    assert_eq!(state(&t).message.as_deref(), Some("Allow curl to access example.com?"));
}

#[test]
fn codex_interrupt_is_done() {
    let t = TestEnv::new();
    seed(&t);
    fire_cx(&t, HookEvent::UserPromptSubmit, "{}");
    assert_eq!(state(&t).state, State::Working);
    fire_cx(&t, HookEvent::Interrupt, "{}");
    assert_eq!(state(&t).state, State::Done);
}

#[test]
fn codex_stop_done_and_no_rename_typed() {
    let t = TestEnv::new();
    seed(&t);
    Store::update(&t.paths, |s| {
        s.by_id_mut("sid").unwrap().pending_rename = Some("demo".into());
        Ok(())
    })
    .unwrap();
    fire_cx(&t, HookEvent::Stop, "{}");
    assert_eq!(state(&t).state, State::Done);
    assert_eq!(Store::load(&t.paths).unwrap().by_id("sid").unwrap().pending_rename.as_deref(), Some("demo"));
}

#[test]
fn hook_without_sessions_id_is_noop_for_codex() {
    let t = TestEnv::new();
    seed(&t);
    handle(&t.paths, &t.tmux, HookEvent::Stop, Agent::Codex, None, "{}", Utc::now()).unwrap();
    assert!(read_status(&t.paths, "sid").is_none());
}

#[test]
fn tool_hooks_leave_an_unchanged_working_status_alone() {
    let t = TestEnv::new();
    seed(&t);
    let start = Utc::now() - chrono::Duration::seconds(60);
    handle(&t.paths, &t.tmux, HookEvent::UserPromptSubmit, Agent::Claude, Some("sid"), "{}", start).unwrap();
    handle(&t.paths, &t.tmux, HookEvent::PreToolUse, Agent::Claude, Some("sid"), "{}", Utc::now()).unwrap();
    handle(&t.paths, &t.tmux, HookEvent::PostToolUse, Agent::Claude, Some("sid"), "{}", Utc::now()).unwrap();
    let s = state(&t);
    assert_eq!(s.state, State::Working);
    assert_eq!(s.updated_at, start);
}
