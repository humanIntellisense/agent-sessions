mod common;
use common::TestEnv;
use sessions::agent::{claude_args, codex_args, find_program, launch_argv, shell_args, shell_argv, Launch};
use sessions::store::{Kind, SessionRecord};
use std::path::{Path, PathBuf};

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
    let expected = shell_argv(&ctx.shell, &claude_args(&ctx.claude_bin, "n", &launch, &ctx.paths.hooks_file()));
    assert_eq!(launch_argv(&ctx, &rec(Kind::Claude), &launch).unwrap(), expected);
}

#[test]
fn codex_new_args() {
    let h = Path::new("/state/handoffs");
    let new = |p: &str| Launch::New { claude_id: String::new(), prompt: Some(p.into()) };
    assert_eq!(codex_args("codex", &[], h, &new("fix it")), ["codex", "-c", &roots(h), "fix it"]);
    assert_eq!(codex_args("codex", &[], h, &new("-x")).last().unwrap(), " -x");
    let bare = Launch::New { claude_id: String::new(), prompt: None };
    assert_eq!(codex_args("codex", &[], h, &bare), ["codex", "-c", &roots(h)]);
}

#[test]
fn codex_resume_args() {
    let h = Path::new("/state/handoffs");
    let flags = vec!["--x".to_string()];
    assert_eq!(
        codex_args("codex", &flags, h, &Launch::Resume { claude_id: "ID".into() }),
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
    assert_eq!(find_program("codex", Some(pv.as_ref()), &home, &cache), Some(bin.join("codex")));
    assert_eq!(find_program("codex", Some("/usr/bin:/bin".as_ref()), &home, &cache), Some(bin.join("codex")));
    assert_eq!(find_program("nope-prog", Some(pv.as_ref()), &home, &d.path().join("c2")), None);
}
