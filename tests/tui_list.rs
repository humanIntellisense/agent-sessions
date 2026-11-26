use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use sessions::ops::StartMode;
use sessions::status::State;
use sessions::tui::app::{Action, App, Mode};
use sessions::tui::ui;
use sessions::view::Row;
use std::path::PathBuf;

fn row(name: &str, state: State) -> Row {
    Row {
        name: name.into(),
        dir_short: format!("~/{name}"),
        state,
        message: (state == State::Waiting).then(|| "Allow bash: systemctl restart nginx?".to_string()),
        age: "2m".into(),
        tags: vec![],
        restore_error: None,
        tokens: None,
    }
}

fn app() -> App {
    let mut a = App::new(vec![], PathBuf::from("/home/u"));
    a.set_rows(vec![
        row("server-admin", State::Waiting),
        row("backup", State::Done),
        row("api", State::Working),
        row("old", State::Stopped),
    ]);
    a
}

fn key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}
fn code(c: KeyCode) -> KeyEvent {
    KeyEvent::new(c, KeyModifiers::NONE)
}

fn render(a: &App, w: u16, h: u16, preview: Option<&str>) -> Vec<String> {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| ui::draw(f, a, preview)).unwrap();
    let buf = t.backend().buffer().clone();
    (0..h)
        .map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect()
}

#[test]
fn keys_move_and_attach() {
    let mut a = app();
    assert_eq!(a.on_key(code(KeyCode::Enter)), Action::Attach("server-admin".into()));
    a.on_key(key('j'));
    a.on_key(code(KeyCode::Down));
    a.on_key(key('j'));
    assert_eq!(
        a.on_key(code(KeyCode::Enter)),
        Action::Start { name: "old".into(), mode: StartMode::Auto, attach: true }
    );
    a.on_key(key('j')); // clamps at the end
    a.on_key(key('k'));
    assert_eq!(a.on_key(code(KeyCode::Enter)), Action::Attach("api".into()));
}

#[test]
fn digit_attaches_nth() {
    let mut a = app();
    assert_eq!(a.on_key(key('2')), Action::Attach("backup".into()));
    assert_eq!(a.on_key(key('9')), Action::None);
}

#[test]
fn delete_requires_y() {
    let mut a = app();
    assert_eq!(a.on_key(key('d')), Action::None);
    assert!(matches!(a.mode, Mode::Confirm(_)));
    assert_eq!(a.on_key(key('n')), Action::None);
    assert!(matches!(a.mode, Mode::List));
    a.on_key(key('d'));
    assert_eq!(a.on_key(key('y')), Action::Delete("server-admin".into()));
    assert!(matches!(a.mode, Mode::List));
}

#[test]
fn sleep_all_requires_y() {
    let mut a = app();
    a.on_key(key('Z'));
    assert_eq!(a.on_key(key('y')), Action::Sleep(None));
    a.on_key(key('z'));
    assert_eq!(a.on_key(key('y')), Action::Sleep(Some(vec!["server-admin".into()])));
}

#[test]
fn start_keys_respect_state() {
    let mut a = app();
    assert_eq!(a.on_key(key('s')), Action::None);
    assert!(a.flash.as_deref().unwrap().contains("already running"));
    a.on_key(key('4'));
    for _ in 0..3 {
        a.on_key(key('j'));
    }
    assert_eq!(a.on_key(key('S')), Action::Start { name: "old".into(), mode: StartMode::Fresh, attach: false });
    assert_eq!(a.on_key(key('s')), Action::Start { name: "old".into(), mode: StartMode::Auto, attach: false });
    assert_eq!(a.on_key(key('q')), Action::Quit);
}

#[test]
fn filter_narrows_rows() {
    let mut a = app();
    a.on_key(key('/'));
    a.on_key(key('a'));
    a.on_key(key('p'));
    assert_eq!(a.visible_rows().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["api"]);
    a.on_key(code(KeyCode::Enter));
    assert!(matches!(a.mode, Mode::List));
    assert_eq!(a.on_key(code(KeyCode::Enter)), Action::Attach("api".into()));
    a.on_key(key('/'));
    a.on_key(code(KeyCode::Esc));
    assert_eq!(a.visible_rows().len(), 4);
}

#[test]
fn set_rows_keeps_selection_by_name() {
    let mut a = app();
    a.on_key(key('j'));
    a.set_rows(vec![row("new", State::Waiting), row("server-admin", State::Done), row("backup", State::Done)]);
    assert_eq!(a.on_key(code(KeyCode::Enter)), Action::Attach("backup".into()));
}

#[test]
fn render_phone_width() {
    let a = app();
    let lines = render(&a, 45, 14, None);
    let all = lines.join("\n");
    assert!(lines[0].contains("sessions") && lines[0].contains("2 need you"), "{all}");
    assert!(all.contains("⚠ server-admin"), "{all}");
    assert!(all.contains("Allow bash"), "{all}");
    assert!(all.contains("n new"), "{all}");
    assert!(!all.contains("PREVIEW"));
}

#[test]
fn render_wide_has_preview() {
    let a = app();
    let all = render(&a, 120, 30, Some("line1\nPREVIEW-TEXT")).join("\n");
    assert!(all.contains("PREVIEW-TEXT"), "{all}");
    assert!(all.contains("server-admin"));
}

#[test]
fn render_empty_list_hint() {
    let a = App::new(vec![], PathBuf::from("/"));
    let all = render(&a, 45, 10, None).join("\n");
    assert!(all.contains("press n"), "{all}");
}

#[test]
fn narrow_and_long_text_no_panic() {
    let mut a = App::new(vec![], PathBuf::from("/"));
    let mut r = row(&"x".repeat(60), State::Waiting);
    r.message = Some("m".repeat(300));
    r.tags = vec!["interrupted".into()];
    a.set_rows(vec![r, row("b", State::Asleep)]);
    for w in [20u16, 30, 45] {
        let lines = render(&a, w, 8, None);
        assert!(lines.iter().any(|l| l.contains('…')), "w={w}\n{}", lines.join("\n"));
    }
    // tiny terminal must not panic either
    render(&a, 5, 2, None);
    let mut h = app();
    h.on_key(key('?'));
    render(&h, 20, 5, None);
}

#[test]
fn help_and_confirm_render() {
    let mut a = app();
    a.on_key(key('?'));
    let all = render(&a, 60, 30, None).join("\n");
    assert!(all.contains("Ctrl+Q"), "{all}");
    a.on_key(key('x'));
    assert!(matches!(a.mode, Mode::List));
    a.on_key(key('d'));
    let all = render(&a, 45, 12, None).join("\n");
    assert!(all.contains("Delete server-admin?"), "{all}");
}

#[test]
fn quit_during_sleep_needs_confirmation() {
    let mut a = app();
    a.sleeping = true;
    assert_eq!(a.on_key(key('q')), Action::None);
    assert!(a.flash.as_deref().unwrap().contains("still sleeping"), "{:?}", a.flash);
    assert_eq!(a.on_key(key('j')), Action::None); // any other key disarms
    assert_eq!(a.on_key(key('q')), Action::None);
    assert_eq!(a.on_key(key('q')), Action::Quit);
    a.sleeping = false;
    assert_eq!(a.on_key(key('q')), Action::Quit);
}
