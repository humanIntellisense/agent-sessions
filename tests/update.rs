mod common;
use common::fake_release;
use sessions::update::{check, install, install_location, parse_version, target_triple, Check, Source};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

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
    let src = Source { latest_url: "file:///nonexistent/latest/tag/v1.0.0".into(), download_base: "file:///nonexistent".into(), ..sessions::update::Source::github() };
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
    let err = install_location(&cargo.join("sessions"), &home.join(".cargo")).unwrap_err();
    assert!(format!("{err:#}").contains("cargo install"), "{err:#}");
    let build = d.path().join("proj/target/release");
    std::fs::create_dir_all(&build).unwrap();
    std::fs::write(build.join("sessions"), "x").unwrap();
    assert!(install_location(&build.join("sessions"), &home.join(".cargo")).is_err());
    let exe = old_binary(d.path());
    assert_eq!(install_location(&exe, &home.join(".cargo")).unwrap(), exe.canonicalize().unwrap());
}

#[test]
fn private_temp_dir_is_owner_only_and_unique() {
    let d = tempfile::tempdir().unwrap();
    let a = sessions::update::private_dir(d.path()).unwrap();
    let b = sessions::update::private_dir(d.path()).unwrap();
    assert_ne!(a, b);
    assert_eq!(std::fs::metadata(&a).unwrap().permissions().mode() & 0o777, 0o700);
}

#[test]
fn check_gives_up_on_a_stalled_server() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let held: Vec<_> = listener.incoming().take(1).collect();
        std::thread::sleep(std::time::Duration::from_secs(30));
        drop(held);
    });
    let src = Source {
        latest_url: format!("http://127.0.0.1:{port}/releases/latest"),
        check_timeout: std::time::Duration::from_secs(1),
        ..Source::github()
    };
    let began = std::time::Instant::now();
    assert!(check(&src, "0.4.7").is_err());
    assert!(began.elapsed() < std::time::Duration::from_secs(5), "{:?}", began.elapsed());
}

#[test]
fn install_location_refuses_a_custom_cargo_home() {
    let d = tempfile::tempdir().unwrap();
    let cargo_home = d.path().join("rust/cargo");
    std::fs::create_dir_all(cargo_home.join("bin")).unwrap();
    std::fs::write(cargo_home.join("bin/sessions"), "x").unwrap();
    assert!(install_location(&cargo_home.join("bin/sessions"), &cargo_home).is_err());
}

#[test]
fn refusals_have_a_short_headline_and_a_full_detail() {
    let d = tempfile::tempdir().unwrap();
    let cargo_home = d.path().join(".cargo");
    std::fs::create_dir_all(cargo_home.join("bin")).unwrap();
    std::fs::write(cargo_home.join("bin/sessions"), "x").unwrap();
    let err = install_location(&cargo_home.join("bin/sessions"), &cargo_home).unwrap_err();
    assert!(err.to_string().chars().count() <= 40, "{err}");
    assert!(format!("{err:#}").contains("cargo install --git"), "{err:#}");
}

#[test]
fn unreachable_headline_is_short() {
    let src = Source { latest_url: "file:///nonexistent/latest".into(), ..Source::github() };
    let err = check(&src, "0.4.7").unwrap_err();
    assert_eq!(err.to_string(), "could not reach GitHub");
    assert!(format!("{err:#}").contains("/nonexistent/latest"), "{err:#}");
}

#[test]
fn upper_case_checksum_is_accepted() {
    let d = tempfile::tempdir().unwrap();
    let src = fake_release(d.path(), "9.9.9", "new");
    let sum = d.path().join("dl/v9.9.9").join(format!("sessions-{}.tar.gz.sha256", target_triple().unwrap()));
    let text = std::fs::read_to_string(&sum).unwrap();
    let (hash, rest) = text.split_once(' ').unwrap();
    std::fs::write(&sum, format!("{} {rest}", hash.to_ascii_uppercase())).unwrap();
    let exe = old_binary(d.path());
    install(&src, "9.9.9", target_triple().unwrap(), &exe).unwrap();
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
}

#[test]
fn tarball_without_binary_says_so() {
    let d = tempfile::tempdir().unwrap();
    let src = fake_release(d.path(), "9.9.9", "new");
    let dl = d.path().join("dl/v9.9.9");
    let tarball = dl.join(format!("sessions-{}.tar.gz", target_triple().unwrap()));
    let stage = d.path().join("other");
    std::fs::create_dir_all(&stage).unwrap();
    std::fs::write(stage.join("README"), "x").unwrap();
    assert!(std::process::Command::new("tar").arg("-C").arg(&stage).arg("-czf").arg(&tarball).arg("README").status().unwrap().success());
    let out = std::process::Command::new("sha256sum").arg(&tarball).output().unwrap();
    let hash = String::from_utf8_lossy(&out.stdout).split_whitespace().next().unwrap().to_string();
    std::fs::write(tarball.with_extension("gz.sha256"), format!("{hash}  x\n")).unwrap();
    let exe = old_binary(d.path());
    let err = install(&src, "9.9.9", target_triple().unwrap(), &exe).unwrap_err();
    assert_eq!(err.to_string(), "the download has no sessions binary");
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "old");
}
