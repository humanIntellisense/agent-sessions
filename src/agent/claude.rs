use super::Launch;
use std::path::Path;

pub fn claude_args(claude_bin: &str, name: &str, launch: &Launch, hooks_file: &Path, opts: &crate::config::Claude) -> Vec<String> {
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
    ];
    if opts.remote_control {
        v.extend(["--remote-control".to_string(), name.to_string()]);
    }
    v.extend(["--settings".to_string(), hooks_file.display().to_string()]);
    v.extend(opts.extra_args.iter().cloned());
    if let Some(p) = prompt {
        // A leading space stops a prompt like "--help me" being read as an option.
        v.push(if p.starts_with('-') { format!(" {p}") } else { p.clone() });
    }
    v
}
