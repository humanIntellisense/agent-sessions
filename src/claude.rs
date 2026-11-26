use std::path::Path;

/// How to launch Claude Code for a session.
#[derive(Debug, Clone, PartialEq)]
pub enum Launch {
    /// A new conversation with a session ID we choose, optionally with a first prompt.
    New { claude_id: String, prompt: Option<String> },
    /// Resume an existing conversation.
    Resume { claude_id: String },
}

pub fn claude_args(claude_bin: &str, name: &str, launch: &Launch, hooks_file: &Path) -> Vec<String> {
    let (flag, id, prompt) = match launch {
        Launch::New { claude_id, prompt } => ("--session-id", claude_id, prompt.as_ref()),
        Launch::Resume { claude_id } => ("--resume", claude_id, None),
    };
    let mut v = vec![
        claude_bin.to_string(),
        flag.to_string(),
        id.clone(),
        "-n".to_string(),
        name.to_string(),
        "--remote-control".to_string(),
        name.to_string(),
        "--settings".to_string(),
        hooks_file.display().to_string(),
    ];
    if let Some(p) = prompt {
        // A leading space stops a prompt like "--help me" being read as an option.
        v.push(if p.starts_with('-') { format!(" {p}") } else { p.clone() });
    }
    v
}

/// Run `args` through the user's login shell so PATH (and claude) is set up as in a terminal.
pub fn shell_argv(shell: &str, args: &[String]) -> Vec<String> {
    vec![shell.to_string(), "-lc".to_string(), shell_words::join(args)]
}

/// The user's login shell from the user database (works under cron, systemd and launchd, and on
/// macOS where /etc/passwd lists no real users), then $SHELL, then /bin/sh.
pub fn login_shell() -> String {
    passwd_shell()
        .or_else(|| std::env::var("SHELL").ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "/bin/sh".to_string())
}

fn passwd_shell() -> Option<String> {
    // SAFETY: getpwuid returns a pointer into static storage or null; we copy the string out
    // immediately and never keep the pointer.
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() || (*pw).pw_shell.is_null() {
            return None;
        }
        let sh = std::ffi::CStr::from_ptr((*pw).pw_shell).to_string_lossy().into_owned();
        (!sh.is_empty()).then_some(sh)
    }
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Locate the `claude` program. Found on PATH (an interactive run) → remembered in `cache`, so a
/// boot-time restore with a minimal PATH still finds it. Then the cache, then common install spots.
pub fn find_claude(path_var: Option<&std::ffi::OsStr>, home: &Path, cache: &Path) -> Option<std::path::PathBuf> {
    if let Some(found) = path_var
        .into_iter()
        .flat_map(std::env::split_paths)
        .map(|d| d.join("claude"))
        .find(|p| is_executable(p))
    {
        if std::fs::read_to_string(cache).ok().as_deref().map(str::trim) != Some(&found.display().to_string()) {
            let _ = crate::fsutil::write_atomic(cache, found.display().to_string().as_bytes());
        }
        return Some(found);
    }
    if let Some(cached) = std::fs::read_to_string(cache).ok().map(|s| std::path::PathBuf::from(s.trim())) {
        if is_executable(&cached) {
            return Some(cached);
        }
    }
    [
        home.join(".local/bin/claude"),
        home.join(".claude/local/claude"),
        home.join(".npm-global/bin/claude"),
        "/opt/homebrew/bin/claude".into(),
        "/usr/local/bin/claude".into(),
        "/usr/bin/claude".into(),
    ]
    .into_iter()
    .find(|p| is_executable(p))
}
