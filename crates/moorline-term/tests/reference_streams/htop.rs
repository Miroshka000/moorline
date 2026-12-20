//! One htop 3 frame as ncurses writes it for xterm-256color at 80×24: alternate screen,
//! keypad and SGR mouse modes, CUP-addressed meters in colour, the header and the selected row
//! in coloured backgrounds, the F-key bar. htop is not installed on testenv, so the frame is
//! reconstructed from that output format; the recorded `top` and `vi` streams cover real
//! ncurses output.

use crate::common::{run_at, screen, terminal};
use moorline_api::term::{
    CursorShape, GridPoint, Key, Modifiers, MouseAction, MouseButton, MouseReporting, TermColor,
    TermEvent, TuiProfiles,
};
use moorline_term::TuiProfileSet;

const ENTER: &[u8] = b"\x1b[?1049h\x1b[22;0;0t\x1b[1;24r\x1b(B\x1b[m\x1b[4l\x1b[?7h\
\x1b[?1h\x1b=\x1b[?25l\x1b[39;49m\x1b[?1006;1000h\x1b[H\x1b[2J";

const METERS: &[u8] = b"\x1b[1;3H\x1b[36m0\x1b[39m\x1b[1m[\x1b[m\x1b[32m|||||\x1b[31m||\
\x1b[90m                         \x1b[39m\x1b[1m12.5%]\x1b[m\
\x1b[2;3H\x1b[36m1\x1b[39m\x1b[1m[\x1b[m\x1b[32m||\x1b[90m                              \
\x1b[39m\x1b[1m 3.2%]\x1b[m\
\x1b[3;3H\x1b[36mMem\x1b[39m\x1b[1m[\x1b[m\x1b[32m|||||||||\x1b[34m||\x1b[33m||||\
\x1b[90m          \x1b[39m\x1b[1m1.10G/15.5G]\x1b[m\
\x1b[1;43H\x1b[36mTasks: \x1b[1m42\x1b[22m, \x1b[32m87 thr\x1b[36m; \x1b[1;32m1\x1b[22;36m running\
\x1b[m\x1b[2;43H\x1b[36mLoad average: \x1b[1;37m0.52 \x1b[22;37m0.41 \x1b[90m0.30\x1b[m";

const PROCESSES: &[u8] = b"\x1b[6;1H\x1b[30;42m    PID USER       PRI  NI  VIRT   RES   SHR S \
CPU%\x1b[30;46m\xe2\x96\xbd\x1b[30;42mMEM%   TIME+  Command          \x1b[m\
\x1b[7;1H\x1b[30;46m   1736 root        20   0  7372  4924  2864 R  1.3  0.0  0:00.07 htop \
            \x1b[m\
\x1b[8;1H      1 root        20   0  1016   684   636 S  0.0  0.0  0:00.14 \x1b[90m/sbin/\
\x1b[39mdocker-init";

const KEY_BAR: &[u8] = b"\x1b[24;1HF1\x1b[30;46mHelp  \x1b[39;49mF2\x1b[30;46mSetup \x1b[39;49mF3\
\x1b[30;46mSearch\x1b[39;49mF4\x1b[30;46mFilter\x1b[39;49mF5\x1b[30;46mTree  \x1b[39;49mF6\x1b[30;46m\
SortBy\x1b[39;49mF7\x1b[30;46mNice -\x1b[39;49mF8\x1b[30;46mNice +\x1b[39;49mF9\x1b[30;46mKill  \
\x1b[39;49mF10\x1b[30;46mQuit\x1b[K\x1b[m";

const LEAVE: &[u8] = b"\x1b[?1006;1000l\x1b[24;1H\x1b[?12l\x1b[?25h\x1b[?1049l\x1b[23;0;0t\r\
\x1b[?1l\x1b>";

#[test]
fn htop_frame_and_its_profile() {
    let mut t = terminal();
    t.advance(b"tester@target-a:~$ htop\r\n");
    for part in [ENTER, METERS, PROCESSES, KEY_BAR] {
        t.advance(part);
    }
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
        GridPoint { row: 6, col: 3 },
        none,
    );
    assert_eq!(click.unwrap(), b"\x1b[<0;4;7M");

    let rows = screen(&*t);
    assert!(rows[0].starts_with("  0[|||||||"), "{rows:?}");
    assert_eq!(run_at(&*t, 0, 2).fg, TermColor::Indexed(6));
    assert_eq!(run_at(&*t, 0, 4).fg, TermColor::Indexed(2));
    assert_eq!(run_at(&*t, 0, 9).fg, TermColor::Indexed(1));
    assert!(rows[0][42..].starts_with("Tasks: 42, 87 thr; 1 running"));
    let header = run_at(&*t, 5, 4);
    assert_eq!(
        (header.fg, header.bg),
        (TermColor::Indexed(0), TermColor::Indexed(2))
    );
    assert!(rows[5].contains("CPU%▽MEM%"));
    assert_eq!(
        run_at(&*t, 6, 3).bg,
        TermColor::Indexed(6),
        "the selected row"
    );
    assert_eq!(
        run_at(&*t, 7, 66).fg,
        TermColor::Indexed(8),
        "the dimmed path"
    );
    assert!(rows[23].starts_with("F1Help  F2Setup F3SearchF4FilterF5Tree"));
    assert_eq!(run_at(&*t, 23, 2).bg, TermColor::Indexed(6));
    assert_eq!(run_at(&*t, 23, 0).bg, TermColor::Default);

    let profiles = TuiProfileSet::builtin();
    let htop = profiles
        .active_profile(command.as_deref(), &t.title(), t.is_alt_screen())
        .unwrap();
    let quit = htop.buttons.iter().find(|b| b.keys == "q").unwrap();
    assert_eq!(profiles.encode_button(&*t, quit).unwrap(), b"q");

    t.advance(LEAVE);
    assert!(!t.is_alt_screen());
    assert_eq!(t.mouse_reporting(), MouseReporting::Off);
    assert_eq!(t.encode_key(&Key::Up, none), b"\x1b[A");
    assert_ne!(t.cursor().shape, CursorShape::Hidden);
    assert_eq!(screen(&*t)[0], "tester@target-a:~$ htop");
}
