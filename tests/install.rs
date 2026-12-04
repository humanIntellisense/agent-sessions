use sessions::install::*;
use std::path::Path;

fn dirs() -> Vec<String> {
    sessions::config::Config::default().program_search.dirs
}

#[test]
fn tmux_conf_has_ctrl_q_and_status() {
    let c = tmux_conf_contents(&sessions::config::Config::default().tmux, None);
    for line in [
        "set -g mouse off",
        "set -g history-limit 50000",
        "set -g escape-time 10",
        "set -g focus-events on",
        r##"set -g status-left "#S ""##,
        r#"set -g status-right "^Q back to sessions""#,
        "bind -n C-q detach-client",
    ] {
        assert!(c.lines().any(|l| l == line), "missing: {line}");
    }
}

#[test]
fn hooks_json_has_all_events_and_quoted_bin() {
    let v = hooks_settings_json(Path::new("/opt/my apps/sessions"), Path::new("/h/.local/state/sessions/handoffs"));
    for ev in ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "Notification", "Stop", "SessionEnd"] {
        let cmd = v["hooks"][ev][0]["hooks"][0]["command"].as_str().unwrap();
        assert_eq!(cmd, format!("'/opt/my apps/sessions' hook {ev}"));
        assert_eq!(v["hooks"][ev][0]["hooks"][0]["type"], "command");
    }
    assert_eq!(v["hooks"]["PreToolUse"][0]["matcher"], "*");
    assert!(v["hooks"]["Stop"][0].get("matcher").is_none());
}

#[test]
fn systemd_unit_keeps_processes() {
    let u = systemd_unit(Path::new("/home/u/.local/bin/sessions"));
    for l in [
        "Type=oneshot",
        "RemainAfterExit=yes",
        "KillMode=process",
        "ExecStart=/home/u/.local/bin/sessions restore --wait-network",
        "After=network-online.target",
        "Wants=network-online.target",
        "WantedBy=default.target",
    ] {
        assert!(u.lines().any(|x| x == l), "missing: {l}\n{u}");
    }
}

#[test]
fn launchd_plist_is_valid_xml_with_args() {
    let p = launchd_plist(Path::new("/Users/u/bin/sessions"));
    assert!(p.starts_with("<?xml"));
    assert!(p.contains("<string>dev.sessions.restore</string>"));
    assert!(p.contains("<string>/Users/u/bin/sessions</string>\n        <string>restore</string>\n        <string>--wait-network</string>"));
    assert!(p.contains("<key>RunAtLoad</key>\n    <true/>"));
    assert!(p.contains("<key>AbandonProcessGroup</key>\n    <true/>"));
    assert!(p.contains("/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"));
    assert!(launchd_plist(Path::new("/a&b/s")).contains("/a&amp;b/s"));
}

#[test]
fn merge_crontab_replaces_tagged_line() {
    let line = cron_line(Path::new("/home/u/bin/sessions"));
    assert_eq!(line, "@reboot /home/u/bin/sessions restore --wait-network # sessions-restore");
    let existing = "MAILTO=me\n0 * * * * backup\n@reboot /old/sessions restore # sessions-restore\n";
    let merged = merge_crontab(existing, Some(&line));
    assert_eq!(merged, format!("MAILTO=me\n0 * * * * backup\n{line}\n"));
    assert_eq!(merge_crontab(&merged, None), "MAILTO=me\n0 * * * * backup\n");
    assert_eq!(merge_crontab("", Some(&line)), format!("{line}\n"));
}

#[test]
fn os_release_hints() {
    assert_eq!(hint_for_os_release("NAME=Fedora\nID=fedora\n"), "sudo dnf install tmux");
    assert_eq!(hint_for_os_release("ID=ubuntu\nID_LIKE=debian\n"), "sudo apt install tmux");
    assert_eq!(hint_for_os_release("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"), "sudo apt install tmux");
    assert_eq!(hint_for_os_release("ID=alpine\n"), "sudo apk add tmux");
    assert_eq!(hint_for_os_release("ID=arch\n"), "sudo pacman -S tmux");
    assert_eq!(hint_for_os_release("ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n"), "sudo zypper install tmux");
    assert_eq!(hint_for_os_release("ID=void\n"), "sudo xbps-install tmux");
    assert_eq!(hint_for_os_release("ID=rocky\nID_LIKE=\"rhel centos fedora\"\n"), "sudo dnf install tmux");
    assert_eq!(hint_for_os_release("ID=weird\n"), "install tmux with your package manager");
}


#[test]
fn hooks_settings_allow_writing_handoffs() {
    let v = hooks_settings_json(Path::new("/bin/sessions"), Path::new("/h/.local/state/sessions/handoffs"));
    assert_eq!(v["permissions"]["additionalDirectories"][0], "/h/.local/state/sessions/handoffs");
    let allow: Vec<&str> = v["permissions"]["allow"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    assert!(allow.contains(&"Edit(//h/.local/state/sessions/handoffs/**)"), "{allow:?}");
    assert!(allow.contains(&"Write(//h/.local/state/sessions/handoffs/**)"), "{allow:?}");
    assert!(allow.contains(&"Read(//h/.local/state/sessions/handoffs/**)"), "{allow:?}");
}

#[cfg(unix)]
fn exe(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn find_claude_on_path_caches_it_for_boot() {
    use sessions::agent::find_program;
    let d = tempfile::tempdir().unwrap();
    let bin = d.path().join("bin");
    let home = d.path().join("home");
    let cache = d.path().join("cfg/claude-path");
    exe(&bin.join("claude"));
    let path_var = format!("/nonexistent:{}", bin.display());
    assert_eq!(find_program("claude", Some(path_var.as_ref()), &home, &cache, &dirs()), Some(bin.join("claude")));
    assert_eq!(std::fs::read_to_string(&cache).unwrap().trim(), bin.join("claude").display().to_string());
    assert_eq!(find_program("claude", Some("/usr/bin:/bin".as_ref()), &home, &cache, &dirs()), Some(bin.join("claude")));
}

#[test]
fn find_claude_falls_back_to_common_locations() {
    use sessions::agent::find_program;
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    let cache = d.path().join("cfg/claude-path");
    assert_eq!(find_program("claude", Some("/nonexistent".as_ref()), &home, &cache, &dirs()), None);
    exe(&home.join(".local/bin/claude"));
    assert_eq!(find_program("claude", Some("/nonexistent".as_ref()), &home, &cache, &dirs()), Some(home.join(".local/bin/claude")));
}

#[test]
fn login_shell_is_an_existing_program() {
    let sh = sessions::agent::login_shell();
    assert!(Path::new(&sh).is_absolute() && Path::new(&sh).exists(), "{sh}");
}

#[test]
fn codex_hook_flags_cover_all_events() {
    use sessions::install::{codex_hook_flags, CODEX_HOOK_EVENTS};
    let f = codex_hook_flags(Path::new("/opt/my apps/sessions"));
    assert_eq!(f[0], "--dangerously-bypass-hook-trust");
    assert!(f.iter().any(|x| x == "features.hooks=true"));
    assert_eq!(CODEX_HOOK_EVENTS.len(), 8);
    for ev in CODEX_HOOK_EVENTS {
        let v = f.iter().find(|x| x.starts_with(&format!("hooks.{ev}="))).unwrap_or_else(|| panic!("{ev}"));
        assert!(v.contains(&format!("hook {ev} --agent codex")), "{v}");
        assert!(v.contains("'/opt/my apps/sessions'"), "{v}");
    }
    let pre = f.iter().find(|x| x.starts_with("hooks.PreToolUse=")).unwrap();
    assert!(pre.contains(r#"matcher="*""#), "{pre}");
}

#[test]
fn install_notes_missing_codex() {
    use sessions::install::codex_install_note;
    assert_eq!(codex_install_note(None), "Note: codex not found; Codex sessions will be unavailable.");
    assert!(codex_install_note(Some(Path::new("/x/codex"))).contains("/x/codex"));
}

#[test]
fn tmux_key_conversion() {
    assert_eq!(tmux_key("ctrl+q"), Ok("C-q".to_string()));
    assert_eq!(tmux_key("ctrl+a"), Ok("C-a".to_string()));
    assert_eq!(tmux_key("Ctrl+B"), Ok("C-b".to_string()));
    assert!(tmux_key("q").is_err());
    assert!(tmux_key("ctrl+").is_err());
    assert!(tmux_key("ctrl+ab").is_err());
}

#[test]
fn tmux_conf_from_settings() {
    let mut t = sessions::config::Config::default().tmux;
    t.history_lines = 1000;
    t.mouse = true;
    t.status_bar = false;
    t.detach_key = "ctrl+t".into();
    let c = tmux_conf_contents(&t, None);
    for line in ["set -g history-limit 1000", "set -g mouse on", "set -g status off", "bind -n C-t detach-client",
                 r#"set -g status-right "^T back to sessions""#] {
        assert!(c.lines().any(|l| l == line), "missing: {line}\n{c}");
    }
    assert!(!c.contains("C-q"));
}

#[test]
fn ctrl_b_detach_key_is_rejected() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("sessions.conf");
    std::fs::write(&p, "[tmux]\ndetach_key = \"ctrl+b\"\n").unwrap();
    let l = sessions::config::load(&p).unwrap();
    assert_eq!(l.config.tmux.detach_key, "ctrl+q");
    assert!(l.warnings.iter().any(|w| w.contains("prefix")), "{:?}", l.warnings);
}

#[test]
fn bad_detach_key_is_rejected_on_load() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("sessions.conf");
    std::fs::write(&p, "[tmux]\ndetach_key = \"q\"\n").unwrap();
    let l = sessions::config::load(&p).unwrap();
    assert_eq!(l.config.tmux.detach_key, "ctrl+q");
    assert_eq!(l.warnings.len(), 1, "{:?}", l.warnings);
}

#[test]
fn detach_key_must_be_a_usable_letter() {
    for bad in ["ctrl+\\", "ctrl+;", "ctrl+\"", "ctrl+#", "ctrl+m", "ctrl+i", "ctrl+h", "ctrl+b", "ctrl+1"] {
        assert!(check_tmux_key(bad).is_err(), "{bad} accepted");
    }
    assert_eq!(check_tmux_key("ctrl+t"), Ok("C-t".into()));
    assert_eq!(check_tmux_key("Ctrl+Q"), Ok("C-q".into()));
}

#[test]
fn unreadable_file_is_defaults_with_warning() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("sessions.conf");
    std::fs::write(&p, b"[ui]\nphone_tabs = 3\n# caf\xe9\n").unwrap();
    let l = sessions::config::load(&p).unwrap();
    assert_eq!(l.config, sessions::config::Config::default());
    assert_eq!(l.warnings.len(), 1, "{:?}", l.warnings);
}

fn popup() -> TerminalPopup {
    TerminalPopup { socket: "sessions-terminal".into(), conf: "/h/my conf/terminal.tmux.conf".into(), border: "#cba6f7".into() }
}

#[test]
fn terminal_key_opens_a_popup_in_the_pane_folder() {
    let c = tmux_conf_contents(&sessions::config::Config::default().tmux, Some(&popup()));
    let bind = c.lines().find(|l| l.starts_with("bind -n C-t ")).expect(&c);
    for part in [
        r##"if -F "#{||:#{e|<:#{client_width},80},#{e|<:#{client_height},24}}" { display-popup -E -w 100% -h 100% "##,
        "} { display-popup -E -w 60% -h 60% ",
        r##"-d "#{pane_current_path}""##,
        "-b rounded",
        r##"-S "fg=#cba6f7""##,
        r##"-T " terminal · #S · ^T closes ""##,
        r##""TMUX= tmux -L sessions-terminal -f '/h/my conf/terminal.tmux.conf' new-session""##,
    ] {
        assert!(bind.contains(part), "missing {part}\n{bind}");
    }
    assert!(c.lines().any(|l| l == r#"set -g status-right "^T terminal  ^Q back to sessions""#), "{c}");
}

#[test]
fn no_terminal_binding_without_popups_or_when_it_clashes_with_detach() {
    let mut t = sessions::config::Config::default().tmux;
    let c = tmux_conf_contents(&t, None);
    assert!(!c.contains("display-popup"));
    assert!(c.lines().any(|l| l == r#"set -g status-right "^Q back to sessions""#));
    t.terminal_key = "ctrl+q".into();
    assert!(!tmux_conf_contents(&t, Some(&popup())).contains("display-popup"));
}

#[test]
fn terminal_conf_closes_on_both_keys_and_ends_with_its_client() {
    let mut t = sessions::config::Config::default().tmux;
    t.terminal_key = "ctrl+y".into();
    let c = terminal_conf_contents(&t);
    for line in ["set -g status off", "set -g prefix None", "set -g destroy-unattached on", "bind -n C-q detach-client", "bind -n C-y detach-client"] {
        assert!(c.lines().any(|l| l == line), "missing: {line}\n{c}");
    }
}

#[test]
fn popups_need_tmux_3_3() {
    use sessions::tmux::has_popups;
    for (v, ok) in [("tmux 3.8", true), ("tmux 3.3a", true), ("tmux 3.10", true), ("tmux 4.0", true), ("tmux 3.2a", false),
                    ("tmux 3.0", false), ("tmux next-3.6", true), ("tmux openbsd-7.5", true), ("tmux master", true)] {
        assert_eq!(has_popups(v), ok, "{v}");
    }
}
