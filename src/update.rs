use anyhow::{anyhow, Context, Result};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const REPO: &str = "humanIntellisense/agent-sessions";
const CURL: [&str; 3] = ["-fsSL", "--connect-timeout", "10"];
const DOWNLOAD_SECS: u64 = 120;

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub latest_url: String,
    pub download_base: String,
    pub check_timeout: std::time::Duration,
}

impl Source {
    pub fn github() -> Source {
        Source {
            latest_url: format!("https://github.com/{REPO}/releases/latest"),
            download_base: format!("https://github.com/{REPO}/releases/download"),
            check_timeout: std::time::Duration::from_secs(20),
        }
    }

    pub fn from_env() -> Source {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let mut s = Source::github();
        if let Some(v) = var("SESSIONS_UPDATE_LATEST") {
            s.latest_url = v;
        }
        if let Some(v) = var("SESSIONS_UPDATE_DOWNLOAD") {
            s.download_base = v;
        }
        s
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Check {
    UpToDate { current: String },
    Available { current: String, latest: String },
}

pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let mut parts = s.strip_prefix('v').unwrap_or(s).split('.').map(|p| p.parse::<u64>().ok());
    let v = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(v)
}

pub fn release_page(version: &str) -> String {
    format!("https://github.com/{REPO}/releases/tag/v{version}")
}

fn curl(max_secs: u64, args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("curl")
        .args(CURL)
        .args(["--max-time", &max_secs.max(1).to_string()])
        .args(args)
        .output()
        .context("running curl (is it installed?)")?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let detail = anyhow!("{}: {}", args.last().unwrap_or(&""), if why.is_empty() { "no answer" } else { &why });
        return Err(detail.context("could not reach GitHub"));
    }
    Ok(out.stdout)
}

pub fn check(source: &Source, current: &str) -> Result<Check> {
    let url = curl(source.check_timeout.as_secs(), &["-I", "-o", "/dev/null", "-w", "%{url_effective}", &source.latest_url])?;
    let url = String::from_utf8_lossy(&url).trim().to_string();
    let tag = url.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    let latest = parse_version(tag).ok_or_else(|| anyhow!("no release version in {url}").context("no release found"))?;
    let now = parse_version(current).ok_or_else(|| anyhow!("bad current version {current}"))?;
    let current = current.to_string();
    Ok(if latest > now {
        Check::Available { current, latest: format!("{}.{}.{}", latest.0, latest.1, latest.2) }
    } else {
        Check::UpToDate { current }
    })
}

pub fn target_triple() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-musl"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        _ => None,
    }
}

fn writable(dir: &Path) -> bool {
    let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()) else { return false };
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

fn refuse(short: &str, detail: String) -> anyhow::Error {
    anyhow!(detail).context(short.to_string())
}

pub fn cargo_home(home: &Path) -> PathBuf {
    std::env::var_os("CARGO_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cargo"))
}

pub fn install_location(exe: &Path, cargo_home: &Path) -> Result<PathBuf> {
    let exe = exe.canonicalize().with_context(|| format!("finding {}", exe.display()))?;
    let cargo_bin = cargo_home.join("bin");
    let cargo_bin = cargo_bin.canonicalize().unwrap_or(cargo_bin);
    if exe.starts_with(&cargo_bin) {
        return Err(refuse(
            "installed by cargo: update with cargo",
            format!("{} was installed by cargo; run: cargo install --git https://github.com/{REPO} --force", exe.display()),
        ));
    }
    let dir = exe.parent().ok_or_else(|| anyhow!("{} has no folder", exe.display()))?;
    if dir.components().any(|c| c.as_os_str() == "target") {
        return Err(refuse(
            "built from source: rebuild with cargo",
            format!("{} is a build from source; run: cargo build --release", exe.display()),
        ));
    }
    if !writable(dir) {
        return Err(refuse(
            "no write access to the install folder",
            format!(
                "cannot write to {}; run: curl -fsSL https://raw.githubusercontent.com/{REPO}/main/install.sh | sh",
                dir.display()
            ),
        ));
    }
    Ok(exe)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub exe: PathBuf,
    pub target: &'static str,
}

pub fn preflight(exe: &Path, cargo_home: &Path) -> Result<Plan> {
    let target = target_triple().ok_or_else(|| {
        refuse(
            "no download for this system",
            format!(
                "no prebuilt binary for {} {}; run: cargo install --git https://github.com/{REPO} --force",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        )
    })?;
    Ok(Plan { exe: install_location(exe, cargo_home)?, target })
}

pub fn preflight_here() -> Result<Plan> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    preflight(&std::env::current_exe()?, &cargo_home(&home))
}

fn sha256(file: &Path) -> Result<String> {
    let run = |cmd: &str, args: &[&str]| Command::new(cmd).args(args).arg(file).output().ok().filter(|o| o.status.success());
    let out = run("sha256sum", &[])
        .or_else(|| run("shasum", &["-a", "256"]))
        .ok_or_else(|| anyhow!("neither sha256sum nor shasum is available"))?;
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .map(str::to_string)
        .ok_or_else(|| anyhow!("no checksum output"))
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn private_dir(parent: &Path) -> Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let dir = parent.join(format!("sessions-update-{}", uuid::Uuid::new_v4().simple()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

pub fn install(source: &Source, version: &str, target: &str, exe: &Path) -> Result<()> {
    let tmp = TempDir(private_dir(&std::env::temp_dir())?);
    let file = format!("sessions-{target}.tar.gz");
    let base = format!("{}/v{version}", source.download_base.trim_end_matches('/'));
    let tarball = tmp.0.join(&file);
    let sumfile = tmp.0.join(format!("{file}.sha256"));
    curl(DOWNLOAD_SECS, &["-o", &tarball.to_string_lossy(), &format!("{base}/{file}")])?;
    curl(DOWNLOAD_SECS, &["-o", &sumfile.to_string_lossy(), &format!("{base}/{file}.sha256")])?;
    let expected = std::fs::read_to_string(&sumfile)?.split_whitespace().next().unwrap_or_default().to_ascii_lowercase();
    if sha256(&tarball)?.to_ascii_lowercase() != expected {
        return Err(refuse("checksum mismatch: nothing installed", format!("{file} does not match {file}.sha256")));
    }
    let ok = Command::new("tar").arg("-xzf").arg(&tarball).arg("-C").arg(&tmp.0).status().context("running tar")?;
    if !ok.success() {
        return Err(refuse("could not unpack the download", format!("tar could not unpack {file}")));
    }
    let unpacked = tmp.0.join("sessions");
    if !unpacked.is_file() {
        return Err(refuse("the download has no sessions binary", format!("{file} has no sessions file at its top level")));
    }
    let new = exe.with_file_name("sessions.new");
    let swap = || -> Result<()> {
        std::fs::copy(&unpacked, &new).with_context(|| format!("writing {}", new.display()))?;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&new, exe).with_context(|| format!("replacing {}", exe.display()))?;
        Ok(())
    };
    swap().map_err(|e| e.context("could not replace the binary")).inspect_err(|_| {
        let _ = std::fs::remove_file(&new);
    })
}
