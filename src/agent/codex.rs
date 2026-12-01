use super::Launch;
use std::path::Path;

pub fn codex_args(bin: &str, hook_flags: &[String], handoffs: &Path, launch: &Launch, opts: &crate::config::Codex) -> Vec<String> {
    let mut v = vec![bin.to_string()];
    if let Launch::Resume { claude_id } = launch {
        v.extend(["resume".to_string(), claude_id.clone()]);
    }
    v.extend(hook_flags.iter().cloned());
    if opts.writable_handoffs {
        let root = super::toml_string(&handoffs.display().to_string());
        v.extend(["-c".to_string(), format!("sandbox_workspace_write.writable_roots=[{root}]")]);
    }
    v.extend(opts.extra_args.iter().cloned());
    if let Launch::New { prompt: Some(p), .. } = launch {
        v.push(if p.starts_with('-') { format!(" {p}") } else { p.clone() });
    }
    v
}
