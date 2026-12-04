use crate::paths::Paths;
use anyhow::{bail, Context, Result};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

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

    pub fn list_sessions(&self) -> Result<HashSet<String>> {
        Ok(self.session_activity()?.into_keys().collect())
    }

    pub fn session_activity(&self) -> Result<std::collections::HashMap<String, chrono::DateTime<chrono::Utc>>> {
        let out = self.run(&["list-sessions", "-F", "#{session_activity}\t#{session_name}"])?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            if err.contains("no server running") || err.contains("error connecting") || err.contains("No such file") {
                return Ok(Default::default());
            }
            bail!("tmux list-sessions: {}", err.trim());
        }
        Ok(String::from_utf8_lossy(&out.stdout).lines().filter_map(parse_activity).collect())
    }

    pub fn pane_commands(&self) -> Result<std::collections::HashMap<String, String>> {
        let out = self.run(&["list-panes", "-a", "-F", "#{session_name}\t#{pane_current_command}"])?;
        let mut map = std::collections::HashMap::new();
        if !out.status.success() {
            return Ok(map);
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

    pub fn attach_command(&self, name: &str) -> Command {
        let mut c = self.base();
        c.args(["attach-session", "-t", &exact(name)]);
        c
    }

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

    pub fn source_conf(&self) -> Result<()> {
        let conf = self.conf.display().to_string();
        self.run_ok(&["source-file", &conf]).map(|_| ())
    }

    pub fn root_keys_bound_by_sessions(&self) -> Result<Vec<String>> {
        let out = self.run_ok(&["list-keys", "-T", "root"])?;
        Ok(out
            .lines()
            .filter_map(|l| {
                let mut w = l.split_whitespace().skip_while(|t| *t != "root").skip(1);
                let key = w.next()?;
                let ours = match w.next()? {
                    "detach-client" => true,
                    "if-shell" => l.contains("display-popup") && l.contains("terminal"),
                    _ => false,
                };
                ours.then(|| key.to_string())
            })
            .collect())
    }

    pub fn unbind_root(&self, key: &str) -> Result<()> {
        self.run_ok(&["unbind-key", "-n", key]).map(|_| ())
    }

    pub fn kill_server(&self) {
        let _ = self.run(&["kill-server"]);
    }
}

pub fn parse_activity(line: &str) -> Option<(String, chrono::DateTime<chrono::Utc>)> {
    let (secs, name) = line.split_once('\t')?;
    let at = secs.parse().ok().and_then(|s| chrono::DateTime::from_timestamp(s, 0)).unwrap_or_default();
    Some((name.to_string(), at))
}

pub fn new_session_args(name: &str, dir: &Path, env: &[(String, String)], argv: &[String]) -> Vec<String> {
    let mut a: Vec<String> = ["new-session", "-d", "-s", name, "-c"].map(String::from).to_vec();
    a.push(dir.display().to_string());
    a.push("--".into());
    if !env.is_empty() {
        a.push("env".into());
        a.extend(env.iter().map(|(k, v)| format!("{k}={v}")));
    }
    a.extend(argv.iter().cloned());
    a
}

fn exact(name: &str) -> String {
    format!("={name}:")
}

fn pane(name: &str) -> String {
    format!("={name}:")
}

pub fn terminal_socket(socket: &str) -> String {
    format!("{socket}-terminal")
}

pub fn has_popups(version: &str) -> bool {
    let v = version.trim().rsplit(' ').next().unwrap_or("");
    let v = v.rsplit('-').next().unwrap_or(v);
    let digits = |s: &str| s.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().ok();
    let mut parts = v.split('.');
    match (parts.next().and_then(digits), parts.next().and_then(digits)) {
        (Some(major), Some(minor)) => (major, minor) >= (3, 3),
        _ => true,
    }
}

pub fn supports_popups() -> bool {
    static CACHE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHE.get_or_init(|| {
        Command::new("tmux")
            .arg("-V")
            .stdin(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .is_some_and(|o| has_popups(&String::from_utf8_lossy(&o.stdout)))
    })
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
