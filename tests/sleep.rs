mod common;
use common::TestEnv;
use sessions::store::Kind;
use sessions::ops;
use sessions::sleep::{self, SleepOutcome, SleepTimings};
use sessions::status::{read_status, write_status, State, Status};
use sessions::store::Store;
use std::time::Duration;

fn dflt() -> sessions::config::Sleep {
    sessions::config::Config::default().sleep
}

fn timings() -> SleepTimings {
    SleepTimings {
        idle_wait: Duration::from_secs(5),
        stable_for: Duration::from_millis(300),
        handoff_timeout: Duration::from_secs(10),
        exit_grace: Duration::from_secs(3),
        poll: Duration::from_millis(100),
    }
}

fn rec(t: &TestEnv, name: &str) -> sessions::store::SessionRecord {
    Store::load(&t.paths).unwrap().find(name).unwrap().clone()
}

fn ready(t: &TestEnv, ctx: &ops::Ctx, name: &str) -> sessions::store::SessionRecord {
    let r = ops::create(ctx, Kind::Claude, name, &t.mkdir(name), None).unwrap();
    assert!(TestEnv::wait_until(Duration::from_secs(5), || read_status(&t.paths, &r.id)
        .is_some_and(|s| s.state == State::Done)));
    r
}

#[test]
fn sleep_writes_handoff_and_closes() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ready(&t, &ctx, "a");
    let out = sleep::sleep_sessions(&ctx, None, &timings()).unwrap();
    assert_eq!(out.len(), 1);
    assert!(out[0].handoff_ok, "{:?}", out[0]);
    let r2 = rec(&t, "a");
    let info = r2.sleep.expect("sleep info");
    assert!(info.handoff_ok);
    assert!(info.handoff_path.starts_with(t.paths.handoff_dir(&r.id)));
    assert!(!std::fs::read_to_string(&info.handoff_path).unwrap().is_empty());
    assert!(!ops::running(&ctx).contains("a"));
    assert_eq!(read_status(&t.paths, &r.id).unwrap().state, State::Asleep);
    assert!(t.log(&r.id).contains("input=/exit"));
}

#[test]
fn sleep_records_was_working() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let busy = ready(&t, &ctx, "busy");
    ready(&t, &ctx, "idle");
    write_status(&t.paths, &busy.id, &Status::new(State::Working)).unwrap();
    let out = sleep::sleep_sessions(&ctx, None, &timings()).unwrap();
    assert_eq!(out.len(), 2);
    assert!(rec(&t, "busy").sleep.unwrap().was_working);
    assert!(!rec(&t, "idle").sleep.unwrap().was_working);
}

#[test]
fn sleep_only_named_sessions() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    ready(&t, &ctx, "a");
    ready(&t, &ctx, "b");
    let out = sleep::sleep_sessions(&ctx, Some(&["b".to_string()]), &timings()).unwrap();
    assert_eq!(out.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), ["b"]);
    assert!(ops::running(&ctx).contains("a"));
}

#[test]
fn wake_starts_fresh_with_wake_prompt() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ready(&t, &ctx, "a");
    write_status(&t.paths, &r.id, &Status::new(State::Working)).unwrap();
    sleep::sleep_sessions(&ctx, None, &timings()).unwrap();
    let info = rec(&t, "a").sleep.unwrap();
    let results = sleep::wake(&ctx, None);
    assert_eq!(results.len(), 1);
    assert!(results[0].1.is_ok());
    let new_id = rec(&t, "a").agent_session_id;
    assert_ne!(new_id, r.agent_session_id);
    assert!(TestEnv::wait_until(Duration::from_secs(5), || rec(&t, "a").sleep.is_none()));
    let launches = t.launch_args(&r.id);
    assert_eq!(launches.len(), 2);
    let args = &launches[1];
    assert_eq!(&args[0..2], ["--session-id", new_id.as_str()]);
    let expected = sleep::wake_prompt(&dflt(), &info.handoff_path, true);
    assert_eq!(args.last().unwrap(), &expected);
    assert!(!read_status(&t.paths, &r.id).unwrap().interrupted);
}

#[test]
fn failed_handoff_falls_back_to_resume() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ctx.extra_env.push(("FAKE_NO_NOTES".into(), "1".into()));
    let r = ready(&t, &ctx, "a");
    let mut tm = timings();
    tm.handoff_timeout = Duration::from_secs(1);
    let out = sleep::sleep_sessions(&ctx, None, &tm).unwrap();
    assert!(!out[0].handoff_ok);
    assert!(out[0].reason.is_some());
    assert!(!ops::running(&ctx).contains("a"));
    assert!(!rec(&t, "a").sleep.unwrap().handoff_ok);
    let report = ops::restore_all(&ctx);
    assert_eq!(report.started, vec!["a".to_string()]);
    let launches = t.launch_args(&r.id);
    assert_eq!(launches.len(), 2);
    assert_eq!(&launches[1][0..2], ["--resume", r.agent_session_id.as_str()]);
}

#[test]
fn stopped_sessions_untouched() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    ready(&t, &ctx, "a");
    ctx.tmux.kill_session("a").unwrap();
    let before = rec(&t, "a");
    let out = sleep::sleep_sessions(&ctx, None, &timings()).unwrap();
    assert!(out.is_empty());
    assert_eq!(rec(&t, "a"), before);
}

#[test]
fn summary_text() {
    let o = |ok| SleepOutcome { name: "x".into(), handoff_ok: ok, reason: None };
    assert_eq!(sleep::summary(&[o(true), o(true), o(false)]), "3 asleep, 1 without hand-off");
    assert_eq!(sleep::summary(&[o(true), o(true)]), "2 asleep");
    assert_eq!(sleep::summary(&[]), "0 asleep");
}

#[test]
fn prune_keeps_five() {
    let d = tempfile::tempdir().unwrap();
    for i in 0..8 {
        std::fs::write(d.path().join(format!("2026-11-26-12000{i}.md")), "x").unwrap();
    }
    std::fs::write(d.path().join("other.txt"), "x").unwrap();
    sleep::prune_handoffs(d.path(), 5);
    let mut left: Vec<String> = std::fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left.len(), 6);
    assert_eq!(left[0], "2026-11-26-120003.md");
    assert!(left.contains(&"other.txt".to_string()));
}

#[test]
fn handoff_prompt_contains_path_and_sections() {
    let p = sleep::handoff_prompt(&dflt(), std::path::Path::new("/s/h.md"));
    assert!(p.contains("Write the notes to: /s/h.md\n"));
    for s in ["Goal:", "Done:", "In progress:", "Next steps:", "Open questions and decisions:", "Relevant files and commands:"] {
        assert!(p.contains(s), "{s}");
    }
    assert_eq!(
        sleep::wake_prompt(&dflt(), std::path::Path::new("/s/h.md"), false),
        "Read your hand-off notes at /s/h.md for context. Do not start any work; wait for instructions."
    );
}

#[test]
fn sleep_keeps_transcript_path() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ready(&t, &ctx, "a");
    assert!(read_status(&t.paths, &r.id).unwrap().transcript_path.is_some());
    sleep::sleep_sessions(&ctx, None, &timings()).unwrap();
    let st = read_status(&t.paths, &r.id).unwrap();
    assert_eq!(st.state, State::Asleep);
    assert!(st.transcript_path.is_some());
}

#[test]
fn sleep_skips_shells() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    ops::create(&ctx, Kind::Shell, "sh", &t.mkdir("sh"), None).unwrap();
    ready(&t, &ctx, "a");
    let out = sleep::sleep_sessions(&ctx, None, &timings()).unwrap();
    assert_eq!(out.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), ["a"]);
    assert!(ops::running(&ctx).contains("sh"));
    assert!(rec(&t, "sh").sleep.is_none());
}

#[test]
fn codex_sleep_and_wake() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ops::create(&ctx, Kind::Codex, "cx", &t.mkdir("cx"), None).unwrap();
    assert!(TestEnv::wait_until(Duration::from_secs(5), || read_status(&t.paths, &r.id)
        .is_some_and(|s| s.state == State::Done)));
    let out = sleep::sleep_sessions(&ctx, None, &timings()).unwrap();
    assert!(out[0].handoff_ok, "{:?}", out[0]);
    let info = rec(&t, "cx").sleep.unwrap();
    sleep::wake(&ctx, None);
    assert!(TestEnv::wait_until(Duration::from_secs(5), || t.launch_args(&r.id).len() >= 2));
    let args = &t.launch_args(&r.id)[1];
    assert!(!args.iter().any(|a| a == "resume"), "{args:?}");
    let expected = sleep::wake_prompt(&dflt(), &info.handoff_path, info.was_working);
    assert_eq!(args.last().unwrap(), &expected);
}

#[test]
fn prompt_templates_used() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ctx.config.sleep.handoff_prompt = "Custom request. Write the notes to: {path}".into();
    ctx.config.sleep.wake_prompt_wait = "Custom wake from {path}".into();
    let r = ready(&t, &ctx, "a");
    let out = sleep::sleep_sessions(&ctx, None, &timings()).unwrap();
    assert!(out[0].handoff_ok, "{:?}", out[0]);
    assert!(t.log(&r.id).contains("input=Custom request. Write the notes to: /"), "{}", t.log(&r.id));
    let info = rec(&t, "a").sleep.unwrap();
    assert!(sleep::wake(&ctx, None)[0].1.is_ok());
    let launches = t.launch_args(&r.id);
    let expected = format!("Custom wake from {}", info.handoff_path.display());
    assert_eq!(launches[1].last().unwrap(), &expected);
}

#[test]
fn keep_handoffs_from_config() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ctx.config.sleep.keep_handoffs = 1;
    let r = ready(&t, &ctx, "a");
    sleep::sleep_sessions(&ctx, None, &timings()).unwrap();
    let dir = rec(&t, "a").sleep.unwrap().handoff_path.parent().unwrap().to_path_buf();
    assert!(sleep::wake(&ctx, None)[0].1.is_ok());
    assert!(TestEnv::wait_until(Duration::from_secs(5), || read_status(&t.paths, &r.id)
        .is_some_and(|s| s.state == State::Done)));
    std::thread::sleep(Duration::from_millis(1100));
    let out = sleep::sleep_sessions(&ctx, None, &timings()).unwrap();
    assert!(out[0].handoff_ok, "{:?}", out[0]);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
}

#[test]
fn timings_from_config() {
    let mut c = sessions::config::Config::default();
    c.sleep.handoff_timeout_secs = 42;
    c.sleep.idle_wait_secs = 7;
    let t = SleepTimings::from_config(&c);
    assert_eq!(t.handoff_timeout, Duration::from_secs(42));
    assert_eq!(t.idle_wait, Duration::from_secs(7));
    assert_eq!(t.stable_for, Duration::from_secs(3));
    assert_eq!(t.exit_grace, Duration::from_secs(10));
}

#[test]
fn overlapping_sleeps_handle_each_session_once() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let r = ready(&t, &ctx, "a");
    let tm = timings();
    let (first, second) = std::thread::scope(|sc| {
        let h1 = sc.spawn(|| sleep::sleep_sessions(&ctx, None, &tm).unwrap());
        let h2 = sc.spawn(|| sleep::sleep_sessions(&ctx, None, &tm).unwrap());
        (h1.join().unwrap(), h2.join().unwrap())
    });
    assert_eq!(first.len() + second.len(), 1, "{first:?} {second:?}");
    assert_eq!(t.log(&r.id).matches("input=/exit").count(), 1, "{}", t.log(&r.id));
}

#[test]
fn rename_during_sleep_still_closes_the_session() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ctx.extra_env.push(("FAKE_NOTES_DELAY".into(), "2".into()));
    let r = ready(&t, &ctx, "a");
    let out = std::thread::scope(|sc| {
        let h = sc.spawn(|| sleep::sleep_sessions(&ctx, None, &timings()).unwrap());
        assert!(TestEnv::wait_until(Duration::from_secs(5), || t.log(&r.id).contains("Write the notes to")));
        ops::rename(&ctx, "a", "b").unwrap();
        h.join().unwrap()
    });
    assert_eq!(out.len(), 1);
    assert!(out[0].handoff_ok, "{:?}", out[0]);
    assert!(!ops::running(&ctx).contains("b"));
    assert!(rec(&t, "b").sleep.is_some());
}

#[test]
fn delete_during_sleep_leaves_nothing_behind() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ctx.extra_env.push(("FAKE_NOTES_DELAY".into(), "1".into()));
    let r = ready(&t, &ctx, "a");
    std::thread::scope(|sc| {
        let h = sc.spawn(|| sleep::sleep_sessions(&ctx, None, &timings()).unwrap());
        assert!(TestEnv::wait_until(Duration::from_secs(5), || t.log(&r.id).contains("Write the notes to")));
        ops::delete(&ctx, "a").unwrap();
        h.join().unwrap()
    });
    assert!(read_status(&t.paths, &r.id).is_none());
    assert!(!t.paths.handoff_dir(&r.id).exists());
}
