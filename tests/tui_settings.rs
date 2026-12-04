mod common;
use common::TestEnv;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use sessions::config::{self, Value};
use sessions::tui::app::{Action, App, Mode};
use sessions::tui::ui;
use std::path::PathBuf;

fn key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}
fn code(c: KeyCode) -> KeyEvent {
    KeyEvent::new(c, KeyModifiers::NONE)
}
fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}
fn typed(a: &mut App, s: &str) -> Action {
    let mut last = Action::None;
    for c in s.chars() {
        last = a.on_key(key(c));
    }
    last
}

fn render(a: &App, w: u16, h: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| ui::draw(f, a, None)).unwrap();
    let buf = t.backend().buffer().clone();
    (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>().join("\n")
}

fn settings() -> App {
    let mut a = App::new(vec![], PathBuf::from("/"));
    a.on_key(ctrl('s'));
    assert!(matches!(a.mode, Mode::Settings(_)));
    a
}

fn open(a: &mut App, name: &str) -> Action {
    a.on_key(key('/'));
    typed(a, name);
    a.on_key(code(KeyCode::Enter));
    a.on_key(code(KeyCode::Enter))
}

#[test]
fn settings_lists_sections_and_values() {
    let mut a = settings();
    let s = render(&a, 45, 20);
    assert!(s.contains("settings") && s.contains("general"), "{s}");
    assert!(s.contains("recent_folders") && s.contains("20"), "{s}");
    for _ in 0..5 {
        a.on_key(code(KeyCode::Right));
    }
    let s = render(&a, 45, 20);
    assert!(s.contains("sleep") && s.contains("handoff_timeout_secs") && s.contains("300"), "{s}");
    assert!(s.contains("applies now"), "help pane: {s}");
}

#[test]
fn edit_int_emits_save() {
    let mut a = settings();
    assert_eq!(open(&mut a, "phone_tabs"), Action::None);
    let s = render(&a, 45, 20);
    assert!(s.contains("5▏"), "editor prefilled: {s}");
    a.on_key(code(KeyCode::Backspace));
    a.on_key(key('3'));
    assert_eq!(
        a.on_key(code(KeyCode::Enter)),
        Action::SaveSetting { key: "ui.phone_tabs".into(), value: Value::Int(3) }
    );
    assert!(matches!(a.mode, Mode::Settings(_)), "stays in settings");
}

#[test]
fn edit_invalid_shows_error() {
    let mut a = settings();
    open(&mut a, "phone_tabs");
    a.on_key(code(KeyCode::Backspace));
    a.on_key(key('x'));
    assert_eq!(a.on_key(code(KeyCode::Enter)), Action::None);
    let s = render(&a, 45, 20);
    assert!(s.contains("whole number"), "{s}");
    a.on_key(code(KeyCode::Esc));
    assert!(matches!(a.mode, Mode::Settings(_)), "Esc closes only the editor");
}

#[test]
fn bool_toggles() {
    let mut a = settings();
    assert_eq!(open(&mut a, "remote_control"), Action::SaveSetting { key: "claude.remote_control".into(), value: Value::Bool(false) });
}

#[test]
fn choice_cycles() {
    let mut a = settings();
    assert_eq!(open(&mut a, "colors"), Action::SaveSetting { key: "ui.colors".into(), value: Value::Text("truecolor".into()) });
}

#[test]
fn key_capture() {
    let mut a = settings();
    assert_eq!(open(&mut a, "detach_key"), Action::None);
    assert!(render(&a, 45, 20).contains("press"), "capture prompt");
    assert_eq!(a.on_key(ctrl('b')), Action::None, "Ctrl+B is tmux's prefix");
    assert!(render(&a, 45, 20).contains("prefix"), "{}", render(&a, 45, 20));
    assert_eq!(a.on_key(ctrl('t')), Action::SaveSetting { key: "tmux.detach_key".into(), value: Value::Text("ctrl+t".into()) });
}

#[test]
fn key_capture_rejects_clash() {
    let mut a = settings();
    open(&mut a, "keys.new");
    assert_eq!(a.on_key(key('d')), Action::None, "d is delete");
    assert!(render(&a, 45, 20).contains("twice"), "{}", render(&a, 45, 20));
}

#[test]
fn multiline_opens_editor() {
    let mut a = settings();
    assert_eq!(open(&mut a, "handoff_prompt"), Action::EditExternal { key: "sleep.handoff_prompt".into() });
}

#[test]
fn reset_needs_confirm() {
    let mut a = settings();
    let mut c = a.config.clone();
    c.ui.phone_tabs = 2;
    a.set_config(c);
    open(&mut a, "phone_tabs");
    a.on_key(code(KeyCode::Esc));
    assert_eq!(a.on_key(key('d')), Action::None);
    assert!(render(&a, 45, 20).contains("y/n"));
    assert_eq!(a.on_key(key('y')), Action::ResetSetting { key: "ui.phone_tabs".into() });
}

#[test]
fn changed_marker() {
    let mut a = settings();
    a.on_key(key('/'));
    typed(&mut a, "phone_tabs");
    assert!(!render(&a, 45, 20).contains('•'));
    let mut c = a.config.clone();
    c.ui.phone_tabs = 2;
    a.set_config(c);
    assert!(render(&a, 45, 20).contains('•'), "{}", render(&a, 45, 20));
}

#[test]
fn esc_leaves_settings() {
    let mut a = settings();
    a.on_key(code(KeyCode::Esc));
    assert!(matches!(a.mode, Mode::List));
}

#[test]
fn save_setting_updates_file_ctx_and_app() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    let file = ctx.paths.config_file();
    config::ensure_file(&file).unwrap();
    let mut a = settings();
    let msg = sessions::tui::save_setting(&mut ctx, &mut a, "ui.phone_tabs", Some(&Value::Int(3))).unwrap();
    assert!(msg.contains("saved"), "{msg}");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("phone_tabs = 3"));
    let i = text.lines().position(|l| l.starts_with("phone_tabs")).unwrap();
    assert!(text.lines().nth(i - 1).unwrap().starts_with('#'), "comment kept");
    assert_eq!(ctx.config.ui.phone_tabs, 3);
    assert_eq!(a.config.ui.phone_tabs, 3);
    sessions::tui::save_setting(&mut ctx, &mut a, "ui.phone_tabs", None).unwrap();
    assert_eq!(a.config.ui.phone_tabs, 5, "None resets to the default");
}

#[test]
fn hand_edit_reloads() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    let file = ctx.paths.config_file();
    config::ensure_file(&file).unwrap();
    let mut a = App::new(vec![], PathBuf::from("/"));
    let mut seen = sessions::tui::config_mtime(&ctx);
    assert!(!sessions::tui::reload_if_changed(&mut ctx, &mut a, &mut seen));
    std::thread::sleep(std::time::Duration::from_millis(20));
    let text = std::fs::read_to_string(&file).unwrap().replace("phone_tabs = 5", "phone_tabs = 2");
    std::fs::write(&file, text).unwrap();
    assert!(sessions::tui::reload_if_changed(&mut ctx, &mut a, &mut seen));
    assert_eq!(a.config.ui.phone_tabs, 2);
    assert_eq!(ctx.config.ui.phone_tabs, 2);
    assert!(a.flash.as_deref().unwrap_or("").contains("reloaded"), "{:?}", a.flash);
}


#[test]
fn broken_file_keeps_current_settings() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    let file = ctx.paths.config_file();
    config::ensure_file(&file).unwrap();
    let mut a = App::new(vec![], PathBuf::from("/"));
    sessions::tui::save_setting(&mut ctx, &mut a, "ui.phone_tabs", Some(&Value::Int(3))).unwrap();
    let mut seen = sessions::tui::config_mtime(&ctx);
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&file, std::fs::read_to_string(&file).unwrap() + "\n[ui\n").unwrap();
    assert!(sessions::tui::reload_if_changed(&mut ctx, &mut a, &mut seen));
    assert_eq!(a.config.ui.phone_tabs, 3, "a half-written file must not reset everything");
    assert_eq!(ctx.config.ui.phone_tabs, 3);
    assert!(a.flash.as_deref().unwrap_or("").contains("settings"), "{:?}", a.flash);
}

#[test]
fn unchanged_edit_is_not_saved() {
    let mut a = settings();
    let mut c = a.config.clone();
    c.claude.extra_args = vec!["--allowedTools=Bash,Edit".into()];
    a.set_config(c);
    open(&mut a, "claude.extra_args");
    assert_eq!(a.on_key(code(KeyCode::Enter)), Action::None, "Enter on an untouched value must not re-split it");
}

#[test]
fn failed_tmux_apply_is_retried_on_next_reload() {
    let t = TestEnv::new();
    let mut ctx = t.ctx();
    let file = ctx.paths.config_file();
    config::ensure_file(&file).unwrap();
    let conf = ctx.paths.tmux_conf();
    let _ = std::fs::remove_file(&conf);
    std::fs::create_dir_all(&conf).unwrap();
    let mut a = App::new(vec![], PathBuf::from("/"));
    assert!(sessions::tui::save_setting(&mut ctx, &mut a, "tmux.mouse", Some(&Value::Bool(true))).is_err());
    std::fs::remove_dir(&conf).unwrap();
    let mut seen = sessions::tui::config_mtime(&ctx);
    std::thread::sleep(std::time::Duration::from_millis(20));
    let text = std::fs::read_to_string(&file).unwrap().replace("phone_tabs = 5", "phone_tabs = 4");
    std::fs::write(&file, text).unwrap();
    assert!(sessions::tui::reload_if_changed(&mut ctx, &mut a, &mut seen));
    assert!(std::fs::read_to_string(&conf).unwrap().contains("set -g mouse on"), "tmux settings applied on retry");
}

#[test]
fn settings_window_is_sixty_percent_of_a_big_screen() {
    use ratatui::layout::Rect;
    let r = sessions::tui::settings::overlay(Rect::new(0, 0, 200, 50));
    assert_eq!(r, Rect::new(40, 10, 120, 30));
    let small = sessions::tui::settings::overlay(Rect::new(0, 0, 50, 24));
    assert_eq!((small.width, small.height), (44, 14));
    let phone = sessions::tui::settings::overlay(Rect::new(0, 0, 45, 34));
    assert_eq!((phone.x, phone.width), (0, 45), "no sliver of the list beside the window");
    let tiny = sessions::tui::settings::overlay(Rect::new(0, 0, 30, 10));
    assert_eq!(tiny, Rect::new(0, 0, 30, 10));
}

#[test]
fn settings_window_floats_over_the_list() {
    let a = settings();
    let s = render(&a, 120, 40);
    let lines: Vec<&str> = s.lines().collect();
    assert!(lines[0].contains("Session List"), "list still shows: {s}");
    assert!(lines[8].contains("╭") && lines[8].contains("settings") && lines[8].contains("Esc ✕"), "{s}");
    assert!(lines[31].contains("╰") && lines[31].contains("↵ edit"), "{s}");
    assert!(lines[lines.len() - 2].contains("attach"), "list footer still shows: {s}");
}

#[test]
fn q_and_the_settings_key_close_settings() {
    let mut a = settings();
    a.on_key(key('q'));
    assert!(matches!(a.mode, Mode::List));
    let mut a = settings();
    a.on_key(ctrl('s'));
    assert!(matches!(a.mode, Mode::List));
}

#[test]
fn q_is_typed_while_filtering_settings() {
    let mut a = settings();
    a.on_key(key('/'));
    a.on_key(key('q'));
    assert!(matches!(a.mode, Mode::Settings(_)));
    a.on_key(ctrl('s'));
    assert!(matches!(a.mode, Mode::Settings(_)));
}
