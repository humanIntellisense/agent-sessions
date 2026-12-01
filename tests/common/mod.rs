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

pub fn sha256(file: &std::path::Path) -> String {
    let out = std::process::Command::new("sha256sum").arg(file).output();
    let out = match out {
        Ok(o) if o.status.success() => o,
        _ => std::process::Command::new("shasum").args(["-a", "256"]).arg(file).output().unwrap(),
    };
    String::from_utf8(out.stdout).unwrap().split_whitespace().next().unwrap().to_string()
}

pub fn fake_release(dir: &std::path::Path, version: &str, body: &str) -> sessions::update::Source {
    let latest = dir.join("latest/tag").join(format!("v{version}"));
    std::fs::create_dir_all(latest.parent().unwrap()).unwrap();
    std::fs::write(&latest, "").unwrap();
    let stage = dir.join("stage");
    std::fs::create_dir_all(&stage).unwrap();
    let bin = stage.join("sessions");
    std::fs::write(&bin, body).unwrap();
    std::fs::set_permissions(&bin, <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o755)).unwrap();
    let dl = dir.join("dl").join(format!("v{version}"));
    std::fs::create_dir_all(&dl).unwrap();
    let tarball = dl.join(format!("sessions-{}.tar.gz", sessions::update::target_triple().unwrap()));
    let ok = std::process::Command::new("tar").arg("-C").arg(&stage).arg("-czf").arg(&tarball).arg("sessions").status().unwrap();
    assert!(ok.success());
    let sum = sha256(&tarball);
    std::fs::write(tarball.with_extension("gz.sha256"), format!("{sum}  {}\n", tarball.file_name().unwrap().to_string_lossy())).unwrap();
    sessions::update::Source {
        latest_url: format!("file://{}", latest.display()),
        download_base: format!("file://{}", dir.join("dl").display()),
        ..sessions::update::Source::github()
    }
}

