#![allow(dead_code)]
use sessions::paths::Paths;
use sessions::tmux::Tmux;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct TestEnv {
    pub root: tempfile::TempDir,
    pub paths: Paths,
    pub tmux: Tmux,
    pub env: Vec<(String, String)>,
}

impl TestEnv {
    pub fn new() -> TestEnv {
        let root = tempfile::tempdir().unwrap();
        let cfg = root.path().join("config");
        let state = root.path().join("state");
        let paths = Paths::from_xdg(&cfg, &state);
        std::fs::create_dir_all(&paths.config_dir).unwrap();
        std::fs::write(paths.tmux_conf(), "").unwrap();
        let socket = format!("sessions-test-{}", uuid::Uuid::new_v4().simple());
        let tmux = Tmux { socket: socket.clone(), conf: paths.tmux_conf() };
        let env = vec![
            ("XDG_CONFIG_HOME".to_string(), cfg.display().to_string()),
            ("XDG_STATE_HOME".to_string(), state.display().to_string()),
            ("SESSIONS_TMUX_SOCKET".to_string(), socket),
            ("SESSIONS_BIN".to_string(), env!("CARGO_BIN_EXE_sessions").to_string()),
            ("FAKE_LOG_DIR".to_string(), root.path().join("log").display().to_string()),
        ];
        TestEnv { root, paths, tmux, env }
    }

    pub fn fake_claude() -> String {
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake-claude.sh").to_string()
    }

    pub fn fake_codex() -> String {
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake-codex.sh").to_string()
    }

    pub fn log_path(&self, id: &str) -> PathBuf {
        self.root.path().join("log").join(format!("{id}.log"))
    }

    pub fn log(&self, id: &str) -> String {
        std::fs::read_to_string(self.log_path(id)).unwrap_or_default()
    }

    pub fn wait_until(timeout: Duration, mut f: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        f()
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        self.tmux.kill_server();
    }
}

impl TestEnv {
    pub fn ctx(&self) -> sessions::ops::Ctx {
        sessions::ops::Ctx {
            paths: self.paths.clone(),
            tmux: self.tmux.clone(),
            shell: "/bin/sh".to_string(),
            claude_bin: TestEnv::fake_claude(),
            codex_bin: Some(TestEnv::fake_codex()),
            sessions_bin: PathBuf::from(env!("CARGO_BIN_EXE_sessions")),
            start_grace: Duration::from_millis(1000),
            extra_env: self.env.clone(),
            config: sessions::config::Config::default(),
            config_warnings: Vec::new(),
        }
    }

    pub fn mkdir(&self, name: &str) -> PathBuf {
        let d = self.root.path().join("projects").join(name);
        std::fs::create_dir_all(&d).unwrap();
        d.canonicalize().unwrap()
    }
}

impl TestEnv {
    /// Argument lists of every launch of the fake for this session id, oldest first.
    pub fn launch_args(&self, id: &str) -> Vec<Vec<String>> {
        self.log(id)
            .split("---\n")
            .map(|chunk| {
                chunk
                    .lines()
                    .filter(|l| !l.starts_with("input=") && !l.starts_with("pwd="))
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .filter(|a| !a.is_empty())
            .collect()
    }
}
