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
        v.push(p.clone());
    }
    v
}

/// Run `args` through the user's login shell so PATH (and claude) is set up as in a terminal.
pub fn shell_argv(shell: &str, args: &[String]) -> Vec<String> {
    vec![shell.to_string(), "-lc".to_string(), shell_words::join(args)]
}

pub fn login_shell() -> String {
    std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".to_string())
}
