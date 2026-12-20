//! A real htop 3.4.1 session at 80×24 (`TERM=xterm-256color`), recorded through `script` in a
//! Debian trixie container (12 CPUs): the first frame, one refresh, then `q`. ncurses draws
//! with CUP/VPA/CHA, REP (`CSI b`), coloured backgrounds with BCE, SGR mouse on the alternate
//! screen.

use crate::common::{find, run_at, screen, terminal};
use moorline_api::term::{
    CursorShape, GridPoint, Key, Modifiers, MouseAction, MouseButton, MouseReporting, TermColor,
    TermEvent, TuiProfiles,
};
use moorline_term::TuiProfileSet;

const HTOP: &[u8] = include_bytes!("../streams/htop.bin");

fn row_with(rows: &[String], text: &str) -> i64 {
    let row = rows
        .iter()
        .position(|row| row.contains(text))
        .unwrap_or_else(|| panic!("{text:?} is not on screen: {rows:#?}"));
    i64::try_from(row).unwrap()
}

#[test]
fn recorded_htop_frame_and_its_profile() {
    let mut t = terminal();
    t.advance(b"tester@target-a:~$ htop\r\n");
    let leave = find(HTOP, b"\r\x1b[J\x1b[?12l");
    t.advance(&HTOP[..leave]);
    assert!(t.is_alt_screen());
    let command = t.take_events().into_iter().find_map(|event| match event {
        TermEvent::CommandStarted { command } => command,
        _ => None,
    });
    assert_eq!(command.as_deref(), Some("htop"));
    assert_eq!(t.cursor().shape, CursorShape::Hidden);
    assert_eq!(t.mouse_reporting(), MouseReporting::Click);
    let none = Modifiers::default();
    assert_eq!(t.encode_key(&Key::Up, none), b"\x1bOA");
    let click = t.encode_mouse(
        MouseButton::Left,
        MouseAction::Press,
        GridPoint { row: 10, col: 3 },
        none,
    );
    assert_eq!(click.unwrap(), b"\x1b[<0;4;11M");

    let rows = screen(&*t);
    assert!(rows[1].starts_with("    0[||||"), "{rows:#?}");
    assert_eq!(run_at(&*t, 1, 4).fg, TermColor::Indexed(6), "CPU number");
    assert!(rows[4].starts_with("  Mem[|||"));
    assert!(rows[4].contains("Tasks: 4, 0 thr, 0 kthr; 3 running"));
    let header = row_with(&rows, "PID USER");
    let header_run = run_at(&*t, header, 4);
    assert_eq!(
        (header_run.fg, header_run.bg),
        (TermColor::Indexed(0), TermColor::Indexed(2))
    );
    assert!(
        rows[usize::try_from(header).unwrap()].contains("PRI  NI  VIRT"),
        "REP filled the gap after USER"
    );
    let selected = row_with(&rows, "sleep 7200");
    assert_eq!(run_at(&*t, selected, 0).bg, TermColor::Indexed(6), "BCE");
    assert_eq!(run_at(&*t, selected, 70).bg, TermColor::Indexed(6));
    assert!(rows[usize::try_from(row_with(&rows, " R ")).unwrap()].ends_with("htop"));
    assert!(rows[23].starts_with("F1Help  F2Setup F3SearchF4FilterF5Tree"));
    assert!(rows[23].trim_end().ends_with("F10Quit"));
    assert_eq!(run_at(&*t, 23, 2).bg, TermColor::Indexed(6));
    assert_eq!(run_at(&*t, 23, 0).bg, TermColor::Default);

    let profiles = TuiProfileSet::builtin();
    let htop = profiles
        .active_profile(command.as_deref(), &t.title(), t.is_alt_screen())
        .unwrap();
    assert_eq!(htop.name, "htop");
    let quit = htop.buttons.iter().find(|b| b.keys == "q").unwrap();
    assert_eq!(profiles.encode_button(&*t, quit).unwrap(), b"q");

    t.advance(&HTOP[leave..]);
    assert!(!t.is_alt_screen());
    assert_eq!(t.mouse_reporting(), MouseReporting::Off);
    assert_eq!(t.encode_key(&Key::Up, none), b"\x1b[A");
    assert_ne!(t.cursor().shape, CursorShape::Hidden);
    assert_eq!(screen(&*t)[0], "tester@target-a:~$ htop");
}
