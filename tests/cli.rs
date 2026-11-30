mod common;
use common::TestEnv;
use std::process::{Command, Output};

fn run(t: &TestEnv, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sessions"))
        .args(args)
        .envs(t.env.iter().cloned())
        .env("SESSIONS_CLAUDE_BIN", TestEnv::fake_claude())
        .env("SESSIONS_START_GRACE_MS", "800")
        .env_remove("SESSIONS_ID")
        .output()
        .unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn new_then_ls_shows_session() {
    let t = TestEnv::new();
    let d = t.mkdir("demo");
    let o = run(&t, &["new", "demo", "--dir", d.to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = run(&t, &["ls"]);
    let out = stdout(&o);
    assert!(out.contains("demo"), "{out}");
    assert!(out.contains("need you"), "{out}");
    let o = run(&t, &["new", "demo", "--dir", d.to_str().unwrap()]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("already exists"));
}

#[test]
fn sleep_then_wake_via_cli() {
    let t = TestEnv::new();
    let d = t.mkdir("demo");
    assert!(run(&t, &["new", "demo", "--dir", d.to_str().unwrap()]).status.success());
    // wait for the fake to settle (SessionStart → done)
    std::thread::sleep(std::time::Duration::from_millis(500));
    let o = run(&t, &["sleep"]);
    assert!(stdout(&o).contains("1 asleep"), "{}", stdout(&o));
    assert!(stdout(&run(&t, &["ls"])).contains("asleep"));
    let o = run(&t, &["wake"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(t.tmux.has_session("demo"));
}

#[test]
fn restore_reports_and_fails_on_error() {
    let t = TestEnv::new();
    let d = t.mkdir("demo");
    assert!(run(&t, &["new", "demo", "--dir", d.to_str().unwrap()]).status.success());
    t.tmux.kill_server();
    let o = run(&t, &["restore"]);
    assert!(o.status.success());
    assert!(stdout(&o).contains("demo"));
    t.tmux.kill_server();
    std::fs::remove_dir_all(&d).unwrap();
    let o = run(&t, &["restore"]);
    assert!(!o.status.success());
    assert!(stdout(&o).contains("no longer exists"), "{}", stdout(&o));
}

#[test]
fn missing_tmux_prints_hint() {
    let t = TestEnv::new();
    let empty = t.root.path().join("empty-bin");
    std::fs::create_dir_all(&empty).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_sessions"))
        .arg("ls")
        .envs(t.env.iter().cloned())
        .env("PATH", &empty)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("tmux is required"));
}

#[test]
fn ls_shows_kind_column() {
    let t = TestEnv::new();
    sessions::ops::create(&t.ctx(), sessions::store::Kind::Shell, "shelly", &t.mkdir("s"), None).unwrap();
    sessions::ops::create(&t.ctx(), sessions::store::Kind::Claude, "claudy", &t.mkdir("c"), None).unwrap();
    let out = stdout(&run(&t, &["ls"]));
    let line = |n: &str| out.lines().find(|l| l.contains(n)).unwrap_or_else(|| panic!("{out}")).to_string();
    assert!(line("shelly").contains(" shell "), "{out}");
    assert!(line("shelly").contains("idle"), "{out}");
    assert!(line("claudy").contains(" claude "), "{out}");
}

#[test]
fn new_kind_shell_cli() {
    let t = TestEnv::new();
    let d = t.mkdir("s");
    let o = run(&t, &["new", "s1", "--kind", "shell", "--dir", d.to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let out = stdout(&run(&t, &["ls"]));
    assert!(out.lines().any(|l| l.contains("s1") && l.contains(" shell ")), "{out}");
    let o = run(&t, &["new", "s2", "--kind", "shell", "--prompt", "x", "--dir", d.to_str().unwrap()]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("no first task"));
}

/// A PATH with tmux's folder and the system folders, but no codex.
fn tmux_only_path() -> String {
    let out = Command::new("sh").args(["-c", "command -v tmux"]).output().unwrap();
    let tmux = std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    let dir = tmux.parent().unwrap().to_path_buf();
    assert!(!dir.join("codex").exists(), "codex sits next to tmux in {}", dir.display());
    format!("{}:/usr/bin:/bin", dir.display())
}

#[test]
fn new_kind_codex_without_codex_fails_cleanly() {
    let t = TestEnv::new();
    let d = t.mkdir("c");
    let o = Command::new(env!("CARGO_BIN_EXE_sessions"))
        .args(["new", "c1", "--kind", "codex", "--dir", d.to_str().unwrap()])
        .envs(t.env.iter().cloned())
        .env("SESSIONS_CLAUDE_BIN", TestEnv::fake_claude())
        // keep tmux reachable (Homebrew puts it in /opt/homebrew/bin) but hide any codex
        .env("PATH", tmux_only_path())
        .env("HOME", t.root.path())
        .env_remove("SESSIONS_CODEX_BIN")
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("codex not found"), "{}", String::from_utf8_lossy(&o.stderr));
}
