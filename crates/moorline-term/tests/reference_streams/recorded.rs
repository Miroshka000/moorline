//! Output recorded on testenv `target-a` through a pty (`script`, 80×24, xterm-256color).

use crate::common::{find, run_at, screen, sized, terminal};
use moorline_api::term::{CursorShape, Key, Modifiers, TermColor, TermEvent};

/// `ls --color=auto -l /etc`.
const LS: &[u8] = include_bytes!("../streams/ls_color.bin");
/// procps-ng `top -n 1`: ncurses on the primary screen.
const TOP: &[u8] = include_bytes!("../streams/top.bin");
/// `busybox vi /etc/os-release`, then `:q!`.
const VI: &[u8] = include_bytes!("../streams/busybox_vi.bin");

fn position(rows: &[String], pattern: &str) -> (i64, u16) {
    let row = rows
        .iter()
        .position(|row| row.contains(pattern))
        .unwrap_or_else(|| panic!("{pattern:?} is not on screen"));
    let col = rows[row].find(pattern).unwrap();
    (row as i64, col as u16)
}

#[test]
fn ls_color_paints_directories_and_links() {
    let mut t = sized(80, 120);
    t.advance(LS);
    let rows = screen(&*t);
    assert_eq!(rows[0], "total 588");
    let (row, col) = position(&rows, " alternatives");
    let dir = run_at(&*t, row, col + 1);
    assert_eq!(dir.text, "alternatives");
    assert_eq!((dir.fg, dir.attrs.bold), (TermColor::Indexed(4), true));
    let (row, col) = position(&rows, "localtime -> ");
    let link = run_at(&*t, row, col);
    assert_eq!(
        (link.text.as_str(), link.fg),
        ("localtime", TermColor::Indexed(6))
    );
    let (row, col) = position(&rows, "adduser.conf");
    let file = run_at(&*t, row, col);
    assert_eq!(file.fg, TermColor::Default);
    assert!(!file.attrs.bold);
    assert_eq!(t.search(r"\.conf$", true, true).len(), 15);
}

#[test]
fn ls_color_scrolls_off_and_search_still_finds_every_match() {
    let mut t = terminal();
    t.advance(LS);
    assert!(t.scrollback_len() > 80, "113 lines on a 24-row screen");
    let matches = t.search(r"\.conf$", true, true);
    assert_eq!(matches.len(), 15);
    let above = matches.iter().filter(|m| m.start.row < 0).count();
    assert!(above > 0 && above < 15, "{matches:?}");
    let first = &matches[0];
    t.scroll_to(usize::try_from(-first.start.row).unwrap());
    let row = &screen(&*t)[0];
    assert!(row.ends_with(".conf"), "{row:?}");
}

/// `tests/streams/.gitattributes` marks the recordings binary: a checkout with `autocrlf` must
/// not touch their line ends.
#[test]
fn recorded_streams_keep_their_bytes() {
    let lone_lf = |stream: &[u8]| {
        stream
            .windows(2)
            .any(|pair| pair[1] == b'\n' && pair[0] != b'\r')
    };
    assert!(LS.windows(2).any(|pair| pair == b"\r\n"));
    assert!(!lone_lf(LS), "every line of ls ends in CR LF");
}

#[test]
fn procps_top_frame() {
    let mut t = terminal();
    let tail = find(TOP, b"\x1b[J\x1b[?1l");
    t.advance(&TOP[..tail]);
    let none = Modifiers::default();
    assert_eq!(
        t.encode_key(&Key::Up, none),
        b"\x1bOA",
        "top switched cursor keys mode on"
    );
    assert_eq!(t.cursor().shape, CursorShape::Hidden);
    assert!(!t.is_alt_screen(), "procps top draws on the primary screen");
    let rows = screen(&*t);
    assert!(
        rows[0].starts_with("top - 18:59:06 up  5:47,  0 users"),
        "{rows:?}"
    );
    assert!(rows[1].starts_with("Tasks:   6 total,   1 running"));
    let header = run_at(&*t, 6, 4);
    assert!(header.attrs.inverse);
    assert!(header.text.contains("PID USER"));
    let (own, _) = position(&rows, " top");
    assert!(run_at(&*t, own, 3).attrs.bold, "top marks its own process");
    let (tasks, col) = position(&rows, "   6 ");
    assert!(run_at(&*t, tasks, col).attrs.bold);
    t.advance(&TOP[tail..]);
    assert_eq!(t.encode_key(&Key::Up, none), b"\x1b[A");
    assert_ne!(t.cursor().shape, CursorShape::Hidden);
}

#[test]
fn busybox_vi_draws_on_the_alternate_screen() {
    let mut t = terminal();
    let quit = find(VI, b"\x1b[24;1H\x1b[K:q!");
    t.advance(&VI[..quit]);
    assert!(t.is_alt_screen());
    assert_eq!(
        t.take_events(),
        vec![TermEvent::AltScreen(true)],
        "no prompt above, so no command is guessed"
    );
    let rows = screen(&*t);
    assert_eq!(rows[0], "PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"");
    assert_eq!(rows[9], "BUG_REPORT_URL=\"https://bugs.debian.org/\"");
    assert!(rows[10..23].iter().all(|row| row == "~"), "{rows:?}");
    assert_eq!(rows[23], "- /etc/os-release 1/10 10%");
    t.advance(&VI[quit..]);
    assert!(!t.is_alt_screen());
    assert_eq!(t.take_events(), vec![TermEvent::AltScreen(false)]);
    assert!(
        screen(&*t).iter().all(String::is_empty),
        "the primary screen is back"
    );
}
