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

/// The user's login shell: their /etc/passwd entry first (cron sets SHELL=/bin/sh), then $SHELL, then /bin/sh.
pub fn login_shell() -> String {
    let user = std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).unwrap_or_default();
    std::fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|pw| shell_from_passwd(&pw, &user))
        .or_else(|| std::env::var("SHELL").ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "/bin/sh".to_string())
}

pub fn shell_from_passwd(passwd: &str, user: &str) -> Option<String> {
    passwd
        .lines()
        .map(|l| l.split(':').collect::<Vec<_>>())
        .find(|f| f.len() >= 7 && f[0] == user)
        .map(|f| f[6].trim().to_string())
        .filter(|s| !s.is_empty())
}
