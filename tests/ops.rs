mod common;
use common::TestEnv;
use sessions::store::Kind;
use sessions::ops::{self, StartMode};
use sessions::status::{read_status, write_status, State, Status};
use sessions::store::Store;
use std::time::Duration;

fn rec(t: &TestEnv, name: &str) -> sessions::store::SessionRecord {
    Store::load(&t.paths).unwrap().find(name).unwrap().clone()
}

fn launches(t: &TestEnv, id: &str, n: usize) -> Vec<String> {
    TestEnv::wait_until(Duration::from_secs(5), || t.log(id).matches("---").count() >= n);
    t.log(id).split("---\n").map(str::to_string).filter(|s| !s.trim().is_empty()).collect()
}

#[test]
fn create_starts_with_session_id_and_name() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let dir = t.mkdir("infra");
    let r = ops::create(&ctx, Kind::Claude, "server-admin", &dir, None).unwrap();
    let l = launches(&t, &r.id, 1);
    let args: Vec<&str> = l[0].lines().collect();
    assert_eq!(&args[0..2], ["--session-id", r.agent_session_id.as_str()]);
    assert_eq!(&args[2..6], ["-n", "server-admin", "--remote-control", "server-admin"]);
    assert!(ops::running(&ctx).contains("server-admin"));
    let s = Store::load(&t.paths).unwrap();
    assert_eq!(s.recent_dirs[0], dir);
    assert!(std::fs::read_to_string(t.paths.tmux_conf()).unwrap().contains("bind -n C-q detach-client"));
    assert!(t.paths.hooks_file().exists());
}

#[test]
fn create_with_prompt_passes_it() {
    let t = TestEnv::new();
    let r = ops::create(&t.ctx(), Kind::Claude, "p", &t.mkdir("p"), Some("fix the tests")).unwrap();
    let l = launches(&t, &r.id, 1);
    assert!(l[0].lines().any(|x| x == "fix the tests"));
}

#[test]
fn create_rejects_bad_name_and_missing_dir() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    assert!(ops::create(&ctx, Kind::Claude, "bad name", &t.mkdir("a"), None).is_err());
    assert!(ops::create(&ctx, Kind::Claude, "ok", &t.root.path().join("nope"), None).is_err());
    ops::create(&ctx, Kind::Claude, "dup", &t.mkdir("b"), None).unwrap();
    assert!(ops::create(&ctx, Kind::Claude, "dup", &t.mkdir("c"), None).is_err());
    assert_eq!(Store::load(&t.paths).unwrap().sessions.len(), 1);
}

#[test]
fn restore_resumes_with_saved_id() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    launches(&t, &r.id, 1);
    t.tmux.kill_server();
    let report = ops::restore_all(&ctx);
    assert_eq!(report.started, vec!["a".to_string()]);
    let l = launches(&t, &r.id, 2);
    let args: Vec<&str> = l[1].lines().collect();
    assert_eq!(&args[0..2], ["--resume", r.agent_session_id.as_str()]);
}

#[test]
fn restore_marks_interrupted() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    launches(&t, &r.id, 1);
    t.tmux.kill_server();
    write_status(&t.paths, &r.id, &Status::new(State::Working)).unwrap();
    ops::restore_all(&ctx);
    assert!(read_status(&t.paths, &r.id).unwrap().interrupted);
}

#[test]
fn clean_stop_is_not_interrupted() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    launches(&t, &r.id, 1);
    t.tmux.kill_server();
    write_status(&t.paths, &r.id, &Status::new(State::Done)).unwrap();
    ops::restore_all(&ctx);
    assert!(!read_status(&t.paths, &r.id).map(|s| s.interrupted).unwrap_or(false));
}

#[test]
fn restore_missing_dir_is_reported_others_start() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let gone = t.mkdir("gone");
    ops::create(&ctx, Kind::Claude, "gone", &gone, None).unwrap();
    ops::create(&ctx, Kind::Claude, "kept", &t.mkdir("kept"), None).unwrap();
    t.tmux.kill_server();
    std::fs::remove_dir_all(&gone).unwrap();
    let report = ops::restore_all(&ctx);
    assert_eq!(report.started, vec!["kept".to_string()]);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, "gone");
    assert!(report.failed[0].1.contains("no longer exists"), "{}", report.failed[0].1);
    let r = rec(&t, "gone");
    assert!(r.last_restore_error.unwrap().contains("no longer exists"));
}

#[test]
fn failed_resume_sets_error() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    t.tmux.kill_server();
    Store::update(&t.paths, |s| {
        s.find_mut("a").unwrap().agent_session_id = "missing-x".into();
        Ok(())
    })
    .unwrap();
    let report = ops::restore_all(&ctx);
    assert_eq!(report.failed.len(), 1);
    assert!(rec(&t, "a").last_restore_error.is_some());
    Store::update(&t.paths, |s| {
        s.find_mut("a").unwrap().agent_session_id = "fine".into();
        Ok(())
    })
    .unwrap();
    ops::start(&ctx, "a", StartMode::Resume).unwrap();
    assert!(rec(&t, "a").last_restore_error.is_none());
}

#[test]
fn fresh_start_gets_new_claude_id() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    launches(&t, &r.id, 1);
    t.tmux.kill_server();
    ops::start(&ctx, "a", StartMode::Fresh).unwrap();
    let new_id = rec(&t, "a").agent_session_id;
    assert_ne!(new_id, r.agent_session_id);
    let l = launches(&t, &r.id, 2);
    let args: Vec<&str> = l[1].lines().collect();
    assert_eq!(&args[0..2], ["--session-id", new_id.as_str()]);
}

#[test]
fn start_running_is_noop() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    ops::start(&ctx, "a", StartMode::Auto).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(t.log(&r.id).matches("---").count(), 1);
}

#[test]
fn delete_removes_record_and_session() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    write_status(&t.paths, &r.id, &Status::new(State::Done)).unwrap();
    std::fs::create_dir_all(t.paths.handoff_dir(&r.id)).unwrap();
    std::fs::write(t.paths.handoff_dir(&r.id).join("old.md"), "# notes").unwrap();
    ops::delete(&ctx, "a").unwrap();
    assert!(!t.paths.handoff_dir(&r.id).exists());
    assert!(!ops::running(&ctx).contains("a"));
    assert!(Store::load(&t.paths).unwrap().sessions.is_empty());
    assert!(read_status(&t.paths, &r.id).is_none());
}

#[test]
fn rename_idle_types_rename_busy_sets_pending() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let a = ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    let b = ops::create(&ctx, Kind::Claude, "b", &t.mkdir("b"), None).unwrap();
    launches(&t, &a.id, 1);
    launches(&t, &b.id, 1);
    write_status(&t.paths, &a.id, &Status::new(State::Done)).unwrap();
    write_status(&t.paths, &b.id, &Status::new(State::Working)).unwrap();

    ops::rename(&ctx, "a", "a2").unwrap();
    assert!(ops::running(&ctx).contains("a2"));
    assert!(TestEnv::wait_until(Duration::from_secs(3), || t.log(&a.id).contains("input=/rename a2")));
    assert!(rec(&t, "a2").pending_rename.is_none());

    ops::rename(&ctx, "b", "b2").unwrap();
    assert_eq!(rec(&t, "b2").pending_rename.as_deref(), Some("b2"));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!t.log(&b.id).contains("/rename"));

    assert!(ops::rename(&ctx, "a2", "b2").is_err());
}

#[test]
fn trust_prompt_shows_as_waiting() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ctx.extra_env.push(("FAKE_TRUST".into(), "1".into()));
    ops::create(&ctx, Kind::Claude, "new-folder", &t.mkdir("nf"), None).unwrap();
    let (rows, _) = ops::load_rows(&ctx).unwrap();
    assert_eq!(rows[0].state, State::Waiting);
    assert!(rows[0].message.as_deref().unwrap().contains("trust this folder"));
}

#[test]
fn failed_tmux_rename_leaves_store_unchanged() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    t.tmux.new_session("b", t.root.path(), &[], &["cat".to_string()]).unwrap();
    assert!(ops::rename(&ctx, "a", "b").is_err());
    assert!(Store::load(&t.paths).unwrap().find("a").is_some());
    assert!(ops::running(&ctx).contains("a"));
}

#[test]
fn dotted_name_is_rejected_before_anything_starts() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let err = ops::create(&ctx, Kind::Claude, "example.com", &t.mkdir("example.com"), None).unwrap_err();
    assert!(format!("{err:#}").contains("letters, digits"), "{err:#}");
    assert!(ops::running(&ctx).is_empty());
    assert!(Store::load(&t.paths).unwrap().sessions.is_empty());
}

#[test]
fn retry_after_failed_first_start_creates_not_resumes() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    std::fs::create_dir_all(t.root.path().join("log")).unwrap();
    std::fs::write(t.root.path().join("log/fail-once"), "").unwrap();
    assert!(ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).is_err());
    let r = rec(&t, "a");
    ops::start(&ctx, "a", StartMode::Auto).unwrap();
    let l = t.launch_args(&r.id);
    assert_eq!(l.len(), 2);
    assert_eq!(&l[1][0..2], ["--session-id", r.agent_session_id.as_str()]);
    assert!(TestEnv::wait_until(Duration::from_secs(5), || rec(&t, "a").started));
    t.tmux.kill_server();
    ops::start(&ctx, "a", StartMode::Auto).unwrap();
    assert_eq!(&t.launch_args(&r.id)[2][0..2], ["--resume", r.agent_session_id.as_str()]);
}

#[test]
fn restore_interrupted_keeps_transcript_path() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    t.tmux.kill_server();
    let st = Status { transcript_path: Some("/t/a.jsonl".into()), ..Status::new(State::Working) };
    write_status(&t.paths, &r.id, &st).unwrap();
    let report_status = {
        let ctx2 = ops::Ctx { claude_bin: "/bin/false".into(), ..ctx.clone() };
        ops::restore_all(&ctx2);
        read_status(&t.paths, &r.id).unwrap()
    };
    assert!(report_status.interrupted);
    assert_eq!(report_status.transcript_path.as_deref(), Some(std::path::Path::new("/t/a.jsonl")));
}

#[test]
fn create_codex_runs_fake_codex() {
    let t = TestEnv::new();
    let dir = t.mkdir("cx");
    let r = ops::create(&t.ctx(), Kind::Codex, "cx1", &dir, Some("hello")).unwrap();
    let l = launches(&t, &r.id, 1);
    assert!(l[0].lines().any(|x| x.starts_with("sandbox_workspace_write.writable_roots=")), "{}", l[0]);
    assert!(l[0].lines().any(|x| x == "hello"));
    assert!(l[0].contains(&format!("pwd={}", dir.display())));
    assert_eq!(rec(&t, "cx1").kind, Kind::Codex);
    assert_eq!(r.agent_session_id, "", "codex picks its own id");
}

#[test]
fn create_shell_runs_shell_in_dir() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let dir = t.mkdir("sh");
    ops::create(&ctx, Kind::Shell, "shell1", &dir, None).unwrap();
    assert!(ops::running(&ctx).contains("shell1"));
    let out = std::process::Command::new("tmux")
        .args(["-L", &ctx.tmux.socket, "display", "-p", "-t", "=shell1:", "#{pane_current_path}"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), dir.display().to_string());
}

#[test]
fn shell_rejects_prompt() {
    let t = TestEnv::new();
    assert!(ops::create(&t.ctx(), Kind::Shell, "s", &t.mkdir("s"), Some("x")).is_err());
    assert!(Store::load(&t.paths).unwrap().find("s").is_none());
}

#[test]
fn codex_missing_is_clean_error() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ctx.codex_bin = None;
    let err = ops::create(&ctx, Kind::Codex, "c", &t.mkdir("c"), None).unwrap_err();
    assert!(format!("{err:#}").contains("codex not found"));
    assert!(Store::load(&t.paths).unwrap().find("c").is_none());
}

#[test]
fn codex_restart_before_first_hook_starts_new() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Codex, "c", &t.mkdir("c"), None).unwrap();
    launches(&t, &r.id, 1);
    ctx.tmux.kill_session("c").unwrap();
    Store::update(&t.paths, |s| {
        let r = s.find_mut("c").unwrap();
        r.started = false;
        r.agent_session_id = String::new();
        Ok(())
    })
    .unwrap();
    ops::start(&ctx, "c", StartMode::Resume).unwrap();
    let l = launches(&t, &r.id, 2);
    assert!(!l[1].lines().any(|x| x == "resume"), "{}", l[1]);
}

#[test]
fn create_sets_last_kind() {
    let t = TestEnv::new();
    ops::create(&t.ctx(), Kind::Shell, "s", &t.mkdir("s"), None).unwrap();
    assert_eq!(Store::load(&t.paths).unwrap().last_kind, Kind::Shell);
}

#[test]
fn codex_status_and_resume_roundtrip() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Codex, "c", &t.mkdir("c"), Some("hi")).unwrap();
    assert!(TestEnv::wait_until(Duration::from_secs(5), || {
        read_status(&t.paths, &r.id).is_some_and(|s| s.state == State::Done) && rec(&t, "c").started
    }));
    let id = rec(&t, "c").agent_session_id;
    assert!(id.starts_with("codex-"), "{id}");
    ctx.tmux.kill_session("c").unwrap();
    ops::start(&ctx, "c", StartMode::Resume).unwrap();
    launches(&t, &r.id, 2);
    let args = &t.launch_args(&r.id)[1];
    assert_eq!(&args[0..2], ["resume", id.as_str()]);
}

#[test]
fn restore_mixed_kinds_survives_broken_codex() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ops::create(&ctx, Kind::Claude, "cl", &t.mkdir("cl"), None).unwrap();
    ops::create(&ctx, Kind::Shell, "sh", &t.mkdir("sh"), None).unwrap();
    ops::create(&ctx, Kind::Codex, "cx", &t.mkdir("cx"), None).unwrap();
    ctx.tmux.kill_server();
    let broken = t.root.path().join("broken-codex");
    std::fs::write(&broken, "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(&broken, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    ctx.codex_bin = Some(broken.display().to_string());
    let report = ops::restore_all(&ctx);
    let mut started = report.started.clone();
    started.sort();
    assert_eq!(started, ["cl", "sh"]);
    assert_eq!(report.failed.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["cx"]);
}

#[test]
fn restore_shell_no_interrupted_tag() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Shell, "sh", &t.mkdir("sh"), None).unwrap();
    write_status(&t.paths, &r.id, &Status::new(State::Working)).unwrap();
    ctx.tmux.kill_server();
    ops::restore_all(&ctx);
    assert!(!read_status(&t.paths, &r.id).is_some_and(|s| s.interrupted));
}

#[test]
fn rename_codex_sends_no_slash_rename() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Codex, "c", &t.mkdir("c"), None).unwrap();
    assert!(TestEnv::wait_until(Duration::from_secs(5), || read_status(&t.paths, &r.id)
        .is_some_and(|s| s.state == State::Done)));
    ops::rename(&ctx, "c", "c2").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(ops::running(&ctx).contains("c2"));
    assert!(!t.log(&r.id).contains("input=/rename"), "{}", t.log(&r.id));
    assert_eq!(rec(&t, "c2").pending_rename, None);
}

#[test]
fn rename_busy_shell_sets_no_pending_rename() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    ops::create(&ctx, Kind::Shell, "s", &t.mkdir("s"), None).unwrap();
    ops::rename(&ctx, "s", "s2").unwrap();
    assert_eq!(rec(&t, "s2").pending_rename, None);
}

#[test]
fn codex_start_creates_writable_root() {
    let t = TestEnv::new();
    assert!(!t.paths.handoffs_root().exists());
    ops::create(&t.ctx(), Kind::Codex, "c", &t.mkdir("c"), None).unwrap();
    assert!(t.paths.handoffs_root().is_dir());
}

#[test]
fn codex_restart_clears_stale_working_status() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Codex, "c", &t.mkdir("c"), None).unwrap();
    launches(&t, &r.id, 1);
    ctx.tmux.kill_session("c").unwrap();
    write_status(&t.paths, &r.id, &Status { interrupted: true, ..Status::new(State::Working) }).unwrap();
    ctx.extra_env.push(("FAKE_CODEX_LAZY".into(), "1".into()));
    ops::start(&ctx, "c", StartMode::Resume).unwrap();
    let st = read_status(&t.paths, &r.id).unwrap();
    assert_eq!(st.state, State::Done);
    assert!(st.interrupted, "the interrupted mark is kept");
}

#[test]
fn codex_start_status_working_with_task_ready_without() {
    use sessions::ops::codex_start_status;
    let prev = Status { interrupted: true, ..Status::new(State::Asleep) };
    let s = codex_start_status(Some(&prev), false);
    assert_eq!(s.state, State::Done);
    assert!(s.interrupted);
    assert_eq!(codex_start_status(None, true).state, State::Working);
}

#[test]
fn begin_create_returns_before_the_start_check() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ctx.start_grace = Duration::from_secs(3);
    let began = std::time::Instant::now();
    let (r, pending) = ops::begin_create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());
    assert_eq!(r.name, "a");
    ops::finish_start(&ctx, pending).unwrap();
    assert!(ops::running(&ctx).contains("a"));
}

#[test]
fn begin_start_returns_before_the_start_check_and_finish_reports_an_exit() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ops::create(&ctx, Kind::Claude, "a", &t.mkdir("a"), None).unwrap();
    ctx.tmux.kill_session("a").unwrap();
    std::fs::create_dir_all(t.root.path().join("log")).unwrap();
    std::fs::write(t.root.path().join("log/fail-once"), "").unwrap();
    ctx.start_grace = Duration::from_secs(3);
    let began = std::time::Instant::now();
    let pending = ops::begin_start(&ctx, "a", StartMode::Auto).unwrap();
    assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());
    let err = ops::finish_start(&ctx, pending).unwrap_err();
    assert!(err.to_string().contains("exited right after starting"), "{err:#}");
    assert!(rec(&t, "a").last_restore_error.is_some());
}

#[test]
fn begin_start_on_unknown_session_fails_at_once() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    assert!(ops::begin_start(&ctx, "nope", StartMode::Auto).is_err());
}
