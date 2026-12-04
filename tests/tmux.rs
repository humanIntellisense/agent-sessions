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
fn session_activity_is_recent_for_a_new_session() {
    let t = TestEnv::new();
    let sh = vec!["sleep".to_string(), "60".to_string()];
    t.tmux.new_session("a b", t.root.path(), &[], &sh).unwrap();
    let at = t.tmux.session_activity().unwrap()["a b"];
    assert!((chrono::Utc::now() - at).num_seconds().abs() < 30, "{at}");
}

#[test]
fn parse_activity_lines() {
    use sessions::tmux::parse_activity;
    let (name, at) = parse_activity("1700000000\tmy\tapp").unwrap();
    assert_eq!((name.as_str(), at.timestamp()), ("my\tapp", 1_700_000_000));
    assert_eq!(parse_activity("junk\tx").unwrap().1.timestamp(), 0);
    assert!(parse_activity("noname").is_none());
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

#[test]
fn detach_key_applies_to_running_server() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    sessions::install::ensure_generated(&ctx.paths, &ctx.sessions_bin, &ctx.config).unwrap();
    let d = t.mkdir("a");
    t.tmux.new_session("a", &d, &t.env, &["/bin/sh".to_string()]).unwrap();
    let keys = || {
        let o = std::process::Command::new("tmux")
            .args(["-L", &t.tmux.socket, "list-keys", "-T", "root"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    assert!(keys().contains("C-q"), "{}", keys());
    ctx.config.tmux.detach_key = "ctrl+t".into();
    sessions::install::apply_tmux_settings(&ctx).unwrap();
    let k = keys();
    assert!(k.contains("C-t") && k.contains("detach-client"), "{k}");
    assert!(!k.contains(" C-q "), "old key still bound: {k}");
}

#[test]
fn terminal_key_change_rebinds_in_the_running_server() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    sessions::install::ensure_generated(&ctx.paths, &ctx.sessions_bin, &ctx.config).unwrap();
    let d = t.mkdir("a");
    t.tmux.new_session("a", &d, &t.env, &["/bin/sh".to_string()]).unwrap();
    let keys = || {
        let o = std::process::Command::new("tmux")
            .args(["-L", &t.tmux.socket, "list-keys", "-T", "root"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    if !sessions::tmux::supports_popups() {
        return;
    }
    let bound = |k: &str, key: &str| k.lines().find(|l| l.split_whitespace().nth(3) == Some(key)).map(str::to_string);
    let mouse = |k: &str| k.lines().filter(|l| l.contains("Mouse")).count();
    let before = keys();
    assert!(bound(&before, "C-n").is_some_and(|l| l.contains("display-popup")), "{before}");
    ctx.config.tmux.terminal_key = "ctrl+y".into();
    sessions::install::apply_tmux_settings(&ctx).unwrap();
    let k = keys();
    assert!(bound(&k, "C-y").is_some_and(|l| l.contains("display-popup")), "{k}");
    assert_eq!(bound(&k, "C-n"), None, "old key still bound: {k}");
    assert!(bound(&k, "C-q").is_some_and(|l| l.contains("detach-client")), "{k}");
    assert_eq!(mouse(&k), mouse(&before), "tmux's own mouse bindings must stay");
    let inner = std::fs::read_to_string(ctx.paths.terminal_conf()).unwrap();
    assert!(inner.contains("bind -n C-y detach-client"), "{inner}");
}

#[test]
fn apply_tmux_settings_without_server_is_ok() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    sessions::install::apply_tmux_settings(&ctx).unwrap();
    assert!(std::fs::read_to_string(ctx.paths.tmux_conf()).unwrap().contains("bind -n C-q detach-client"));
}

#[test]
fn detach_key_changed_while_list_closed_reaches_server() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    sessions::install::ensure_generated(&ctx.paths, &ctx.sessions_bin, &ctx.config).unwrap();
    let d = t.mkdir("a");
    t.tmux.new_session("a", &d, &t.env, &["/bin/sh".to_string()]).unwrap();
    ctx.config.tmux.detach_key = "ctrl+t".into();
    sessions::install::ensure_generated(&ctx.paths, &ctx.sessions_bin, &ctx.config).unwrap();
    sessions::install::apply_tmux_settings(&ctx).unwrap();
    let o = std::process::Command::new("tmux").args(["-L", &t.tmux.socket, "list-keys", "-T", "root"]).output().unwrap();
    let k = String::from_utf8_lossy(&o.stdout);
    let detach: Vec<&str> = k.lines().filter(|l| l.trim_end().ends_with(" detach-client")).collect();
    assert_eq!(detach.len(), 1, "{detach:?}");
    assert!(detach[0].contains("C-t"), "{detach:?}");
}
