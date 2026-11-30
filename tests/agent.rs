mod common;
use common::TestEnv;
use sessions::agent::{claude_args, codex_args, find_program, launch_argv, shell_args, shell_argv, Launch};
use sessions::store::{Kind, SessionRecord};
use std::path::{Path, PathBuf};

fn cx() -> sessions::config::Codex {
    sessions::config::Config::default().codex
}

fn dirs() -> Vec<String> {
    sessions::config::Config::default().program_search.dirs
}

fn rec(kind: Kind) -> SessionRecord {
    SessionRecord {
        id: "id1".into(),
        name: "n".into(),
        dir: PathBuf::from("/tmp"),
        kind,
        agent_session_id: "ID".into(),
        created_at: chrono::Utc::now(),
        last_restore_error: None,
        sleep: None,
        pending_rename: None,
        started: true,
    }
}

fn roots(h: &Path) -> String {
    format!("sandbox_workspace_write.writable_roots=[\"{}\"]", h.display())
}

#[test]
fn claude_argv_unchanged() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let launch = Launch::Resume { claude_id: "ID".into() };
    let expected = shell_argv(&ctx.shell, &claude_args(&ctx.claude_bin, "n", &launch, &ctx.paths.hooks_file(), &ctx.config.claude));
    assert_eq!(launch_argv(&ctx, &rec(Kind::Claude), &launch).unwrap(), expected);
}

#[test]
fn codex_new_args() {
    let h = Path::new("/state/handoffs");
    let new = |p: &str| Launch::New { claude_id: String::new(), prompt: Some(p.into()) };
    assert_eq!(codex_args("codex", &[], h, &new("fix it"), &cx()), ["codex", "-c", &roots(h), "fix it"]);
    assert_eq!(codex_args("codex", &[], h, &new("-x"), &cx()).last().unwrap(), " -x");
    let bare = Launch::New { claude_id: String::new(), prompt: None };
    assert_eq!(codex_args("codex", &[], h, &bare, &cx()), ["codex", "-c", &roots(h)]);
}

#[test]
fn codex_resume_args() {
    let h = Path::new("/state/handoffs");
    let flags = vec!["--x".to_string()];
    assert_eq!(
        codex_args("codex", &flags, h, &Launch::Resume { claude_id: "ID".into() }, &cx()),
        ["codex", "resume", "ID", "--x", "-c", &roots(h)]
    );
}

#[test]
fn shell_args_login() {
    assert_eq!(shell_args("/usr/bin/zsh"), ["/usr/bin/zsh", "-l"]);
}

#[test]
fn shell_launch_is_not_wrapped() {
    let t = TestEnv::new();
    let ctx = t.ctx();
    let l = Launch::New { claude_id: String::new(), prompt: None };
    assert_eq!(launch_argv(&ctx, &rec(Kind::Shell), &l).unwrap(), ["/bin/sh", "-l"]);
}

#[test]
fn codex_launch_without_codex_errors() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ctx.codex_bin = None;
    let l = Launch::New { claude_id: String::new(), prompt: None };
    let err = launch_argv(&ctx, &rec(Kind::Codex), &l).unwrap_err();
    assert!(format!("{err:#}").contains("codex not found"));
}

#[test]
fn find_program_uses_path_then_cache() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let bin = d.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("codex"), "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(bin.join("codex"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = d.path().join("home");
    let cache = d.path().join("cfg/codex-path");
    let pv = bin.display().to_string();
    assert_eq!(find_program("codex", Some(pv.as_ref()), &home, &cache, &dirs()), Some(bin.join("codex")));
    assert_eq!(find_program("codex", Some("/usr/bin:/bin".as_ref()), &home, &cache, &dirs()), Some(bin.join("codex")));
    assert_eq!(find_program("nope-prog", Some(pv.as_ref()), &home, &d.path().join("c2"), &dirs()), None);
}

#[test]
fn fish_gets_fish_quoting() {
    let args = vec!["a b".to_string(), "it's".to_string(), r"c\d".to_string()];
    assert_eq!(shell_argv("/usr/bin/fish", &args), ["/usr/bin/fish", "-lc", r"'a b' 'it\'s' 'c\\d'"]);
    // POSIX shells keep POSIX quoting
    assert_eq!(shell_argv("/bin/zsh", &args)[2], shell_words::join(&args));
}

#[test]
fn toml_values_escape_control_chars() {
    let h = Path::new("/odd\u{7f}dir\"x\\y");
    let v = codex_args("codex", &[], h, &Launch::Resume { claude_id: "ID".into() }, &cx());
    let roots = v.last().unwrap();
    assert!(roots.contains(r"\u007f"), "{roots}");
    assert!(roots.contains(r#"\"x\\y"#), "{roots}");
    assert!(!roots.contains('\u{7f}'), "{roots}");
}

#[test]
fn locate_codex_override_then_path() {
    use sessions::ops::locate_codex;
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let paths = sessions::paths::Paths::from_xdg(&d.path().join("c"), &d.path().join("s"));
    let home = d.path().join("home");
    assert_eq!(locate_codex(Some("/x/codex".into()), None, &home, &paths, &Config::default()).as_deref(), Some("/x/codex"));
    assert_eq!(locate_codex(Some(String::new()), Some("/nonexistent".as_ref()), &home, &paths, &Config::default()), None);
    let bin = d.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("codex"), "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(bin.join("codex"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let pv = bin.display().to_string();
    assert_eq!(locate_codex(None, Some(pv.as_ref()), &home, &paths, &Config::default()), Some(bin.join("codex").display().to_string()));
}

// ---- settings (config Task 3) ----
use sessions::config::Config;

#[test]
fn remote_control_off_drops_flag() {
    let mut c = Config::default().claude;
    let launch = Launch::Resume { claude_id: "ID".into() };
    let on = claude_args("claude", "n", &launch, Path::new("/h.json"), &c);
    assert!(on.contains(&"--remote-control".to_string()));
    c.remote_control = false;
    let off = claude_args("claude", "n", &launch, Path::new("/h.json"), &c);
    assert!(!off.contains(&"--remote-control".to_string()), "{off:?}");
    assert_eq!(off.len(), on.len() - 2, "flag and its name argument both dropped");
}

#[test]
fn extra_args_before_prompt() {
    let new = Launch::New { claude_id: "ID".into(), prompt: Some("do it".into()) };
    let mut c = Config::default();
    c.claude.extra_args = vec!["--model".into(), "opus".into()];
    let v = claude_args("claude", "n", &new, Path::new("/h.json"), &c.claude);
    assert_eq!(&v[v.len() - 3..], ["--model", "opus", "do it"]);
    c.codex.extra_args = vec!["--model".into(), "gpt".into()];
    let v = codex_args("codex", &[], Path::new("/h"), &new, &c.codex);
    assert_eq!(&v[v.len() - 3..], ["--model", "gpt", "do it"]);
}

#[test]
fn codex_writable_handoffs_off() {
    let mut c = Config::default().codex;
    c.writable_handoffs = false;
    let v = codex_args("codex", &[], Path::new("/h"), &Launch::Resume { claude_id: "X".into() }, &c);
    assert!(!v.iter().any(|a| a.contains("writable_roots")), "{v:?}");
}

#[test]
fn search_dirs_from_config() {
    let home = tempfile::tempdir().unwrap();
    let tools = home.path().join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    let bin = tools.join("zzprog");
    std::fs::write(&bin, "#!/bin/sh\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cache = home.path().join("cache");
    assert_eq!(find_program("zzprog", None, home.path(), &cache, &[]), None);
    assert_eq!(find_program("zzprog", None, home.path(), &cache, &["~/tools".to_string()]), Some(bin));
}

#[test]
fn shell_program_setting_used() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    ctx.shell = "/bin/bash".into();
    assert_eq!(launch_argv(&ctx, &rec(Kind::Shell), &Launch::Resume { claude_id: String::new() }).unwrap()[0], "/bin/bash");
}
