use sessions::update::{check, install, install_location, parse_version, target_triple, Check, Source};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn sha256(file: &Path) -> String {
    let out = Command::new("sha256sum").arg(file).output();
    let out = match out {
        Ok(o) if o.status.success() => o,
        _ => Command::new("shasum").args(["-a", "256"]).arg(file).output().unwrap(),
    };
    String::from_utf8(out.stdout).unwrap().split_whitespace().next().unwrap().to_string()
}

fn fake_release(dir: &Path, version: &str, body: &str) -> Source {
    let latest = dir.join("latest/tag").join(format!("v{version}"));
    std::fs::create_dir_all(latest.parent().unwrap()).unwrap();
    std::fs::write(&latest, "").unwrap();
    let stage = dir.join("stage");
    std::fs::create_dir_all(&stage).unwrap();
    let bin = stage.join("sessions");
    std::fs::write(&bin, body).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let dl = dir.join("dl").join(format!("v{version}"));
    std::fs::create_dir_all(&dl).unwrap();
    let tarball = dl.join(format!("sessions-{}.tar.gz", target_triple().unwrap()));
    let ok = Command::new("tar").arg("-C").arg(&stage).arg("-czf").arg(&tarball).arg("sessions").status().unwrap();
    assert!(ok.success());
    let sum = sha256(&tarball);
    std::fs::write(tarball.with_extension("gz.sha256"), format!("{sum}  {}\n", tarball.file_name().unwrap().to_string_lossy())).unwrap();
    Source {
        latest_url: format!("file://{}", latest.display()),
        download_base: format!("file://{}", dir.join("dl").display()),
    }
}

fn old_binary(dir: &Path) -> std::path::PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let exe = bin.join("sessions");
    std::fs::write(&exe, "old").unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    exe
}

#[test]
fn parse_version_accepts_v_prefix() {
    assert_eq!(parse_version("v0.4.8"), Some((0, 4, 8)));
    assert_eq!(parse_version("0.10.0"), Some((0, 10, 0)));
    assert_eq!(parse_version("x"), None);
}

#[test]
fn check_reports_available() {
    let d = tempfile::tempdir().unwrap();
    let src = fake_release(d.path(), "9.9.9", "new");
    assert_eq!(
        check(&src, "0.4.7").unwrap(),
        Check::Available { current: "0.4.7".into(), latest: "9.9.9".into() }
    );
}

#[test]
fn check_reports_up_to_date() {
    let d = tempfile::tempdir().unwrap();
    let src = fake_release(d.path(), "0.4.7", "same");
    assert_eq!(check(&src, "0.4.7").unwrap(), Check::UpToDate { current: "0.4.7".into() });
}

#[test]
fn newer_local_version_is_up_to_date() {
    let d = tempfile::tempdir().unwrap();
    let src = fake_release(d.path(), "0.4.7", "older");
    assert_eq!(check(&src, "0.5.0").unwrap(), Check::UpToDate { current: "0.5.0".into() });
}

#[test]
fn check_with_unreachable_source_errors() {
    let src = Source { latest_url: "file:///nonexistent/latest/tag/v1.0.0".into(), download_base: "file:///nonexistent".into() };
    assert!(check(&src, "0.4.7").is_err());
}

#[test]
fn install_replaces_binary() {
    let d = tempfile::tempdir().unwrap();
    let src = fake_release(d.path(), "9.9.9", "#!/bin/sh\necho new\n");
    let exe = old_binary(d.path());
    install(&src, "9.9.9", target_triple().unwrap(), &exe).unwrap();
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "#!/bin/sh\necho new\n");
    assert_ne!(std::fs::metadata(&exe).unwrap().permissions().mode() & 0o111, 0);
    assert!(!exe.with_file_name("sessions.new").exists());
}

#[test]
fn bad_checksum_keeps_old_binary() {
    let d = tempfile::tempdir().unwrap();
    let src = fake_release(d.path(), "9.9.9", "new");
    let sum = d.path().join("dl/v9.9.9").join(format!("sessions-{}.tar.gz.sha256", target_triple().unwrap()));
    std::fs::write(&sum, format!("{}  x\n", "0".repeat(64))).unwrap();
    let exe = old_binary(d.path());
    let err = install(&src, "9.9.9", target_triple().unwrap(), &exe).unwrap_err();
    assert!(format!("{err:#}").contains("checksum"), "{err:#}");
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "old");
    assert!(!exe.with_file_name("sessions.new").exists());
}

#[test]
fn install_location_refuses_cargo_and_build_dirs() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    let cargo = home.join(".cargo/bin");
    std::fs::create_dir_all(&cargo).unwrap();
    std::fs::write(cargo.join("sessions"), "x").unwrap();
    let err = install_location(&cargo.join("sessions"), &home).unwrap_err();
    assert!(format!("{err:#}").contains("cargo install"), "{err:#}");
    let build = d.path().join("proj/target/release");
    std::fs::create_dir_all(&build).unwrap();
    std::fs::write(build.join("sessions"), "x").unwrap();
    assert!(install_location(&build.join("sessions"), &home).is_err());
    let exe = old_binary(d.path());
    assert_eq!(install_location(&exe, &home).unwrap(), exe.canonicalize().unwrap());
}
