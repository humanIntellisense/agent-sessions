use crate::paths::Paths;
use anyhow::{bail, Context, Result};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A dedicated tmux server: `tmux -L <socket> -f <conf>`. Never the user's own tmux.
#[derive(Debug, Clone)]
pub struct Tmux {
    pub socket: String,
    pub conf: PathBuf,
}

pub const DEFAULT_SOCKET: &str = "sessions";

impl Tmux {
    pub fn from_env(paths: &Paths) -> Tmux {
        let socket = std::env::var("SESSIONS_TMUX_SOCKET")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_SOCKET.to_string());
        Tmux { socket, conf: paths.tmux_conf() }
    }

    fn base(&self) -> Command {
        let mut c = Command::new("tmux");
        c.arg("-L").arg(&self.socket).arg("-f").arg(&self.conf);
        c.env_remove("TMUX");
        c
    }

    fn run(&self, args: &[&str]) -> Result<Output> {
        let out = self
            .base()
            .args(args)
            .stdin(Stdio::null())
            .output()
            .context("running tmux")?;
        Ok(out)
    }

    fn run_ok(&self, args: &[&str]) -> Result<String> {
        let out = self.run(args)?;
        if !out.status.success() {
            bail!("tmux {}: {}", args.first().unwrap_or(&""), String::from_utf8_lossy(&out.stderr).trim());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// Names of running sessions; no server means none.
    pub fn list_sessions(&self) -> Result<HashSet<String>> {
        let out = self.run(&["list-sessions", "-F", "#{session_name}"])?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            if err.contains("no server running") || err.contains("error connecting") || err.contains("No such file") {
                return Ok(HashSet::new());
            }
            bail!("tmux list-sessions: {}", err.trim());
        }
        Ok(String::from_utf8_lossy(&out.stdout).lines().map(str::to_string).collect())
    }

    /// Foreground command of each running session's first pane (e.g. "zsh", "npm").
    pub fn pane_commands(&self) -> Result<std::collections::HashMap<String, String>> {
        let out = self.run(&["list-panes", "-a", "-F", "#{session_name}\t#{pane_current_command}"])?;
        let mut map = std::collections::HashMap::new();
        if !out.status.success() {
            return Ok(map); // no server: nothing running
        }
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some((name, cmd)) = line.split_once('\t') {
                map.entry(name.to_string()).or_insert_with(|| cmd.to_string());
            }
        }
        Ok(map)
    }

    pub fn has_session(&self, name: &str) -> bool {
        self.list_sessions().map(|s| s.contains(name)).unwrap_or(false)
    }

    pub fn new_session(&self, name: &str, dir: &Path, env: &[(String, String)], argv: &[String]) -> Result<()> {
        let out = self
            .base()
            .args(new_session_args(name, dir, env, argv))
            .stdin(Stdio::null())
            .output()
            .context("running tmux")?;
        if !out.status.success() {
            bail!("tmux new-session: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        Ok(())
    }

    pub fn kill_session(&self, name: &str) -> Result<()> {
        self.run_ok(&["kill-session", "-t", &exact(name)]).map(|_| ())
    }

    pub fn rename_session(&self, old: &str, new: &str) -> Result<()> {
        self.run_ok(&["rename-session", "-t", &exact(old), new]).map(|_| ())
    }

    pub fn send_keys(&self, name: &str, keys: &[&str]) -> Result<()> {
        let target = pane(name);
        let mut args = vec!["send-keys", "-t", target.as_str()];
        args.extend_from_slice(keys);
        self.run_ok(&args).map(|_| ())
    }

    pub fn send_literal(&self, name: &str, text: &str) -> Result<()> {
        self.run_ok(&["send-keys", "-t", &pane(name), "-l", text]).map(|_| ())
    }

    /// Paste (possibly multi-line) text as one bracketed paste when the app asks for it.
    pub fn paste_text(&self, name: &str, text: &str) -> Result<()> {
        let buffer = format!("sessions-paste-{}", uuid::Uuid::new_v4().simple());
        let mut child = self
            .base()
            .args(["load-buffer", "-b", &buffer, "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .context("running tmux load-buffer")?;
        child.stdin.take().context("stdin")?.write_all(text.as_bytes())?;
        let out = child.wait_with_output()?;
        if !out.status.success() {
            bail!("tmux load-buffer: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        self.run_ok(&["paste-buffer", "-p", "-d", "-b", &buffer, "-t", &pane(name)]).map(|_| ())
    }

    pub fn capture_pane(&self, name: &str) -> Result<String> {
        self.run_ok(&["capture-pane", "-p", "-t", &pane(name)])
    }

    /// A command that attaches the current terminal; returns when the client detaches.
    pub fn attach_command(&self, name: &str) -> Command {
        let mut c = self.base();
        c.args(["attach-session", "-t", &exact(name)]);
        c
    }

    /// Type `text` + Enter into the session without waiting (used from hooks, which must not block).
    pub fn send_line_detached(&self, name: &str, text: &str) {
        let target = pane(name);
        let _ = self
            .base()
            .args(["send-keys", "-t", &target, "-l", text, ";", "send-keys", "-t", &target, "Enter"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    /// Load tmux.conf into the running server.
    pub fn source_conf(&self) -> Result<()> {
        let conf = self.conf.display().to_string();
        self.run_ok(&["source-file", &conf]).map(|_| ())
    }

    /// Keys bound to `detach-client` in the root table of the running server.
    pub fn root_detach_keys(&self) -> Result<Vec<String>> {
        let out = self.run_ok(&["list-keys", "-T", "root"])?;
        Ok(out
            .lines()
            .filter_map(|l| {
                let mut w = l.split_whitespace().skip_while(|t| *t != "root").skip(1);
                let key = w.next()?;
                (w.next() == Some("detach-client")).then(|| key.to_string())
            })
            .collect())
    }

    /// Remove a key binding from the root table (no prefix needed).
    pub fn unbind_root(&self, key: &str) -> Result<()> {
        self.run_ok(&["unbind-key", "-n", key]).map(|_| ())
    }

    pub fn kill_server(&self) {
        let _ = self.run(&["kill-server"]);
    }
}

/// Arguments after `tmux -L … -f …` for a detached new session.
pub fn new_session_args(name: &str, dir: &Path, env: &[(String, String)], argv: &[String]) -> Vec<String> {
    let mut a: Vec<String> = ["new-session", "-d", "-s", name, "-c"].map(String::from).to_vec();
    a.push(dir.display().to_string());
    a.push("--".into());
    // `env K=V prog…` instead of `-e K=V`, which needs tmux >= 3.2.
    if !env.is_empty() {
        a.push("env".into());
        a.extend(env.iter().map(|(k, v)| format!("{k}={v}")));
    }
    a.extend(argv.iter().cloned());
    a
}

/// `=name:` matches the session name exactly (not by prefix); the trailing `:` stops tmux
/// reading a `.` in the name as a window.pane separator.
fn exact(name: &str) -> String {
    format!("={name}:")
}

/// Active pane of the exactly-named session.
fn pane(name: &str) -> String {
    format!("={name}:")
}

pub fn is_installed() -> bool {
    Command::new("tmux")
        .arg("-V")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}
