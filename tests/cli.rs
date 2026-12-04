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
        .env("PATH", tmux_only_path())
        .env("HOME", t.root.path())
        .env_remove("SESSIONS_CODEX_BIN")
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("codex not found"), "{}", String::from_utf8_lossy(&o.stderr));
}

#[test]
fn cli_creates_config_file() {
    let t = TestEnv::new();
    let conf = t.paths.config_file();
    let o = Command::new(env!("CARGO_BIN_EXE_sessions"))
        .args(["hook", "Stop"])
        .envs(t.env.iter().cloned())
        .env_remove("SESSIONS_ID")
        .output()
        .unwrap();
    let _ = o;
    assert!(!conf.exists(), "hook must not create the settings file");
    assert!(run(&t, &["ls"]).status.success());
    assert!(conf.exists());
    assert!(std::fs::read_to_string(&conf).unwrap().contains("[sleep]"));
}

#[test]
fn bad_setting_warns_on_stderr() {
    let t = TestEnv::new();
    std::fs::write(t.paths.config_file(), "[ui]\nphone_tabs = \"five\"\n").unwrap();
    let o = run(&t, &["ls"]);
    assert!(o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("ui.phone_tabs"), "{}", String::from_utf8_lossy(&o.stderr));
}

#[test]
fn env_overrides_config() {
    let t = TestEnv::new();
    std::fs::write(t.paths.config_file(), "[claude]\nprogram = \"/nope/claude\"\n").unwrap();
    let d = t.mkdir("demo");
    let o = run(&t, &["new", "demo", "--dir", d.to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(TestEnv::wait_until(std::time::Duration::from_secs(5), || std::fs::read_dir(t.root.path().join("log"))
        .map(|d| d.count() > 0)
        .unwrap_or(false)));
}

#[test]
fn config_program_used_without_env() {
    let t = TestEnv::new();
    std::fs::write(t.paths.config_file(), format!("[claude]\nprogram = \"{}\"\n", TestEnv::fake_claude())).unwrap();
    let d = t.mkdir("demo");
    let o = Command::new(env!("CARGO_BIN_EXE_sessions"))
        .args(["new", "demo", "--dir", d.to_str().unwrap()])
        .envs(t.env.iter().cloned())
        .env_remove("SESSIONS_CLAUDE_BIN")
        .env("SESSIONS_START_GRACE_MS", "800")
        .env_remove("SESSIONS_ID")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(TestEnv::wait_until(std::time::Duration::from_secs(5), || std::fs::read_dir(t.root.path().join("log"))
        .map(|d| d.count() > 0)
        .unwrap_or(false)));
}


#[test]
fn config_path_prints_file() {
    let t = TestEnv::new();
    let o = run(&t, &["config", "path"]);
    assert!(o.status.success());
    assert_eq!(stdout(&o).trim(), t.paths.config_file().display().to_string());
}

#[test]
fn config_check_ok_and_bad() {
    let t = TestEnv::new();
    let o = run(&t, &["config", "check"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("no problems"), "{}", stdout(&o));
    std::fs::write(t.paths.config_file(), "[ui]\nphone_tabs = \"five\"\n").unwrap();
    let o = run(&t, &["config", "check"]);
    assert_eq!(o.status.code(), Some(1));
    let out = stdout(&o) + &String::from_utf8_lossy(&o.stderr);
    assert!(out.contains("ui.phone_tabs"), "{out}");
    assert_eq!(out.matches("ui.phone_tabs").count(), 1, "reported once: {out}");
}

#[test]
fn config_reset_yes_restores_defaults_and_backup() {
    let t = TestEnv::new();
    std::fs::write(t.paths.config_file(), "# mine\n[ui]\nphone_tabs = 2\n").unwrap();
    let o = run(&t, &["config", "reset", "--yes"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(std::fs::read_to_string(t.paths.config_file()).unwrap(), sessions::config::default_file());
    let bak = t.paths.config_file().with_extension("conf.bak");
    assert_eq!(std::fs::read_to_string(bak).unwrap(), "# mine\n[ui]\nphone_tabs = 2\n");
}

#[test]
fn config_reset_without_yes_needs_an_answer() {
    let t = TestEnv::new();
    std::fs::write(t.paths.config_file(), "[ui]\nphone_tabs = 2\n").unwrap();
    let o = run(&t, &["config", "reset"]);
    assert!(!o.status.success());
    assert_eq!(std::fs::read_to_string(t.paths.config_file()).unwrap(), "[ui]\nphone_tabs = 2\n");
}

#[test]
fn config_edit_runs_editor() {
    let t = TestEnv::new();
    let ed = t.root.path().join("ed.sh");
    std::fs::write(&ed, "#!/bin/sh\nsed 's/phone_tabs = 5/phone_tabs = 4/' \"$1\" > \"$1.tmp\" && mv \"$1.tmp\" \"$1\"\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&ed, std::fs::Permissions::from_mode(0o755)).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_sessions"))
        .args(["config", "edit"])
        .envs(t.env.iter().cloned())
        .env("VISUAL", &ed)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(std::fs::read_to_string(t.paths.config_file()).unwrap().contains("phone_tabs = 4"));
}

fn run_update(t: &TestEnv, src: &sessions::update::Source, args: &[&str]) -> Output {
    run_update_from(std::path::Path::new(env!("CARGO_BIN_EXE_sessions")), t, src, args)
}

fn installed_copy(t: &TestEnv) -> std::path::PathBuf {
    let bin = t.root.path().join("installed/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let exe = bin.join("sessions");
    std::fs::copy(env!("CARGO_BIN_EXE_sessions"), &exe).unwrap();
    exe
}

fn run_update_from(exe: &std::path::Path, t: &TestEnv, src: &sessions::update::Source, args: &[&str]) -> Output {
    Command::new(exe)
        .arg("update")
        .args(args)
        .envs(t.env.iter().cloned())
        .env("SESSIONS_UPDATE_LATEST", &src.latest_url)
        .env("SESSIONS_UPDATE_DOWNLOAD", &src.download_base)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn update_when_current_is_latest() {
    let t = TestEnv::new();
    let src = common::fake_release(&t.root.path().join("rel"), env!("CARGO_PKG_VERSION"), "same");
    let o = run_update(&t, &src, &[]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("is the latest version"), "{}", stdout(&o));
}

#[test]
fn update_without_terminal_only_reports() {
    let t = TestEnv::new();
    let src = common::fake_release(&t.root.path().join("rel"), "9.9.9", "new");
    let exe = installed_copy(&t);
    let before = std::fs::read(&exe).unwrap();
    let o = run_update_from(&exe, &t, &src, &[]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let out = stdout(&o);
    assert!(out.contains("→ 9.9.9") && out.contains("sessions update --yes"), "{out}");
    assert_eq!(std::fs::read(&exe).unwrap(), before);
}

#[test]
fn update_yes_replaces_an_installed_copy() {
    let t = TestEnv::new();
    let src = common::fake_release(&t.root.path().join("rel"), "9.9.9", "#!/bin/sh\necho new\n");
    let exe = installed_copy(&t);
    let o = run_update_from(&exe, &t, &src, &["--yes"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("Installed 9.9.9"), "{}", stdout(&o));
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "#!/bin/sh\necho new\n");
}

#[test]
fn update_refuses_a_source_build_before_asking() {
    let t = TestEnv::new();
    let src = common::fake_release(&t.root.path().join("rel"), "9.9.9", "new");
    let before = std::fs::read(env!("CARGO_BIN_EXE_sessions")).unwrap();
    let o = run_update(&t, &src, &[]);
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("built from source") && err.contains("cargo build --release"), "{err}");
    assert!(!stdout(&o).contains("--yes"), "{}", stdout(&o));
    assert_eq!(std::fs::read(env!("CARGO_BIN_EXE_sessions")).unwrap(), before);
}

#[test]
fn update_unreachable_fails_cleanly() {
    let t = TestEnv::new();
    let src = sessions::update::Source { latest_url: "file:///nonexistent/x/v1.0.0".into(), download_base: "file:///nonexistent".into(), ..sessions::update::Source::github() };
    let o = run_update(&t, &src, &[]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).starts_with("error:"), "{}", String::from_utf8_lossy(&o.stderr));
}
