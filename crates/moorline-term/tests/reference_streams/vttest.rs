//! Hand-written screens in the style of vttest's menus 1 (cursor movement), 2 (screen
//! features), 3 (character sets) and 8 (insert/delete): each fragment draws with one family of
//! control sequences and the screen must come out exactly so. Real vttest output for menu 1 is
//! in `vttest_recorded.rs`.

use crate::common::{run_at, screen, terminal};
use moorline_api::term::Underline;

#[test]
fn decaln_fills_the_screen_and_erases_cut_it() {
    let mut t = terminal();
    t.advance(b"\x1b#8");
    assert!(screen(&*t).iter().all(|row| *row == "E".repeat(80)));
    t.advance(b"\x1b[3;3H\x1b[1K\x1b[5;10H\x1b[K\x1b[7;1H\x1b[2K\x1b[10;5H\x1b[3X");
    let rows = screen(&*t);
    assert_eq!(rows[2], format!("   {}", "E".repeat(77)));
    assert_eq!(rows[4], "E".repeat(9));
    assert_eq!(rows[6], "");
    assert_eq!(rows[9], format!("EEEE   {}", "E".repeat(73)));
}

#[test]
fn relative_cursor_moves_draw_a_box() {
    let mut t = terminal();
    t.advance(b"\x1b[2J\x1b[2;2H+--------+");
    t.advance("\x1b[B\x1b[D|".repeat(4).as_bytes());
    t.advance(b"\x1b[7;2H+--------+\x1b[6;2H");
    t.advance("|\x1b[D\x1b[A".repeat(4).as_bytes());
    t.advance(b"\x1b[4;4Hhi");
    let rows = screen(&*t);
    assert_eq!(rows[0], "");
    assert_eq!(rows[1], " +--------+");
    assert_eq!(rows[2], " |        |");
    assert_eq!(rows[3], " | hi     |");
    assert_eq!(rows[5], " |        |");
    assert_eq!(rows[6], " +--------+");
}

#[test]
fn autowrap_on_and_off() {
    let mut t = terminal();
    t.advance(&[b'x'; 85]);
    t.advance(b"\r\n\x1b[?7l");
    t.advance(&[b'y'; 79]);
    t.advance(b"abc\x1b[?7h");
    let rows = screen(&*t);
    assert_eq!(rows[0], "x".repeat(80));
    assert_eq!(rows[1], "xxxxx");
    assert!(t.visible_lines()[0].wrapped);
    assert_eq!(
        rows[2],
        format!("{}c", "y".repeat(79)),
        "no wrap: the last column is overwritten"
    );
    assert_eq!(rows[3], "");
}

#[test]
fn scrolling_region_keeps_the_rest_of_the_screen() {
    let mut t = terminal();
    t.advance(b"\x1b[2J\x1b[Htop\x1b[24;1Hbottom\x1b[5;10r\x1b[10;1H");
    for n in 0..8 {
        t.advance(format!("\r\nline{n}").as_bytes());
    }
    let rows = screen(&*t);
    assert_eq!(rows[0], "top");
    assert_eq!(rows[23], "bottom");
    let region: Vec<&str> = rows[4..10].iter().map(String::as_str).collect();
    assert_eq!(
        region,
        ["line2", "line3", "line4", "line5", "line6", "line7"]
    );
    assert_eq!(t.scrollback_len(), 0, "lines leaving a region are dropped");
    t.advance(b"\x1b[5;1H\x1bM\x1b[r");
    let rows = screen(&*t);
    assert_eq!(rows[4], "");
    assert_eq!(rows[5], "line2");
    assert_eq!(rows[9], "line6");
}

#[test]
fn index_reverse_index_and_next_line() {
    let mut t = terminal();
    t.advance(b"\x1b[2J\x1b[Hone\x1bEtwo\x1bDthree\x1b[H\x1bM");
    let rows = screen(&*t);
    assert_eq!(&rows[..4], ["", "one", "two", "   three"]);
}

#[test]
fn insert_and_delete_characters_and_lines() {
    let mut t = terminal();
    t.advance(b"\x1b[2J\x1b[Habcdef\x1b[1;3H\x1b[2@");
    assert_eq!(screen(&*t)[0], "ab  cdef");
    t.advance(b"\x1b[1;1H\x1b[3P");
    assert_eq!(screen(&*t)[0], " cdef");
    t.advance(b"\x1b[2;1Hrow2\x1b[3;1Hrow3\x1b[2;1H\x1b[L");
    assert_eq!(&screen(&*t)[1..4], ["", "row2", "row3"]);
    t.advance(b"\x1b[2;1H\x1b[2M");
    assert_eq!(&screen(&*t)[1..3], ["row3", ""]);
}

#[test]
fn origin_mode_addresses_inside_the_margins() {
    let mut t = terminal();
    t.advance(b"\x1b[2J\x1b[5;10r\x1b[?6h\x1b[1;1HX\x1b[20;1HY\x1b[?6l\x1b[r");
    let rows = screen(&*t);
    assert_eq!(rows[4], "X");
    assert_eq!(rows[9], "Y", "rows past the bottom margin clamp to it");
    assert_eq!(rows[0], "");
}

#[test]
fn tab_stops_can_be_cleared_and_set() {
    let mut t = terminal();
    t.advance(b"\x1b[2J\x1b[Ha\tb\x1b[3g\x1b[2;6H\x1bH\r\tc\x1b[3;1H\td");
    assert_eq!(&screen(&*t)[..3], ["a       b", "     c", "     d"]);
}

#[test]
fn save_and_restore_cursor_keeps_attributes() {
    let mut t = terminal();
    t.advance(b"\x1b[2J\x1b[5;5H\x1b[1m\x1b7\x1b[m\x1b[10;10Hplain\x1b8bold");
    let bold = run_at(&*t, 4, 4);
    assert_eq!(bold.text, "bold");
    assert!(bold.attrs.bold);
    assert!(!run_at(&*t, 9, 9).attrs.bold);
}

#[test]
fn dec_special_graphics_draw_lines() {
    let mut t = terminal();
    t.advance(b"\x1b[2J\x1b[H\x1b(0lqqk\r\nx  x\r\nmqqj\x1b(B ok");
    assert_eq!(&screen(&*t)[..3], ["┌──┐", "│  │", "└──┘ ok"]);
}

#[test]
fn graphic_rendition() {
    let mut t = terminal();
    t.advance(
        b"\x1b[2J\x1b[H\x1b[1mB\x1b[0m\x1b[4mU\x1b[0m\x1b[5mK\x1b[0m\x1b[7mR\x1b[0m\
          \x1b[2mD\x1b[22m\x1b[3mI\x1b[23m\x1b[9mS\x1b[29m\x1b[53mO\x1b[55m\x1b[21mW\x1b[24m\
          \x1b[8mH\x1b[28m\x1b[1;4;5;7mA",
    );
    let attrs = |col| run_at(&*t, 0, col).attrs;
    assert!(attrs(0).bold);
    assert_eq!(attrs(1).underline, Underline::Single);
    assert!(attrs(2).blink);
    assert!(attrs(3).inverse);
    assert!(attrs(4).dim);
    assert!(attrs(5).italic);
    assert!(attrs(6).strikethrough);
    assert!(attrs(7).overline);
    assert_eq!(attrs(8).underline, Underline::Double);
    assert!(attrs(9).invisible);
    let all = attrs(10);
    assert!(all.bold && all.blink && all.inverse && all.underline == Underline::Single);
}

#[test]
fn erase_in_display_both_ways() {
    let mut t = terminal();
    t.advance(b"\x1b[2J\x1b[Haaaa\r\nbbbb\r\ncccc\r\ndddd\x1b[2;3H\x1b[J");
    assert_eq!(&screen(&*t)[..4], ["aaaa", "bb", "", ""]);
    t.advance(b"\x1b[1;2H\x1b[1J");
    assert_eq!(screen(&*t)[0], "  aa");
}
