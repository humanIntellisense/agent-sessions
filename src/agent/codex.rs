use super::Launch;
use std::path::Path;

/// argv for the Codex CLI. `hook_flags` wire its hooks to `sessions hook`; the hand-off folder is
/// made writable with `writable_roots` (not `--add-dir`, which makes Codex exit in untrusted folders).
pub fn codex_args(bin: &str, hook_flags: &[String], handoffs: &Path, launch: &Launch) -> Vec<String> {
    let mut v = vec![bin.to_string()];
    if let Launch::Resume { claude_id } = launch {
        v.extend(["resume".to_string(), claude_id.clone()]);
    }
    v.extend(hook_flags.iter().cloned());
    let root = serde_json::to_string(&handoffs.display().to_string()).expect("string serializes");
    v.extend(["-c".to_string(), format!("sandbox_workspace_write.writable_roots=[{root}]")]);
    if let Launch::New { prompt: Some(p), .. } = launch {
        // A leading space stops a prompt like "--help me" being read as an option.
        v.push(if p.starts_with('-') { format!(" {p}") } else { p.clone() });
    }
    v
}
