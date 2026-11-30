mod common;
use common::TestEnv;
use sessions::agent::{claude_args, shell_argv, Launch};
use std::path::Path;
use std::time::Duration;

fn opts() -> sessions::config::Claude {
    sessions::config::Config::default().claude
}

#[test]
fn claude_args_new_and_resume() {
    let hooks = Path::new("/c/claude-hooks.json");
    let v = claude_args(
        "claude",
        "demo",
        &Launch::New { claude_id: "u1".into(), prompt: Some("do it".into()) },
        hooks,
        &opts(),
    );
    assert_eq!(
        v,
        ["claude", "--session-id", "u1", "-n", "demo", "--remote-control", "demo", "--settings", "/c/claude-hooks.json", "do it"]
    );
    let v = claude_args("claude", "demo", &Launch::New { claude_id: "u1".into(), prompt: None }, hooks, &opts());
    assert_eq!(v.len(), 9);
    let v = claude_args("claude", "demo", &Launch::Resume { claude_id: "u2".into() }, hooks, &opts());
    assert_eq!(
        v,
        ["claude", "--resume", "u2", "-n", "demo", "--remote-control", "demo", "--settings", "/c/claude-hooks.json"]
    );
}

#[test]
fn prompt_starting_with_dash_is_not_an_option() {
    let v = claude_args("claude", "d", &Launch::New { claude_id: "u".into(), prompt: Some("--help me".into()) }, Path::new("/h"), &opts());
    let p = v.last().unwrap();
    assert!(!p.starts_with('-'), "{p}");
    assert_eq!(p.trim_start(), "--help me");
}

#[test]
fn quoting_survives_two_shells() {
    let t = TestEnv::new();
    let dir = t.root.path().join("dir with 'q' $x `b`");
    std::fs::create_dir_all(&dir).unwrap();
    let prompt = r#"say "hi" $HOME `id` it's"#;
    let args = claude_args(
        &TestEnv::fake_claude(),
        "q",
        &Launch::New { claude_id: "c1".into(), prompt: Some(prompt.into()) },
        &t.paths.hooks_file(),
        &opts(),
    );
    let mut env = t.env.clone();
    env.push(("SESSIONS_ID".into(), "qid".into()));
    t.tmux.new_session("q", &dir, &env, &shell_argv("/bin/sh", &args)).unwrap();
    assert!(TestEnv::wait_until(Duration::from_secs(5), || t.log("qid").contains("---")));
    let log = t.log("qid");
    assert!(log.lines().any(|l| l == prompt), "log: {log}");
    // macOS: /var is a symlink to /private/var, and the shell may report either form
    let canon = dir.canonicalize().unwrap();
    assert!(
        log.contains(&format!("pwd={}", canon.display())) || log.contains(&format!("pwd={}", dir.display())),
        "log: {log}"
    );
}

#[test]
fn list_sessions_empty_when_no_server() {
    let t = TestEnv::new();
    assert!(t.tmux.list_sessions().unwrap().is_empty());
    assert!(!t.tmux.has_session("nope"));
}

#[test]
fn new_kill_rename_has_session() {
    let t = TestEnv::new();
    let sh = vec!["sleep".to_string(), "60".to_string()];
    t.tmux.new_session("a", t.root.path(), &[], &sh).unwrap();
    assert!(t.tmux.has_session("a"));
    t.tmux.rename_session("a", "b").unwrap();
    assert!(!t.tmux.has_session("a"));
    assert!(t.tmux.list_sessions().unwrap().contains("b"));
    t.tmux.kill_session("b").unwrap();
    assert!(!t.tmux.has_session("b"));
}

#[test]
fn similar_names_are_targeted_exactly() {
    let t = TestEnv::new();
    let sh = vec!["cat".to_string()];
    t.tmux.new_session("my-app", t.root.path(), &[], &sh).unwrap();
    t.tmux.new_session("my", t.root.path(), &[], &sh).unwrap();
    assert!(t.tmux.has_session("my-app"));
    t.tmux.send_literal("my-app", "x").unwrap();
    t.tmux.rename_session("my-app", "next_js-app").unwrap();
    t.tmux.kill_session("next_js-app").unwrap();
    assert_eq!(t.tmux.list_sessions().unwrap().into_iter().collect::<Vec<_>>(), ["my"]);
}

#[test]
fn new_session_does_not_need_tmux_3_2() {
    // `new-session -e` needs tmux >= 3.2; env must go through argv instead.
    let args = sessions::tmux::new_session_args(
        "n",
        std::path::Path::new("/d"),
        &[("A".into(), "1 2".into())],
        &["prog".into(), "arg".into()],
    );
    assert!(!args.contains(&"-e".to_string()), "{args:?}");
    let tail: Vec<&str> = args.iter().skip_while(|a| *a != "--").skip(1).map(String::as_str).collect();
    assert_eq!(tail, ["env", "A=1 2", "prog", "arg"]);
}

#[test]
fn send_literal_and_capture_pane() {
    let t = TestEnv::new();
    t.tmux.new_session("c", t.root.path(), &[], &["cat".to_string()]).unwrap();
    t.tmux.send_literal("c", "hello there").unwrap();
    t.tmux.send_keys("c", &["Enter"]).unwrap();
    assert!(TestEnv::wait_until(Duration::from_secs(3), || t
        .tmux
        .capture_pane("c")
        .unwrap_or_default()
        .contains("hello there")));
    t.tmux.paste_text("c", "pasted line").unwrap();
    assert!(TestEnv::wait_until(Duration::from_secs(3), || t
        .tmux
        .capture_pane("c")
        .unwrap_or_default()
        .contains("pasted line")));
}

#[test]
fn pane_commands_reports_foreground() {
    let t = TestEnv::new();
    let sh = vec!["sleep".to_string(), "30".to_string()];
    t.tmux.new_session("a", t.root.path(), &[], &sh).unwrap();
    // right after spawning, tmux itself is briefly the foreground command
    let ok = TestEnv::wait_until(Duration::from_secs(3), || {
        t.tmux.pane_commands().unwrap().get("a").map(String::as_str) == Some("sleep")
    });
    assert!(ok, "{:?}", t.tmux.pane_commands().unwrap());
}

#[test]
fn pane_commands_without_server_is_empty() {
    let t = TestEnv::new();
    assert!(t.tmux.pane_commands().unwrap().is_empty());
}
