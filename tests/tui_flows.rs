use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use sessions::status::State;
use sessions::tui::app::{Action, App, Mode};
use sessions::tui::input::{complete_path, LineInput};
use sessions::tui::newflow::{FlowResult, NewFlow};
use sessions::tui::ui;
use sessions::store::Kind;
use sessions::view::Row;
use std::path::{Path, PathBuf};

fn key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}
fn code(c: KeyCode) -> KeyEvent {
    KeyEvent::new(c, KeyModifiers::NONE)
}
fn typ(f: &mut NewFlow, s: &str, names: &[String]) {
    for c in s.chars() {
        assert_eq!(f.on_key(key(c), names), FlowResult::Continue);
    }
}
fn start(recent: &[PathBuf], cwd: &Path) -> NewFlow {
    let mut f = NewFlow::start(recent, cwd, Kind::Claude, true);
    assert_eq!(f.on_key(code(KeyCode::Enter), &[]), FlowResult::Continue);
    f
}
fn clear(f: &mut NewFlow) {
    for _ in 0..200 {
        f.on_key(code(KeyCode::Backspace), &[]);
    }
}

fn screen(app: &App, w: u16, h: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| ui::draw(f, app, None)).unwrap();
    let buf = t.backend().buffer().clone();
    (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>().join("\n")
}

#[test]
fn line_input_editing() {
    let mut i = LineInput::new("ab");
    i.handle_key(code(KeyCode::Left));
    i.handle_key(key('X'));
    assert_eq!(i.text, "aXb");
    i.handle_key(code(KeyCode::Home));
    i.handle_key(code(KeyCode::Delete));
    assert_eq!(i.text, "Xb");
    i.handle_key(code(KeyCode::End));
    i.handle_key(code(KeyCode::Backspace));
    assert_eq!(i.text, "X");
    i.handle_key(key('é'));
    i.handle_key(code(KeyCode::Backspace));
    assert_eq!(i.text, "X");
    assert!(!i.handle_key(code(KeyCode::F(5))));
}

#[test]
fn complete_path_unique_and_common_prefix() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    for n in ["alpha", "alpine", "beta", ".hidden"] {
        std::fs::create_dir(root.join(n)).unwrap();
    }
    std::fs::write(root.join("bfile"), "").unwrap();
    let r = root.display().to_string();
    let text = |i: &str, h: &Path| complete_path(i, h).text;
    assert_eq!(text(&format!("{r}/b"), Path::new("/")), Some(format!("{r}/beta/")));
    assert_eq!(text(&format!("{r}/al"), Path::new("/")), Some(format!("{r}/alp")));
    assert_eq!(text(&format!("{r}/alp"), Path::new("/")), None);
    assert_eq!(text(&format!("{r}/zz"), Path::new("/")), None);
    assert_eq!(text(&format!("{r}/.h"), Path::new("/")), Some(format!("{r}/.hidden/")));
    assert_eq!(text("~/be", &root), Some(format!("{r}/beta/")));
}

#[test]
fn complete_path_ignores_case() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    for n in ["Documents", "Downloads", "docs"] {
        std::fs::create_dir(root.join(n)).unwrap();
    }
    let r = root.display().to_string();
    let c = complete_path(&format!("{r}/docu"), Path::new("/"));
    assert_eq!(c.text, Some(format!("{r}/Documents/")), "takes the folder's own spelling");
    let c = complete_path(&format!("{r}/DO"), Path::new("/"));
    assert_eq!(c.candidates, ["docs", "Documents", "Downloads"]);
    assert_eq!(c.text, None, "no longer common prefix than what was typed");
    let c = complete_path(&format!("{r}/dow"), Path::new("/"));
    assert_eq!(c.text, Some(format!("{r}/Downloads/")));
}

#[test]
fn complete_path_lists_all_after_slash() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    for n in ["b", "a", ".git"] {
        std::fs::create_dir(root.join(n)).unwrap();
    }
    std::fs::write(root.join("file"), "").unwrap();
    let c = complete_path(&format!("{}/", root.display()), Path::new("/"));
    assert_eq!(c.text, None);
    assert_eq!(c.candidates, ["a", "b"], "folders only, hidden ones left out");
}

#[test]
fn folder_tab_shows_candidates_and_arrows_pick_one() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    for n in ["one", "two"] {
        std::fs::create_dir(root.join(n)).unwrap();
    }
    let mut f = start(&[], &root);
    clear(&mut f);
    typ(&mut f, &format!("{}/", root.display()), &[]);
    f.on_key(code(KeyCode::Tab), &[]);
    match &f {
        NewFlow::Folder { candidates, .. } => assert_eq!(candidates, &["one", "two"]),
        other => panic!("{other:?}"),
    }
    f.on_key(code(KeyCode::Down), &[]);
    f.on_key(code(KeyCode::Down), &[]);
    assert_eq!(f.on_key(code(KeyCode::Enter), &[]), FlowResult::Continue);
    match &f {
        NewFlow::Folder { input, candidates, .. } => {
            assert_eq!(input.text, format!("{}/two/", root.display()));
            assert!(candidates.is_empty());
        }
        other => panic!("{other:?}"),
    }
    f.on_key(code(KeyCode::Tab), &[]);
    f.on_key(key('x'), &[]);
    assert!(matches!(&f, NewFlow::Folder { candidates, .. } if candidates.is_empty()));
}

#[test]
fn folder_candidates_render() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    for n in ["Alpha", "beta"] {
        std::fs::create_dir(root.join(n)).unwrap();
    }
    let mut app = App::new(vec![], root.clone());
    app.on_key(key('n'));
    app.on_key(code(KeyCode::Enter));
    app.on_key(key('/'));
    app.on_key(code(KeyCode::Tab));
    let s = screen(&app, 45, 14);
    assert!(s.contains("Alpha") && s.contains("beta"), "{s}");
}

#[test]
fn new_flow_recent_then_name_then_prompt() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let a = root.join("infra");
    let b = root.join("My Blog");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let mut f = start(&[a.clone(), b.clone()], Path::new("/"));
    assert_eq!(f.on_key(code(KeyCode::Down), &[]), FlowResult::Continue);
    assert_eq!(f.on_key(code(KeyCode::Enter), &[]), FlowResult::Continue);
    match &f {
        NewFlow::Name { dir, input, .. } => {
            assert_eq!(dir, &b);
            assert_eq!(input.text, "My-Blog");
        }
        other => panic!("{other:?}"),
    }
    f.on_key(code(KeyCode::Enter), &[]);
    assert!(matches!(f, NewFlow::Prompt { .. }));
    typ(&mut f, "do x", &[]);
    assert_eq!(
        f.on_key(code(KeyCode::Enter), &[]),
        FlowResult::Create { kind: Kind::Claude, dir: b.clone(), name: "My-Blog".into(), prompt: Some("do x".into()) }
    );
}

#[test]
fn new_flow_digit_picks_recent_and_empty_prompt_is_none() {
    let d = tempfile::tempdir().unwrap();
    let a = d.path().join("infra");
    std::fs::create_dir_all(&a).unwrap();
    let mut f = start(std::slice::from_ref(&a), Path::new("/"));
    f.on_key(key('1'), &[]);
    assert!(matches!(f, NewFlow::Name { .. }));
    f.on_key(code(KeyCode::Enter), &[]);
    assert_eq!(
        f.on_key(code(KeyCode::Enter), &[]),
        FlowResult::Create { kind: Kind::Claude, dir: a, name: "infra".into(), prompt: None }
    );
}

#[test]
fn new_flow_typed_path_wins() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let a = root.join("a");
    let typed = root.join("typed");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&typed).unwrap();
    let mut f = start(&[a], Path::new("/"));
    typ(&mut f, &typed.display().to_string(), &[]);
    f.on_key(code(KeyCode::Enter), &[]);
    match &f {
        NewFlow::Name { dir, .. } => assert_eq!(dir, &typed),
        other => panic!("{other:?}"),
    }
}

#[test]
fn new_flow_no_recent_prefills_cwd_and_rejects_missing() {
    let d = tempfile::tempdir().unwrap();
    let mut f = start(&[], d.path());
    match &f {
        NewFlow::Folder { input, .. } => assert_eq!(input.text, d.path().display().to_string()),
        other => panic!("{other:?}"),
    }
    clear(&mut f);
    typ(&mut f, "/definitely/not/here", &[]);
    f.on_key(code(KeyCode::Enter), &[]);
    match &f {
        NewFlow::Folder { error, .. } => assert!(error.as_deref().unwrap().contains("not a folder")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn new_flow_esc_goes_back_then_cancels() {
    let d = tempfile::tempdir().unwrap();
    let mut f = start(&[d.path().to_path_buf()], Path::new("/"));
    f.on_key(code(KeyCode::Enter), &[]);
    f.on_key(code(KeyCode::Enter), &[]);
    assert!(matches!(f, NewFlow::Prompt { .. }));
    assert_eq!(f.on_key(code(KeyCode::Esc), &[]), FlowResult::Continue);
    assert!(matches!(f, NewFlow::Name { .. }));
    assert_eq!(f.on_key(code(KeyCode::Esc), &[]), FlowResult::Continue);
    assert!(matches!(f, NewFlow::Folder { .. }));
    assert_eq!(f.on_key(code(KeyCode::Esc), &[]), FlowResult::Continue);
    assert!(matches!(f, NewFlow::Type { .. }));
    assert_eq!(f.on_key(code(KeyCode::Esc), &[]), FlowResult::Cancel);
}

#[test]
fn new_flow_rejects_duplicate_name() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("api");
    std::fs::create_dir_all(&dir).unwrap();
    let names = vec!["api".to_string()];
    let mut f = start(&[dir], Path::new("/"));
    f.on_key(code(KeyCode::Enter), &names);
    match &f {
        NewFlow::Name { input, .. } => assert_eq!(input.text, "api-2"),
        other => panic!("{other:?}"),
    }
    clear(&mut f);
    typ(&mut f, "api", &names);
    f.on_key(code(KeyCode::Enter), &names);
    match &f {
        NewFlow::Name { error, .. } => assert!(error.as_deref().unwrap().contains("already exists")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn app_new_flow_creates_then_offers_attach() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("proj");
    std::fs::create_dir(&d).unwrap();
    let mut app = App::new(vec![d.clone()], PathBuf::from("/"));
    app.on_key(key('n'));
    assert!(matches!(app.mode, Mode::New(_)));
    assert!(screen(&app, 45, 12).contains("type (1/4)"));
    app.on_key(code(KeyCode::Enter));
    assert!(screen(&app, 45, 12).contains("folder"));
    app.on_key(code(KeyCode::Enter));
    app.on_key(code(KeyCode::Enter));
    let a = app.on_key(code(KeyCode::Enter));
    let name = "proj".to_string();
    assert!(matches!(&a, Action::Create { attach: false, prompt: None, .. }), "{a:?}");
    assert!(screen(&app, 45, 12).contains("started"));
    assert_eq!(app.on_key(code(KeyCode::Enter)), Action::Attach(name));
    assert!(matches!(app.mode, Mode::List));
}

#[test]
fn rename_flow_emits_action() {
    let mut app = App::new(vec![], PathBuf::from("/"));
    let row = |n: &str| Row {
        name: n.into(),
        kind: Default::default(),
        dir_short: "~".into(),
        state: State::Done,
        message: None,
        age: "now".into(),
        tags: vec![],
        restore_error: None,
        tokens: None,
    };
    app.set_rows(vec![row("a"), row("b")]);
    app.on_key(key('r'));
    app.on_key(code(KeyCode::Backspace));
    app.on_key(key('b'));
    assert_eq!(app.on_key(code(KeyCode::Enter)), Action::None);
    assert!(screen(&app, 60, 8).contains("already exists"));
    app.on_key(key('2'));
    assert_eq!(app.on_key(code(KeyCode::Enter)), Action::Rename { old: "a".into(), new: "b2".into() });
}

#[test]
fn type_step_defaults_to_last_kind() {
    let f = NewFlow::start(&[], Path::new("/"), Kind::Codex, true);
    match &f {
        NewFlow::Type { highlighted, .. } => assert_eq!(*highlighted, Kind::Codex),
        other => panic!("{other:?}"),
    }
}

#[test]
fn claude_fast_path() {
    let d = tempfile::tempdir().unwrap();
    let a = d.path().canonicalize().unwrap();
    let mut f = NewFlow::start(std::slice::from_ref(&a), Path::new("/"), Kind::Claude, true);
    for _ in 0..3 {
        assert_eq!(f.on_key(code(KeyCode::Enter), &[]), FlowResult::Continue);
    }
    match f.on_key(code(KeyCode::Enter), &[]) {
        FlowResult::Create { kind, prompt, .. } => {
            assert_eq!(kind, Kind::Claude);
            assert_eq!(prompt, None);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn shell_flow_skips_prompt() {
    let d = tempfile::tempdir().unwrap();
    let a = d.path().canonicalize().unwrap();
    let mut f = NewFlow::start(std::slice::from_ref(&a), Path::new("/"), Kind::Claude, true);
    f.on_key(key('s'), &[]);
    f.on_key(code(KeyCode::Enter), &[]);
    f.on_key(code(KeyCode::Enter), &[]);
    match f.on_key(code(KeyCode::Enter), &[]) {
        FlowResult::Create { kind, prompt, dir, .. } => {
            assert_eq!(kind, Kind::Shell);
            assert_eq!(prompt, None);
            assert_eq!(dir, a);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn codex_disabled_when_missing() {
    let mut f = NewFlow::start(&[], Path::new("/"), Kind::Codex, false);
    match &f {
        NewFlow::Type { highlighted, .. } => assert_ne!(*highlighted, Kind::Codex),
        other => panic!("{other:?}"),
    }
    f.on_key(key('x'), &[]);
    match &f {
        NewFlow::Type { highlighted, .. } => assert_ne!(*highlighted, Kind::Codex),
        other => panic!("{other:?}"),
    }
    f.on_key(code(KeyCode::Down), &[]);
    f.on_key(code(KeyCode::Up), &[]);
    match &f {
        NewFlow::Type { highlighted, .. } => assert_ne!(*highlighted, Kind::Codex),
        other => panic!("{other:?}"),
    }
}

#[test]
fn type_step_screen() {
    let mut app = App::new(vec![], PathBuf::from("/"));
    app.codex_available = false;
    app.on_key(key('n'));
    let s = screen(&app, 45, 12);
    assert!(s.contains("╭ new session") && s.contains("type (1/4)"), "{s}");
    assert!(s.contains("Claude Code"), "{s}");
    assert!(s.contains("Codex (codex not found)"), "{s}");
    assert!(s.contains("shell"), "{s}");
}

#[test]
fn app_create_carries_kind() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("proj");
    std::fs::create_dir(&d).unwrap();
    let mut app = App::new(vec![d.clone()], PathBuf::from("/"));
    app.on_key(key('n'));
    app.on_key(key('s'));
    app.on_key(code(KeyCode::Enter));
    app.on_key(code(KeyCode::Enter));
    let a = app.on_key(code(KeyCode::Enter));
    assert!(matches!(&a, Action::Create { kind: Kind::Shell, .. }), "{a:?}");
}

fn picked_dir(f: &NewFlow) -> PathBuf {
    match f {
        NewFlow::Name { dir, .. } => dir.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn back_from_name_lets_digits_and_arrows_pick_again() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let (a, b, c) = (root.join("a"), root.join("b"), root.join("c"));
    for p in [&a, &b, &c] {
        std::fs::create_dir_all(p).unwrap();
    }
    let recent = [a.clone(), b.clone(), c.clone()];

    let mut f = start(&recent, Path::new("/"));
    f.on_key(key('2'), &[]);
    f.on_key(code(KeyCode::Esc), &[]);
    f.on_key(key('3'), &[]);
    assert_eq!(picked_dir(&f), c, "a digit picks again after going back");

    let mut f = start(&recent, Path::new("/"));
    f.on_key(key('2'), &[]);
    f.on_key(code(KeyCode::Esc), &[]);
    f.on_key(code(KeyCode::Down), &[]);
    f.on_key(code(KeyCode::Enter), &[]);
    assert_eq!(picked_dir(&f), c, "arrows move on from the folder picked before");

    let mut f = start(&recent, Path::new("/"));
    f.on_key(key('2'), &[]);
    f.on_key(code(KeyCode::Esc), &[]);
    f.on_key(code(KeyCode::Enter), &[]);
    assert_eq!(picked_dir(&f), b, "Enter keeps the folder picked before");
}

#[test]
fn back_from_name_after_typed_path_keeps_it_and_arrows_return_to_list() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let (a, typed) = (root.join("a"), root.join("typed"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&typed).unwrap();

    let mut f = start(std::slice::from_ref(&a), Path::new("/"));
    typ(&mut f, &typed.display().to_string(), &[]);
    f.on_key(code(KeyCode::Enter), &[]);
    f.on_key(code(KeyCode::Esc), &[]);
    match &f {
        NewFlow::Folder { input, .. } => assert_eq!(input.text, typed.display().to_string()),
        other => panic!("{other:?}"),
    }
    f.on_key(code(KeyCode::Down), &[]);
    f.on_key(code(KeyCode::Enter), &[]);
    assert_eq!(picked_dir(&f), a, "an arrow leaves the typed path for the recent list");
}

#[test]
fn new_session_opens_in_a_window_over_the_list() {
    let mut app = App::new(vec![], PathBuf::from("/"));
    app.on_key(key('n'));
    let s = screen(&app, 120, 40);
    let lines: Vec<&str> = s.lines().collect();
    assert!(lines[0].contains("Session List"), "list still shows behind: {s}");
    let top = lines.iter().position(|l| l.contains("╭ new session")).unwrap_or_else(|| panic!("{s}"));
    assert!(top > 0 && lines[top].trim_start().starts_with('│'), "window is inset over the list: {}", lines[top]);
    let phone = screen(&app, 45, 34);
    let row = phone.lines().find(|l| l.contains("╭ new session")).unwrap_or_else(|| panic!("{phone}"));
    assert!(row.starts_with('╭') && row.ends_with('╮'), "full width on a phone: {row}");
}
