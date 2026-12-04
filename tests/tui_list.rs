use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;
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
        kind: Default::default(),
        dir_short: format!("~/{name}"),
        state,
        message: (state == State::Waiting).then(|| "Allow bash: systemctl restart nginx?".to_string()),
        age: "2m".into(),
        tags: vec![],
        restore_error: None,
        tokens: Some(48_213),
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
    a.on_key(key('j'));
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
fn sleep_selected_requires_y() {
    let mut a = app();
    a.on_key(key('z'));
    assert_eq!(a.on_key(key('y')), Action::Sleep(Some(vec!["server-admin".into()])));
}

#[test]
fn capital_z_does_nothing() {
    let mut a = app();
    assert_eq!(a.on_key(key('Z')), Action::None);
    assert!(matches!(a.mode, Mode::List));
    assert_eq!(a.on_key(key('y')), Action::None);
}

#[test]
fn help_offers_zz_for_sleeping_all() {
    let mut a = app();
    a.on_key(key('?'));
    let all = help_window(&a, 60, 30);
    assert!(all.lines().any(|l| l.trim_start().starts_with("zz ") && l.contains("sleep all")), "{all}");
    assert!(!all.contains("z / Z"), "{all}");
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

const BG: Color = Color::Rgb(0x1e, 0x1e, 0x2e);
const SEL: Color = Color::Rgb(0x2d, 0x2e, 0x3e);
const ORANGE: Color = Color::Rgb(0xfa, 0xb3, 0x87);

fn buffer(a: &App, w: u16, h: u16, preview: Option<&str>) -> ratatui::buffer::Buffer {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| ui::draw(f, a, preview)).unwrap();
    t.backend().buffer().clone()
}

fn help_window(a: &App, w: u16, h: u16) -> String {
    let lines = render(a, w, h, None);
    let top = find(&lines, "╭ help");
    let chars: Vec<char> = lines[top].chars().collect();
    let left = chars.iter().position(|&c| c == '╭').unwrap();
    let right = left + chars[left..].iter().position(|&c| c == '╮').unwrap();
    lines[top + 1..]
        .iter()
        .map(|l| l.chars().collect::<Vec<char>>())
        .take_while(|c| c[left] == '│')
        .map(|c| c[left + 1..right].iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn find(lines: &[String], needle: &str) -> usize {
    lines.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("{needle} not in\n{}", lines.join("\n")))
}

#[test]
fn render_phone_tab_lines() {
    let a = app();
    let lines = render(&a, 45, 30, None);
    assert!(lines[0].starts_with("╭ Session List") && lines[0].trim_end().ends_with("2 need you ╮"), "{}", lines[0]);
    let y = find(&lines, "server-admin");
    assert!(lines[y].contains("✻") && lines[y].contains("48k") && lines[y].trim_end_matches(['│', ' ']).ends_with("2m"), "{}", lines[y]);
    assert!(lines[y + 1].contains("~/server-admin") && lines[y + 1].contains("● waiting feedback"), "{}", lines[y + 1]);
    let y = find(&lines, "backup");
    assert!(lines[y + 1].contains("✓ finished"));
    let y = find(&lines, " api ");
    assert!(lines[y + 1].contains("working"));
    assert!(lines.join("\n").contains("n new"));
}

#[test]
fn render_phone_preview_below() {
    let a = app();
    let lines = render(&a, 45, 30, Some("line1\nPREVIEW-TEXT"));
    let p = find(&lines, "PREVIEW-TEXT");
    let last_tab = find(&lines, "~/old");
    assert!(p > last_tab, "preview at {p}, tabs end at {last_tab}");
}

#[test]
fn phone_shows_at_most_five_tabs() {
    let mut a = App::new(vec![], PathBuf::from("/"));
    a.set_rows((1..=8).map(|i| row(&format!("sess{i}"), State::Done)).collect());
    let shown = |a: &App| {
        let all = render(a, 45, 40, Some("P")).join("\n");
        (1..=8).filter(|i| all.contains(&format!("sess{i} "))).collect::<Vec<_>>()
    };
    assert_eq!(shown(&a), [1, 2, 3, 4, 5]);
    for _ in 0..6 {
        a.on_key(key('j'));
    }
    assert!(shown(&a).contains(&7), "{:?}", shown(&a));
    assert_eq!(shown(&a).len(), 5);
}

#[test]
fn short_phone_screen_still_works() {
    let mut a = App::new(vec![], PathBuf::from("/"));
    a.set_rows((1..=8).map(|i| row(&format!("sess{i}"), State::Done)).collect());
    for _ in 0..7 {
        a.on_key(key('j'));
    }
    let all = render(&a, 45, 12, Some("PV")).join("\n");
    assert!(all.contains("sess8"), "{all}");
    assert!(all.contains("PV"), "{all}");
    assert_eq!(ui::list_tabs_visible(30, 8, 5), 5);
    assert_eq!(ui::list_tabs_visible(18, 8, 5), 5);
    assert_eq!(ui::list_tabs_visible(14, 8, 5), 3);
    assert_eq!(ui::list_tabs_visible(4, 8, 5), 1);
    assert_eq!(ui::list_tabs_visible(30, 2, 5), 2);
}

#[test]
fn selected_tab_has_purple_bar_on_both_lines() {
    let a = app();
    let b = buffer(&a, 45, 30, None);
    let lines = render(&a, 45, 30, None);
    let y = find(&lines, "server-admin") as u16;
    for dy in [0, 1] {
        assert_eq!(b[(1, y + dy)].symbol(), ui::SELECTED_BAR);
        assert_eq!(b[(1, y + dy)].fg, ui::Theme::default().folder);
    }
    let y2 = find(&lines, "backup") as u16;
    assert_eq!(b[(1, y2)].symbol(), " ");
    assert_eq!(b[(1, y2 + 1)].symbol(), " ");
}

#[test]
fn selected_tab_has_highlight_background() {
    let a = app();
    let b = buffer(&a, 45, 30, None);
    let lines = render(&a, 45, 30, None);
    let y = find(&lines, "server-admin") as u16;
    for x in [1u16, 20, 43] {
        assert_eq!(b[(x, y)].bg, SEL);
        assert_eq!(b[(x, y + 1)].bg, SEL);
    }
    let y2 = find(&lines, "backup") as u16;
    assert_eq!(b[(30, y2)].bg, BG);
    assert_eq!(b[(30, 0)].bg, BG);
}

#[test]
fn status_colours_match_glyph() {
    let a = app();
    let b = buffer(&a, 45, 30, None);
    let lines = render(&a, 45, 30, None);
    let y = find(&lines, "waiting feedback");
    let line: Vec<char> = lines[y].chars().collect();
    let gx = line.iter().position(|c| *c == '●').unwrap() as u16;
    let wx = gx + 2;
    assert_eq!(b[(gx, y as u16)].fg, ORANGE);
    assert_eq!(b[(wx, y as u16)].fg, ORANGE);
    let ny = find(&lines, "server-admin");
    let nx = lines[ny].find("server-admin").unwrap() as u16;
    assert_eq!(b[(nx, ny as u16)].fg, Color::Rgb(0xa6, 0xe3, 0xa1));
}

#[test]
fn spinner_frames_cycle() {
    let f: Vec<&str> = (0..10).map(|i| ui::spinner_frame(i * 250)).collect();
    assert_eq!(f.len(), 10);
    assert_ne!(f[0], f[1]);
    assert_eq!(ui::spinner_frame(0), ui::spinner_frame(2500));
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
    let lines = render(&a, 30, 12, None);
    assert!(lines.iter().any(|l| l.contains("● waiting")), "{}", lines.join("\n"));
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
    assert!(all.contains("cx = Codex, $ = shell"), "{all}");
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
    assert_eq!(a.on_key(key('j')), Action::None);
    assert_eq!(a.on_key(key('q')), Action::None);
    assert_eq!(a.on_key(key('q')), Action::Quit);
    a.sleeping = false;
    assert_eq!(a.on_key(key('q')), Action::Quit);
}

#[test]
fn tab_lines_align_to_the_same_right_edge() {
    let a = app();
    let lines = render(&a, 45, 30, None);
    let y = find(&lines, "server-admin");
    let l1: Vec<char> = lines[y].chars().collect();
    let l2: Vec<char> = lines[y + 1].chars().collect();
    assert_eq!(l1.len(), 45);
    assert_eq!(l1[44], '│', "{}", lines[y]);
    assert_eq!(l1[43], ' ', "{}", lines[y]);
    assert_eq!(l2[43], ' ', "{}", lines[y + 1]);
    assert_eq!(&l1[41..43], &['2', 'm']);
    assert_eq!(l2[42], 'k');
}

#[test]
fn spinner_advances_once_per_redraw() {
    assert_ne!(ui::spinner_frame(0), ui::spinner_frame(250));
    assert_eq!(ui::spinner_frame(0), ui::spinner_frame(249));
}

#[test]
fn truncate_left_keeps_the_folder_name() {
    assert_eq!(ui::truncate_left("~/Documents/projects/sessions", 40), "~/Documents/projects/sessions");
    assert_eq!(ui::truncate_left("~/Documents/projects/sessions", 12), "…/sessions");
    assert_eq!(ui::truncate_left("~/Documents/projects/sessions", 19), "…/projects/sessions");
    assert_eq!(ui::truncate_left("~/a/averyveryverylongfoldername", 8), "…dername");
    assert_eq!(ui::truncate_left("abc", 0), "");
}

#[test]
fn folder_name_wins_over_long_tags() {
    let mut a = App::new(vec![], PathBuf::from("/"));
    let mut r = row("demo", State::Done);
    r.dir_short = "~/Documents/projects/sessions".into();
    r.tags = vec!["interrupted".into(), "no hand-off".into()];
    let mut e = row("err", State::Stopped);
    e.dir_short = "~/Documents/projects/website".into();
    e.restore_error = Some("folder no longer exists: /very/long/path/here".into());
    a.set_rows(vec![r, e]);
    for w in [30u16, 45] {
        let lines = render(&a, w, 20, None);
        let y = find(&lines, "demo");
        assert!(lines[y + 1].contains("sessions"), "w={w}: {}", lines[y + 1]);
        assert!(lines[y + 1].contains("✓ finished"), "w={w}: {}", lines[y + 1]);
        let y = find(&lines, "err ");
        assert!(lines[y + 1].contains("website"), "w={w}: {}", lines[y + 1]);
        assert!(lines[y + 1].contains("stopped"), "w={w}: {}", lines[y + 1]);
    }
    let lines = render(&a, 90, 20, None);
    let y = find(&lines, "demo");
    assert!(lines[y + 1].contains("~/Documents/projects/sessions") && lines[y + 1].contains("no hand-off"), "{}", lines[y + 1]);
}

#[test]
fn busy_screen_keeps_the_preview() {
    let mut a = app();
    let mut t = Terminal::new(TestBackend::new(45, 30)).unwrap();
    sessions::tui::busy(&mut t, &mut a, "starting demo…".into(), Some("LAST-PREVIEW"), sessions::tui::colors::Depth::TrueColor).unwrap();
    let buf = t.backend().buffer().clone();
    let all: String = (0..30).map(|y| (0..45).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect();
    assert!(all.contains("starting demo…"), "{all}");
    assert!(all.contains("LAST-PREVIEW"), "{all}");
}

#[test]
fn tabs_show_kind_markers() {
    use sessions::store::Kind;
    let mut a = App::new(vec![], PathBuf::from("/home/u"));
    let mut cx = row("codexy", State::Done);
    cx.kind = Kind::Codex;
    cx.tokens = None;
    let mut sh = row("shelly", State::Done);
    sh.kind = Kind::Shell;
    sh.tokens = None;
    a.set_rows(vec![row("claudy", State::Done), cx, sh]);
    let lines = render(&a, 45, 20, None);
    let all = lines.join("\n");
    assert!(all.contains("cx codexy"), "{all}");
    assert!(all.contains("$ shelly"), "{all}");
    assert!(lines.iter().any(|l| l.contains("idle")), "{all}");
    let cl = &lines[find(&lines, "claudy")];
    assert!(!cl.contains("cx claudy") && !cl.contains("$ claudy"), "{cl}");
    assert!(!lines[find(&lines, "shelly")].contains("✻"), "{all}");
}


#[test]
fn custom_theme_colors_render() {
    let mut a = app();
    let mut c = a.config.clone();
    c.theme.waiting = "#112233".into();
    a.set_config(c);
    let b = buffer(&a, 45, 30, None);
    let lines = render(&a, 45, 30, None);
    let y = find(&lines, "server-admin") as u16 + 1;
    let x = lines[y as usize].find("waiting").expect("status on line 2") as u16;
    let cells: Vec<_> = (0..45).map(|x| b[(x, y)].fg).collect();
    assert!(cells.contains(&Color::Rgb(0x11, 0x22, 0x33)), "{x} {cells:?}");
}

#[test]
fn wide_columns_setting() {
    let mut a = app();
    let both = |a: &App| {
        let l = render(a, 120, 30, Some("PREVIEW-TEXT"));
        l[find(&l, "Session List")].matches('╭').count() == 2
    };
    assert!(both(&a), "default: 120 columns is wide");
    let mut c = a.config.clone();
    c.ui.wide_columns = 200;
    a.set_config(c);
    assert!(!both(&a), "wide_columns = 200 → phone layout at 120");
}

#[test]
fn phone_tabs_setting() {
    assert_eq!(ui::list_tabs_visible(30, 8, 3), 3);
    let mut a = App::new(vec![], PathBuf::from("/"));
    let mut c = a.config.clone();
    c.ui.phone_tabs = 2;
    a.set_config(c);
    a.set_rows((1..=8).map(|i| row(&format!("sess{i}"), State::Done)).collect());
    let all = render(&a, 45, 40, Some("P")).join("\n");
    assert_eq!((1..=8).filter(|i| all.contains(&format!("sess{i} "))).count(), 2, "{all}");
}

#[test]
fn spinner_off_is_static() {
    let mut a = app();
    let mut c = a.config.clone();
    c.ui.spinner = false;
    a.set_config(c);
    for _ in 0..3 {
        let all = render(&a, 45, 30, None).join("\n");
        assert!(all.contains("⠿"), "{all}");
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
}

#[test]
fn default_kind_setting() {
    use sessions::store::Kind;
    use sessions::tui::newflow::NewFlow;
    let mut a = app();
    a.last_kind = Kind::Claude;
    let mut c = a.config.clone();
    c.general.default_kind = "shell".into();
    a.set_config(c);
    a.on_key(key('n'));
    assert!(matches!(&a.mode, Mode::New(NewFlow::Type { highlighted: Kind::Shell, .. })), "{:?}", a.mode);
    let mut a = app();
    a.last_kind = Kind::Shell;
    a.on_key(key('n'));
    assert!(matches!(&a.mode, Mode::New(NewFlow::Type { highlighted: Kind::Shell, .. })), "last is the default");
}

use sessions::tui::keymap::{parse_key, validate_keys, KeySpec};

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

#[test]
fn parse_key_forms() {
    assert_eq!(parse_key("n"), Ok(KeySpec { code: KeyCode::Char('n'), ctrl: false }));
    assert_eq!(parse_key("S"), Ok(KeySpec { code: KeyCode::Char('S'), ctrl: false }));
    assert_eq!(parse_key("ctrl+s"), Ok(KeySpec { code: KeyCode::Char('s'), ctrl: true }));
    assert_eq!(parse_key("Ctrl+S"), Ok(KeySpec { code: KeyCode::Char('s'), ctrl: true }));
    assert_eq!(parse_key("tab"), Ok(KeySpec { code: KeyCode::Tab, ctrl: false }));
    assert_eq!(parse_key("up"), Ok(KeySpec { code: KeyCode::Up, ctrl: false }));
    assert!(parse_key("").is_err());
    assert!(parse_key("nn").is_err());
    assert!(parse_key("hyper+x").is_err());
    assert_eq!(parse_key("ctrl+s").unwrap().label(), "Ctrl+S");
    assert_eq!(parse_key("n").unwrap().label(), "n");
    assert!(parse_key("ctrl+s").unwrap().matches(&ctrl('s')));
    assert!(!parse_key("s").unwrap().matches(&ctrl('s')));
    assert!(parse_key("S").unwrap().matches(&KeyEvent::new(KeyCode::Char('S'), KeyModifiers::SHIFT)));
}

#[test]
fn rebound_new_key() {
    let mut a = app();
    let mut c = a.config.clone();
    c.keys.new = "a".into();
    a.set_config(c);
    a.on_key(key('n'));
    assert!(matches!(a.mode, Mode::List), "n no longer opens the flow");
    a.on_key(key('a'));
    assert!(matches!(a.mode, Mode::New(_)));
}

#[test]
fn rebound_quit_and_move_keys() {
    let mut a = app();
    let mut c = a.config.clone();
    c.keys.quit = "x".into();
    c.keys.down = "ctrl+n".into();
    a.set_config(c);
    assert_eq!(a.on_key(key('q')), Action::None);
    a.on_key(ctrl('n'));
    assert_eq!(a.selected, 1);
    a.on_key(code(KeyCode::Down));
    assert_eq!(a.selected, 2, "arrows always move");
    assert_eq!(a.on_key(key('x')), Action::Quit);
}

#[test]
fn ctrl_s_opens_settings() {
    let mut a = app();
    a.on_key(ctrl('s'));
    assert!(matches!(a.mode, Mode::Settings(_)), "{:?}", a.mode);
    a.on_key(code(KeyCode::Esc));
    assert!(matches!(a.mode, Mode::List));
    a.on_key(key('s'));
    assert!(!matches!(a.mode, Mode::Settings(_)), "plain s is start, not settings");
}

#[test]
fn key_clash_falls_back() {
    let mut k = sessions::config::Config::default().keys;
    let defaults = k.clone();
    k.new = "d".into();
    k.quit = "enter".into();
    k.help = "5".into();
    k.filter = "ctrl+c".into();
    let (fixed, warnings) = validate_keys(&k);
    assert_eq!(fixed, defaults, "{warnings:?}");
    for w in ["keys.new", "keys.delete", "keys.quit", "keys.help", "keys.filter"] {
        assert!(warnings.iter().any(|x| x.contains(w)), "{w}: {warnings:?}");
    }
    let mut k = defaults.clone();
    k.sleep = "n".into();
    k.start = "z".into();
    let (fixed, _) = validate_keys(&k);
    assert_eq!(fixed, defaults);
}

#[test]
fn key_settings_validated_on_load() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("sessions.conf");
    std::fs::write(&p, "[keys]\nnew = \"d\"\nrename = \"nope\"\nsettings = \"ctrl+o\"\n").unwrap();
    let l = sessions::config::load(&p).unwrap();
    assert_eq!(l.config.keys.new, "n");
    assert_eq!(l.config.keys.rename, "r");
    assert_eq!(l.config.keys.settings, "ctrl+o");
    assert!(l.warnings.len() >= 2, "{:?}", l.warnings);
}

#[test]
fn help_shows_configured_keys() {
    let mut a = app();
    let mut c = a.config.clone();
    c.keys.new = "a".into();
    c.tmux.detach_key = "ctrl+t".into();
    a.set_config(c);
    a.on_key(key('?'));
    let all = help_window(&a, 60, 30);
    assert!(all.lines().any(|l| l.trim_start().starts_with("a ") && l.contains("new session")), "{all}");
    assert!(all.contains("Ctrl+S") && all.contains("settings"), "{all}");
    assert!(all.contains("Ctrl+T"), "{all}");
    a.on_key(key('x'));
    let all = render(&a, 60, 30, None).join("\n");
    assert!(all.contains("a new"), "footer: {all}");
}

#[test]
fn keys_that_terminals_send_as_enter_tab_esc_are_reserved() {
    let mut k = sessions::config::Config::default().keys;
    let defaults = k.clone();
    k.settings = "ctrl+m".into();
    k.help = "ctrl+i".into();
    k.filter = "ctrl+[".into();
    let (fixed, warnings) = validate_keys(&k);
    assert_eq!(fixed, defaults, "{warnings:?}");
    assert_eq!(warnings.len(), 3, "{warnings:?}");
}

#[test]
fn arrows_only_in_their_own_direction() {
    let mut k = sessions::config::Config::default().keys;
    k.down = "up".into();
    k.up = "down".into();
    let (fixed, warnings) = validate_keys(&k);
    assert_eq!((fixed.down.as_str(), fixed.up.as_str()), ("j", "k"), "{warnings:?}");
    let mut k = sessions::config::Config::default().keys;
    k.down = "down".into();
    assert!(validate_keys(&k).1.is_empty(), "down = \"down\" is fine");
}

#[test]
fn zz_sleeps_all() {
    let mut a = app();
    assert_eq!(a.on_key(key('z')), Action::None);
    assert_eq!(a.on_key(key('z')), Action::Sleep(None));
    let mut a = app();
    for _ in 0..3 {
        a.on_key(key('j'));
    }
    assert_eq!(a.on_key(key('z')), Action::None);
    assert_eq!(a.on_key(key('z')), Action::Sleep(None));
    let mut a = app();
    for _ in 0..3 {
        a.on_key(key('j'));
    }
    a.on_key(key('z'));
    a.on_key(key('k'));
    assert_eq!(a.on_key(key('z')), Action::None);
}

#[test]
fn zz_follows_rebound_sleep_key() {
    let mut a = app();
    let mut c = a.config.clone();
    c.keys.sleep = "x".into();
    a.set_config(c);
    a.on_key(key('x'));
    assert_eq!(a.on_key(key('x')), Action::Sleep(None));
}

#[test]
fn sleep_prompt_mentions_double_press() {
    let mut a = app();
    a.on_key(key('z'));
    let lines = render(&a, 60, 20, None);
    assert!(lines.iter().any(|l| l.contains("z again: all")), "{lines:#?}");
}

#[test]
fn ctrl_c_during_sleep_needs_confirmation() {
    let mut a = app();
    a.sleeping = true;
    assert_eq!(a.on_key(ctrl('c')), Action::None);
    assert!(a.flash.as_deref().unwrap().contains("still sleeping"), "{:?}", a.flash);
    assert_eq!(a.on_key(ctrl('c')), Action::Quit);
    a.sleeping = false;
    assert_eq!(a.on_key(ctrl('c')), Action::Quit);
}

#[test]
fn busy_screen_uses_256_colours_when_asked() {
    let mut a = app();
    let mut t = Terminal::new(TestBackend::new(45, 30)).unwrap();
    sessions::tui::busy(&mut t, &mut a, "starting demo…".into(), None, sessions::tui::colors::Depth::Ansi256).unwrap();
    let buf = t.backend().buffer().clone();
    let rgb = buf.content().iter().any(|c| matches!(c.fg, Color::Rgb(..)) || matches!(c.bg, Color::Rgb(..)));
    assert!(!rgb, "busy screen kept 24-bit colours");
}

#[test]
fn only_real_actions_reload_sessions() {
    assert!(!Action::None.reloads());
    assert!(Action::Attach("a".into()).reloads());
    assert!(Action::Delete("a".into()).reloads());
}

#[test]
fn footer_shows_zz_when_it_fits() {
    let a = app();
    let wide = render(&a, 160, 20, None);
    let footer = &wide[find(&wide, "attach")];
    assert!(footer.contains("z sleep") && footer.contains("zz sleep all"), "{footer}");
    let narrow = render(&a, 45, 20, None);
    let footer = &narrow[find(&narrow, "attach")];
    assert!(!footer.contains("zz") && !footer.contains('…'), "{footer}");
}

#[test]
fn u_checks_for_updates() {
    let mut a = app();
    assert_eq!(a.on_key(key('u')), Action::CheckUpdate);
}

#[test]
fn u_while_updating_does_nothing() {
    use sessions::tui::app::Updating;
    let mut a = app();
    a.updating = Some(Updating::Checking);
    assert_eq!(a.on_key(key('u')), Action::None);
    assert!(a.flash.as_deref().unwrap_or("").contains("still checking"), "{:?}", a.flash);
    a.updating = Some(Updating::Installing("9.9.9".into()));
    assert_eq!(a.on_key(key('u')), Action::None);
    assert_eq!(a.flash.as_deref(), Some("still installing 9.9.9…"));
}

#[test]
fn u_works_while_sleeping() {
    let mut a = app();
    a.sleeping = true;
    assert_eq!(a.on_key(key('u')), Action::CheckUpdate);
}

#[test]
fn confirm_update_y_installs() {
    use sessions::tui::app::Confirm;
    let mut a = app();
    a.mode = Mode::Confirm(Confirm::Update("9.9.9".into()));
    assert_eq!(a.on_key(key('y')), Action::InstallUpdate("9.9.9".into()));
    a.mode = Mode::Confirm(Confirm::Update("9.9.9".into()));
    assert_eq!(a.on_key(key('n')), Action::None);
    assert!(matches!(a.mode, Mode::List));
}

#[test]
fn update_prompt_shows_versions() {
    use sessions::tui::app::Confirm;
    let mut a = app();
    a.mode = Mode::Confirm(Confirm::Update("9.9.9".into()));
    let all = render(&a, 60, 20, None).join("\n");
    assert!(all.contains(&format!("{} → 9.9.9? y/n", env!("CARGO_PKG_VERSION"))), "{all}");
}

#[test]
fn help_lists_update_key() {
    let mut a = app();
    a.on_key(key('?'));
    let all = help_window(&a, 60, 30);
    assert!(all.lines().any(|l| l.trim_start().starts_with("u ") && l.contains("check for a new version")), "{all}");
}

#[test]
fn u_after_install_repeats_reopen_message() {
    let mut a = app();
    a.installed = Some("9.9.9".into());
    assert_eq!(a.on_key(key('u')), Action::None);
    assert!(a.flash.as_deref().unwrap_or("").contains("reopen"), "{:?}", a.flash);
}

#[test]
fn quit_while_updating_needs_confirmation() {
    let mut a = app();
    a.updating = Some(sessions::tui::app::Updating::Checking);
    assert_eq!(a.on_key(key('q')), Action::None);
    assert!(a.flash.as_deref().unwrap_or("").contains("still updating"), "{:?}", a.flash);
    assert_eq!(a.on_key(key('q')), Action::Quit);
    let mut a = app();
    a.updating = Some(sessions::tui::app::Updating::Installing("9.9.9".into()));
    assert_eq!(a.on_key(ctrl('c')), Action::None);
    assert_eq!(a.on_key(ctrl('c')), Action::Quit);
}

#[test]
fn update_key_gives_way_to_a_users_own_u() {
    let mut k = sessions::config::Config::default().keys;
    k.rename = "u".into();
    let (fixed, warnings) = validate_keys(&k);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!((fixed.rename.as_str(), fixed.update.as_str()), ("u", "U"));
    let km = sessions::tui::keymap::Keymap::new(&k);
    assert_eq!(km.action(&key('u')), Some(sessions::tui::keymap::ListAction::Rename));
    assert_eq!(km.action(&KeyEvent::new(KeyCode::Char('U'), KeyModifiers::SHIFT)), Some(sessions::tui::keymap::ListAction::Update));
}

#[test]
fn update_key_is_left_unset_when_u_and_capital_u_are_taken() {
    let mut k = sessions::config::Config::default().keys;
    k.rename = "u".into();
    k.new = "U".into();
    let (fixed, warnings) = validate_keys(&k);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(fixed.update, "");
    assert!(validate_keys(&fixed).1.is_empty());
    let mut a = app();
    a.set_config(sessions::config::Config { keys: fixed, ..Default::default() });
    a.on_key(key('?'));
    let all = render(&a, 60, 30, None).join("\n");
    assert!(!all.contains("check for a new version"), "{all}");
}

#[test]
fn a_users_own_update_key_still_clashes() {
    let mut k = sessions::config::Config::default().keys;
    k.update = "n".into();
    let (fixed, warnings) = validate_keys(&k);
    assert_eq!(fixed.update, "u");
    assert!(!warnings.is_empty());
}

#[test]
fn list_and_preview_sit_in_purple_rounded_boxes() {
    let a = app();
    let purple = ui::Theme::default().folder;
    for (w, h) in [(120u16, 30u16), (45, 30)] {
        let b = buffer(&a, w, h, Some("PREVIEW-TEXT"));
        let lines = render(&a, w, h, Some("PREVIEW-TEXT"));
        let top = find(&lines, "Session List");
        assert!(lines[top].starts_with('╭') && lines[top].contains("╮"), "{}", lines[top]);
        assert_eq!(b[(0, top as u16)].fg, purple);
        let corners: usize = lines.iter().map(|l| l.matches('╯').count()).sum();
        assert_eq!(corners, 3, "list, preview and keys all closed at the bottom right ({w}x{h}):\n{}", lines.join("\n"));
        let p = find(&lines, "PREVIEW-TEXT");
        assert!(lines[p].trim_end().ends_with('│'), "preview has a right border: {}", lines[p]);
    }
}

#[test]
fn long_list_shows_a_scrollbar() {
    let mut a = app();
    let many: Vec<_> = (0..20)
        .map(|i| {
            let mut r = a.rows[0].clone();
            r.name = format!("s{i:02}");
            r
        })
        .collect();
    a.set_rows(many);
    let lines = render(&a, 120, 20, None);
    assert!(lines.iter().any(|l| l.starts_with('│') && l.contains('┃')), "thumb on the list border:\n{}", lines.join("\n"));
    for _ in 0..19 {
        a.on_key(key('j'));
    }
    let after = render(&a, 120, 20, None);
    let thumb_rows = |ls: &[String]| ls.iter().position(|l| l.chars().take(60).any(|c| c == '┃')).unwrap();
    assert!(thumb_rows(&after) > thumb_rows(&lines), "thumb moves down:\n{}", after.join("\n"));
    let few = render(&app(), 120, 20, None);
    assert!(!few.iter().any(|l| l.contains('┃')), "no scrollbar when everything fits");
}

#[test]
fn need_you_count_sits_in_the_list_border_on_wide_screens() {
    let lines = render(&app(), 120, 30, None);
    let top = &lines[0];
    assert!(top.starts_with("╭ Session List") && top.contains("2 need you ╮"), "{top}");
    assert_eq!(lines.iter().filter(|l| l.contains("need you")).count(), 1);
}

#[test]
fn keys_footer_sits_in_a_purple_rounded_box() {
    let a = app();
    for w in [120u16, 45] {
        let b = buffer(&a, w, 30, None);
        let lines = render(&a, w, 30, None);
        let y = find(&lines, "attach");
        assert_eq!(y, lines.len() - 2, "{}", lines.join("\n"));
        assert!(lines[y].starts_with('│') && lines[y].ends_with('│'), "{}", lines[y]);
        assert!(lines[y - 1].starts_with('╭') && lines[y + 1].starts_with('╰'), "{}", lines.join("\n"));
        assert_eq!(b[(0, y as u16)].fg, ui::Theme::default().folder);
    }
}

#[test]
fn help_opens_in_a_window_over_the_list() {
    let mut a = app();
    a.on_key(key('?'));
    let lines = render(&a, 120, 40, None);
    assert!(lines[0].contains("Session List"), "list still shows behind: {}", lines.join("\n"));
    let top = find(&lines, "╭ help");
    assert!(lines[top].contains("Esc ✕"), "{}", lines[top]);
    assert!(lines.iter().any(|l| l.contains("any key closes")), "{}", lines.join("\n"));
    let inside = help_window(&a, 120, 40);
    assert!(inside.contains("new session") && inside.contains("cx = Codex, $ = shell"), "{inside}");
    let phone = help_window(&a, 45, 34);
    assert!(phone.contains("cx = Codex, $ = shell") && phone.contains("back to the list"), "every key fits on a phone: {phone}");
    a.on_key(code(KeyCode::Esc));
    assert!(matches!(a.mode, Mode::List));
}

#[test]
fn wide_layout_puts_keys_under_the_list_and_gives_the_preview_full_height() {
    let a = app();
    let lines = render(&a, 150, 30, Some("PREVIEW-TEXT"));
    let chars = |y: usize| lines[y].chars().collect::<Vec<char>>();
    let list_right = chars(0).iter().position(|&c| c == '╮').unwrap();
    let keys = find(&lines, "attach");
    assert_eq!(keys, 28);
    assert_eq!(chars(keys - 1)[0], '╭', "keys box sits right under the list:\n{}", lines.join("\n"));
    assert_eq!(chars(keys - 2)[0], '╰', "no gap between the list and the keys:\n{}", lines.join("\n"));
    assert_eq!(chars(keys - 1)[list_right], '╮', "keys box as wide as the list:\n{}", lines.join("\n"));
    assert_eq!(chars(0)[list_right + 1], '╭');
    assert_eq!(chars(29)[list_right + 1], '╰', "preview reaches the bottom:\n{}", lines.join("\n"));
}

#[test]
fn phone_layout_has_no_gap_above_the_keys() {
    let a = app();
    let lines = render(&a, 45, 30, Some("PREVIEW-TEXT"));
    assert_eq!(find(&lines, "attach"), 28);
    assert!(lines[26].starts_with('╰') && lines[27].starts_with('╭'), "{}", lines.join("\n"));
}

#[test]
fn messages_and_prompts_show_in_the_keys_box() {
    let mut a = app();
    a.on_key(key('d'));
    for (w, h) in [(150u16, 30u16), (45, 30)] {
        let lines = render(&a, w, h, None);
        let y = find(&lines, "Delete server-admin?");
        assert_eq!(y, (h - 2) as usize, "{}", lines.join("\n"));
        assert!(!lines.iter().any(|l| l.contains("attach")), "the prompt replaces the keys");
    }
}
