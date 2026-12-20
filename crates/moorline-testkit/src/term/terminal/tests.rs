use super::*;
use moorline_api::term::{
    GridPoint, Key, Modifiers, MouseReporting, SelectionMode, TermColor, TermEvent, TerminalModel,
    Underline,
};

const SIZE: TermSize = TermSize {
    cols: 80,
    rows: 24,
    cell_width_px: 8,
    cell_height_px: 16,
};

fn text_of(terminal: &FakeTerminal) -> Vec<String> {
    terminal
        .visible_lines()
        .iter()
        .map(|line| line.runs.iter().map(|run| run.text.as_str()).collect())
        .collect()
}

#[test]
fn demo_screen_has_colours_a_link_an_image_and_zones() {
    let terminal = FakeTerminal::demo(SIZE, 1000);
    let lines = terminal.visible_lines();
    let link_row = lines
        .iter()
        .find(|line| line.runs.iter().any(|run| run.hyperlink.is_some()))
        .map(|line| line.row)
        .unwrap();
    let link = terminal.hyperlink_at(GridPoint {
        row: link_row,
        col: 8,
    });
    assert_eq!(link.as_deref(), Some(DEMO_LINK));
    let runs: Vec<_> = lines.iter().flat_map(|line| line.runs.iter()).collect();
    assert!(runs.iter().any(|run| run.fg == TermColor::Rgb(255, 128, 0)));
    assert!(
        runs.iter()
            .any(|run| run.attrs.underline == Underline::Curly)
    );
    assert_eq!(terminal.images().len(), 1);
    assert_eq!(terminal.command_zones().len(), 3);
    assert_eq!(terminal.title(), "deploy@web-1: ~");
    assert!(terminal.cursor().col > 0);
}

#[test]
fn output_scrolls_into_scrollback_and_search_finds_it() {
    let mut terminal = FakeTerminal::blank(SIZE, 100);
    for n in 0..60 {
        terminal.advance(format!("line {n}\r\n").as_bytes());
    }
    assert_eq!(terminal.scrollback_len(), 37);
    let found = terminal.search("line 3$", true, true);
    assert_eq!(found.len(), 1);
    assert!(found[0].start.row < 0, "line 3 is in the scrollback");
    assert_eq!(terminal.search("LINE 5", false, false).len(), 11);
    terminal.scroll_to(1000);
    assert_eq!(terminal.scroll_offset(), 37);
    assert_eq!(text_of(&terminal)[0], "line 0");
}

#[test]
fn scrollback_is_capped() {
    let mut terminal = FakeTerminal::blank(SIZE, 10);
    for n in 0..100 {
        terminal.advance(format!("{n}\n").as_bytes());
    }
    assert_eq!(terminal.scrollback_len(), 10);
}

#[test]
fn selection_modes_extract_text() {
    let mut terminal = FakeTerminal::blank(SIZE, 100);
    terminal.advance(b"hello world\r\nsecond line\r\n");
    let at = |row, col| GridPoint { row, col };
    terminal.select(at(0, 6), at(1, 5), SelectionMode::Simple);
    assert_eq!(terminal.selection_text().unwrap(), "world\nsecond");
    terminal.select(at(0, 7), at(0, 7), SelectionMode::Word);
    assert_eq!(terminal.selection_text().unwrap(), "world");
    terminal.select(at(1, 0), at(0, 0), SelectionMode::Line);
    assert_eq!(
        terminal.selection_text().unwrap(),
        "hello world\nsecond line"
    );
    terminal.select(at(0, 0), at(1, 3), SelectionMode::Block);
    assert_eq!(terminal.selection_text().unwrap(), "hell\nseco");
    terminal.clear_selection();
    assert!(terminal.selection_text().is_none());
}

#[test]
fn modes_change_input_encoding_and_raise_events() {
    let mut terminal = FakeTerminal::blank(SIZE, 100);
    let none = Modifiers::default();
    assert_eq!(terminal.encode_paste("x"), b"x");
    assert!(terminal.encode_focus(true).is_none());
    terminal.advance(b"\x1b[?2004h\x1b[?1004h\x1b[?1h\x1b[?1000;1006h\x1b[?1049h");
    assert_eq!(terminal.encode_paste("x"), b"\x1b[200~x\x1b[201~");
    assert_eq!(terminal.encode_focus(true).unwrap(), b"\x1b[I");
    assert_eq!(terminal.encode_key(&Key::Up, none), b"\x1bOA");
    assert_eq!(terminal.mouse_reporting(), MouseReporting::Click);
    assert!(terminal.is_alt_screen());
    terminal.advance(b"\x1b[?1049l\x07\x1b]7;file://web-1/srv/www\x07");
    let events = terminal.take_events();
    assert!(events.contains(&TermEvent::AltScreen(true)));
    assert!(events.contains(&TermEvent::AltScreen(false)));
    assert!(events.contains(&TermEvent::Bell));
    assert!(events.contains(&TermEvent::WorkingDirectory("/srv/www".into())));
    assert!(terminal.take_events().is_empty());
}

#[test]
fn answers_cursor_position_and_device_attribute_queries() {
    let mut terminal = FakeTerminal::blank(SIZE, 100);
    terminal.advance(b"abc");
    assert_eq!(terminal.advance(b"\x1b[6n"), b"\x1b[1;4R");
    assert_eq!(terminal.advance(b"\x1b[c"), b"\x1b[?62;22c");
    terminal.advance(b"\x1b]52;c;aGVsbG8=\x07\x1b]777;notify;Build;done\x07");
    let events = terminal.take_events();
    assert!(events.contains(&TermEvent::ClipboardWrite("hello".into())));
    assert!(events.contains(&TermEvent::Notify {
        title: "Build".into(),
        body: "done".into()
    }));
}

#[test]
fn backspace_and_erase_edit_the_current_line() {
    let mut terminal = FakeTerminal::blank(SIZE, 100);
    terminal.advance(b"abcd\x08\x08\x1b[Kxy\r\n12345\r\x1b[2K9");
    assert_eq!(text_of(&terminal), vec!["abxy", "9"]);
    let damage = terminal.take_damage();
    assert!(damage.full);
    assert!(!terminal.take_damage().full);
}
