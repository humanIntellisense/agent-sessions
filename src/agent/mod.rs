mod claude;
mod codex;
mod shell;

pub use claude::claude_args;
pub use codex::codex_args;
pub use shell::shell_args;

use crate::ops::Ctx;
use crate::store::{Kind, SessionRecord};
use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub enum Launch {
    New { claude_id: String, prompt: Option<String> },
    Resume { claude_id: String },
}

pub fn shell_argv(shell: &str, args: &[String]) -> Vec<String> {
    let is_fish = Path::new(shell).file_name().is_some_and(|n| n == "fish");
    let line = if is_fish { args.iter().map(|a| fish_quote(a)).collect::<Vec<_>>().join(" ") } else { shell_words::join(args) };
    vec![shell.to_string(), "-lc".to_string(), line]
}

fn fish_quote(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

pub(crate) fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn login_shell() -> String {
    passwd_shell()
        .or_else(|| std::env::var("SHELL").ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "/bin/sh".to_string())
}

fn passwd_shell() -> Option<String> {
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

pub fn expand_home(dir: &str, home: &Path) -> PathBuf {
    match dir.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(rest) if rest.starts_with('/') => home.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(dir),
    }
}

pub fn find_program(
    name: &str,
    path_var: Option<&std::ffi::OsStr>,
    home: &Path,
    cache: &Path,
    search_dirs: &[String],
) -> Option<PathBuf> {
    if let Some(found) = path_var
        .into_iter()
        .flat_map(std::env::split_paths)
        .map(|d| d.join(name))
        .find(|p| is_executable(p))
    {
        if std::fs::read_to_string(cache).ok().as_deref().map(str::trim) != Some(&found.display().to_string()) {
            let _ = crate::fsutil::write_atomic(cache, found.display().to_string().as_bytes());
        }
        return Some(found);
    }
    if let Some(cached) = std::fs::read_to_string(cache).ok().map(|s| std::path::PathBuf::from(s.trim()))
        && is_executable(&cached) {
            return Some(cached);
        }
    search_dirs.iter().map(|d| expand_home(d, home).join(name)).find(|p| is_executable(p))
}

pub fn launch_argv(ctx: &Ctx, rec: &SessionRecord, launch: &Launch) -> Result<Vec<String>> {
    Ok(match rec.kind {
        Kind::Claude => shell_argv(
            &ctx.shell,
            &claude_args(&ctx.claude_bin, &rec.name, launch, &ctx.paths.hooks_file(), &ctx.config.claude),
        ),
        Kind::Codex => {
            let bin = ctx
                .codex_bin
                .as_deref()
                .ok_or_else(|| anyhow!("codex not found — install it or set SESSIONS_CODEX_BIN"))?;
            let hooks = crate::install::codex_hook_flags(&ctx.sessions_bin);
            shell_argv(&ctx.shell, &codex_args(bin, &hooks, &ctx.paths.handoffs_root(), launch, &ctx.config.codex))
        }
        Kind::Shell => shell_args(&ctx.shell),
    })
}
