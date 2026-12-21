use super::WeztermTerminal;
use moorline_api::term::{
    CursorShape, GridPoint, Key, Modifiers, MouseAction, MouseButton, MouseReporting,
    SelectionMode, TermColor, TermEvent, TermSize, TerminalModel, Underline,
};

const SIZE: TermSize = TermSize {
    cols: 80,
    rows: 24,
    cell_width_px: 8,
    cell_height_px: 16,
};
const NONE: Modifiers = Modifiers {
    shift: false,
    alt: false,
    ctrl: false,
    super_: false,
};

fn terminal() -> WeztermTerminal {
    WeztermTerminal::new(SIZE, 1000)
}

fn text_of(terminal: &WeztermTerminal) -> Vec<String> {
    terminal
        .visible_lines()
        .iter()
        .map(|line| line.runs.iter().map(|run| run.text.as_str()).collect())
        .collect()
}

fn at(row: i64, col: u16) -> GridPoint {
    GridPoint { row, col }
}

#[test]
fn text_lands_on_the_grid_with_colours_merged_into_runs() {
    let mut t = terminal();
    t.advance(b"plain \x1b[1;31mbold red\x1b[0m \x1b[38;5;208m256\x1b[38;2;255;128;0mrgb\x1b[4:3mcurly\x1b[m");
    let lines = t.visible_lines();
    assert_eq!(lines.len(), 24);
    let runs = &lines[0].runs;
    let texts: Vec<&str> = runs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(texts, ["plain ", "bold red", " ", "256", "rgb", "curly"]);
    assert_eq!(runs[1].fg, TermColor::Indexed(1));
    assert!(runs[1].attrs.bold);
    assert_eq!(runs[3].fg, TermColor::Indexed(208));
    assert_eq!(runs[4].fg, TermColor::Rgb(255, 128, 0));
    assert_eq!(runs[5].attrs.underline, Underline::Curly);
    assert_eq!(runs[5].col, 21);
    assert!(lines[1].runs.is_empty(), "blank rows carry no runs");
}

#[test]
fn wide_characters_take_two_cells() {
    let mut t = terminal();
    t.advance("a界b".as_bytes());
    let run = &t.visible_lines()[0].runs[0];
    assert_eq!((run.text.as_str(), run.cells), ("a界b", 4));
    assert_eq!(t.cursor().col, 4);
}

#[test]
fn output_scrolls_into_the_scrollback_and_regex_search_finds_it() {
    let mut t = terminal();
    for n in 0..100 {
        t.advance(format!("line {n}\r\n").as_bytes());
    }
    assert_eq!(t.scrollback_len(), 77);
    let found = t.search(r"^line 3$", true, true);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].start, at(-74, 0));
    assert_eq!(found[0].end, at(-74, 5));
    assert_eq!(t.search("LINE 9", false, false).len(), 11);
    assert!(
        t.search("(", true, true).is_empty(),
        "a broken regex finds nothing"
    );
    t.scroll_to(1000);
    assert_eq!(t.scroll_offset(), 77);
    assert_eq!(text_of(&t)[0], "line 0");
}

#[test]
fn scrolled_back_view_stays_on_its_lines_while_output_arrives() {
    let mut t = terminal();
    for n in 0..50 {
        t.advance(format!("{n}\r\n").as_bytes());
    }
    t.scroll_to(10);
    let first = text_of(&t)[0].clone();
    t.advance(b"more\r\nand more\r\n");
    assert_eq!(text_of(&t)[0], first);
    assert_eq!(t.scroll_offset(), 12);
    t.scroll_to(0);
    assert_eq!(t.cursor().row, 23);
}

#[test]
fn scrollback_is_capped() {
    let mut t = WeztermTerminal::new(SIZE, 10);
    for n in 0..100 {
        t.advance(format!("{n}\r\n").as_bytes());
    }
    assert_eq!(t.scrollback_len(), 10);
}

#[test]
fn selection_modes_extract_text_across_soft_wraps() {
    let mut t = terminal();
    t.advance(b"hello world /var/log/app.log\r\nsecond line\r\n");
    t.advance(&[b'x'; 100]);
    t.select(at(0, 6), at(1, 5), SelectionMode::Simple);
    assert_eq!(
        t.selection_text().unwrap(),
        "world /var/log/app.log\nsecond"
    );
    t.select(at(0, 15), at(0, 15), SelectionMode::Word);
    assert_eq!(t.selection_text().unwrap(), "/var/log/app.log");
    assert_eq!(t.selection_range(), Some((at(0, 12), at(0, 27))));
    t.select(at(1, 0), at(0, 3), SelectionMode::Line);
    assert_eq!(
        t.selection_text().unwrap(),
        "hello world /var/log/app.log\nsecond line"
    );
    t.select(at(0, 0), at(1, 3), SelectionMode::Block);
    assert_eq!(t.selection_text().unwrap(), "hell\nseco");
    t.select(at(3, 5), at(3, 5), SelectionMode::Word);
    assert_eq!(
        t.selection_text().unwrap().len(),
        100,
        "a wrapped word selects whole"
    );
    t.clear_selection();
    assert!(t.selection_text().is_none());
}

#[test]
fn text_in_rows_joins_soft_wraps() {
    let mut t = terminal();
    t.advance(&[b'y'; 90]);
    t.advance(b"\r\nnext   \r\n");
    assert_eq!(t.text_in_rows(0, 2), format!("{}\nnext", "y".repeat(90)));
    assert!(t.visible_lines()[0].wrapped);
}

#[test]
fn queries_are_answered_from_advance() {
    let mut t = terminal();
    assert_eq!(t.advance(b"\x1b[c"), b"\x1b[?65;4;6;18;22;52c");
    assert_eq!(t.advance(b"abc\x1b[6n"), b"\x1b[1;4R");
    t.advance(b"\x1b[?2004h");
    assert_eq!(
        t.advance(b"\x1b[5n"),
        b"\x1b[0n",
        "bracketed paste does not leak"
    );
    assert!(t.advance(b"plain text").is_empty());
    // A query split across two reads is answered when it completes.
    assert!(t.advance(b"\x1b[").is_empty());
    assert_eq!(t.advance(b"5n"), b"\x1b[0n");
    let version = String::from_utf8(t.advance(b"\x1b[>q")).unwrap();
    assert!(version.starts_with("\x1bP>|Moorline "), "{version:?}");
}

#[test]
fn osc_sequences_become_events() {
    let mut t = terminal();
    t.advance(b"\x07\x07\x1b]0;deploy@web-1: ~\x07\x1b]7;file://web-1/srv/my%20site\x07");
    t.advance(b"\x1b]52;c;aGVsbG8=\x07\x1b]777;notify;Build;done\x07\x1b]9;plain\x07");
    let events = t.take_events();
    assert_eq!(
        events,
        vec![
            TermEvent::Bell,
            TermEvent::Title("deploy@web-1: ~".into()),
            TermEvent::WorkingDirectory("/srv/my site".into()),
            TermEvent::ClipboardWrite("hello".into()),
            TermEvent::Notify {
                title: "Build".into(),
                body: "done".into()
            },
            TermEvent::Notify {
                title: String::new(),
                body: "plain".into()
            },
        ]
    );
    assert_eq!(t.title(), "deploy@web-1: ~");
    assert!(t.take_events().is_empty());
    t.advance(b"\x1b]52;p;aGVsbG8=\x07");
    assert!(
        t.take_events().is_empty(),
        "the primary selection is not ours"
    );
}

#[test]
fn alternate_screen_reports_the_command_read_off_the_prompt() {
    let mut t = terminal();
    t.advance(b"tester@target-a:~$ nano /etc/hosts\r\n\x1b[?1049h\x1b[H\x1b[2J  GNU nano");
    assert!(t.is_alt_screen());
    assert_eq!(
        t.take_events(),
        vec![
            TermEvent::CommandStarted {
                command: Some("nano /etc/hosts".into())
            },
            TermEvent::AltScreen(true)
        ]
    );
    assert!(t.command_zones().is_empty());
    t.advance(b"\x1b[?1049l");
    assert_eq!(
        t.take_events(),
        vec![
            TermEvent::AltScreen(false),
            TermEvent::CommandFinished { exit_code: None }
        ]
    );
    assert_eq!(text_of(&t)[0], "tester@target-a:~$ nano /etc/hosts");
}

#[test]
fn osc133_zones_carry_the_typed_command_and_exit_code() {
    let mut t = terminal();
    let prompt = "\x1b]133;A\x07$ \x1b]133;B\x07";
    t.advance(format!("{prompt}ls -l\r\n\x1b]133;C\x07a\r\nb\r\n\x1b]133;D;2\x07").as_bytes());
    t.advance(format!("{prompt}vim x\r\n\x1b]133;C\x07\x1b[?1049h").as_bytes());
    let events = t.take_events();
    assert_eq!(
        events,
        vec![
            TermEvent::CommandStarted {
                command: Some("ls -l".into())
            },
            TermEvent::CommandFinished { exit_code: Some(2) },
            TermEvent::CommandStarted {
                command: Some("vim x".into())
            },
            TermEvent::AltScreen(true),
        ],
        "no second start for the alternate screen of a known command"
    );
    t.advance(b"\x1b[?1049l");
    let zones = t.command_zones();
    assert_eq!(zones.len(), 2);
    assert_eq!(
        (
            zones[0].prompt_start,
            zones[0].output_start,
            zones[0].output_end
        ),
        (0, Some(1), Some(3))
    );
    assert_eq!(zones[0].exit_code, Some(2));
    assert_eq!(t.text_in_rows(1, 2), "a\nb");
}

#[test]
fn keys_follow_cursor_mode_and_the_kitty_protocol() {
    let mut t = terminal();
    let ctrl = Modifiers { ctrl: true, ..NONE };
    assert_eq!(t.encode_key(&Key::Char('o'), ctrl), b"\x0f");
    assert_eq!(t.encode_key(&Key::Up, NONE), b"\x1b[A");
    assert_eq!(t.encode_key(&Key::Enter, NONE), b"\r");
    assert_eq!(t.encode_key(&Key::F(5), NONE), b"\x1b[15~");
    t.advance(b"\x1b[?1h");
    assert_eq!(t.encode_key(&Key::Up, NONE), b"\x1bOA");
    t.advance(b"\x1b[>1u");
    assert_eq!(t.encode_key(&Key::Escape, NONE), b"\x1b[27u");
    assert_eq!(t.encode_key(&Key::Char('c'), ctrl), b"\x1b[99;5u");
    assert_eq!(
        t.encode_key(&Key::Up, NONE),
        b"\x1bOA",
        "unmodified arrows stay legacy"
    );
    assert_eq!(t.advance(b"\x1b[?u"), b"\x1b[?1u");
    t.advance(b"\x1b[<u");
    assert_eq!(t.encode_key(&Key::Escape, NONE), b"\x1b");
}

#[test]
fn paste_mouse_and_focus_follow_the_modes() {
    let mut t = terminal();
    assert_eq!(t.encode_paste("a\nb\r\nc"), b"a\rb\rc");
    assert!(t.encode_focus(false).is_none());
    assert_eq!(t.mouse_reporting(), MouseReporting::Off);
    let press = (MouseButton::Left, MouseAction::Press);
    assert!(t.encode_mouse(press.0, press.1, at(2, 4), NONE).is_none());
    t.advance(b"\x1b[?2004h\x1b[?1004h\x1b[?1000h");
    assert_eq!(t.encode_paste("x\x1b[201~y"), b"\x1b[200~x[201~y\x1b[201~");
    assert_eq!(t.encode_focus(true).unwrap(), b"\x1b[I");
    assert_eq!(t.mouse_reporting(), MouseReporting::Click);
    let x10 = t.encode_mouse(press.0, press.1, at(2, 4), NONE).unwrap();
    assert_eq!(x10, b"\x1b[M\x20\x25\x23");
    t.advance(b"\x1b[?1006h\x1b[?1002h");
    let sgr = t.encode_mouse(press.0, press.1, at(2, 4), NONE).unwrap();
    assert_eq!(sgr, b"\x1b[<0;5;3M");
    let release = t.encode_mouse(MouseButton::Left, MouseAction::Release, at(2, 4), NONE);
    assert_eq!(release.unwrap(), b"\x1b[<0;5;3m");
}

#[test]
fn wheel_in_an_alternate_screen_without_mouse_becomes_arrows() {
    let mut t = terminal();
    let wheel = |t: &WeztermTerminal| {
        t.encode_mouse(MouseButton::WheelDown, MouseAction::Press, at(1, 1), NONE)
    };
    assert!(
        wheel(&t).is_none(),
        "the primary screen scrolls the scrollback"
    );
    t.advance(b"\x1b[?1049h");
    assert_eq!(wheel(&t).unwrap(), b"\x1b[B");
}

#[test]
fn damage_reports_changed_rows_and_scrolling() {
    let mut t = terminal();
    assert!(t.take_damage().full);
    t.advance(b"\x1b[5;1Hx");
    let damage = t.take_damage();
    assert!(!damage.full);
    assert!(damage.rows.contains(&4), "{damage:?}");
    t.advance(b"\x1b[24;1H\r\n\r\n");
    let damage = t.take_damage();
    assert_eq!(damage.scrolled_by, 2);
    assert!(damage.rows.contains(&22) && damage.rows.contains(&23));
    t.resize(TermSize { cols: 100, ..SIZE });
    assert!(t.take_damage().full);
}

#[test]
fn cursor_shape_and_visibility() {
    let mut t = terminal();
    assert_eq!(t.cursor().shape, CursorShape::Block);
    t.advance(b"\x1b[6 q");
    let cursor = t.cursor();
    assert_eq!((cursor.shape, cursor.blinking), (CursorShape::Bar, false));
    t.advance(b"\x1b[?25l");
    assert_eq!(t.cursor().shape, CursorShape::Hidden);
}

#[test]
fn hyperlinks_and_redefined_colours() {
    let mut t = terminal();
    t.advance(b"see \x1b]8;;https://example.com/a\x07docs\x1b]8;;\x07 \x1b[32mok");
    assert_eq!(
        t.hyperlink_at(at(0, 5)).as_deref(),
        Some("https://example.com/a")
    );
    assert!(t.hyperlink_at(at(0, 1)).is_none());
    let runs = &t.visible_lines()[0].runs;
    assert_eq!(runs[1].hyperlink.as_deref(), Some("https://example.com/a"));
    assert_eq!(runs.last().unwrap().fg, TermColor::Indexed(2));
    t.advance(b"\x1b]4;2;rgb:12/34/56\x07");
    let runs = &t.visible_lines()[0].runs;
    assert_eq!(runs.last().unwrap().fg, TermColor::Rgb(0x12, 0x34, 0x56));
}

#[test]
fn reverse_video_covers_the_whole_row() {
    let mut t = terminal();
    t.advance(b"\x1b[?5hab");
    let runs = &t.visible_lines()[0].runs;
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].cells, 80);
    assert!(runs[0].attrs.inverse);
}

#[test]
fn shells_that_send_only_b_c_and_d_still_get_one_zone_per_command() {
    let mut t = terminal();
    for (command, status) in [("make", 0), ("make test", 1)] {
        let line =
            format!("$ \x1b]133;B\x07{command}\r\n\x1b]133;C\x07out\r\n\x1b]133;D;{status}\x07");
        t.advance(line.as_bytes());
    }
    let finished: Vec<TermEvent> = t
        .take_events()
        .into_iter()
        .filter(|event| matches!(event, TermEvent::CommandFinished { .. }))
        .collect();
    assert_eq!(
        finished,
        vec![
            TermEvent::CommandFinished { exit_code: Some(0) },
            TermEvent::CommandFinished { exit_code: Some(1) }
        ]
    );
    let commands: Vec<Option<String>> = t.command_zones().into_iter().map(|z| z.command).collect();
    assert_eq!(commands, [Some("make".into()), Some("make test".into())]);
}

#[test]
fn a_right_hand_prompt_does_not_start_the_command_twice() {
    let mut t = terminal();
    t.advance(b"\x1b]133;A\x07$ \x1b]133;B\x07vim x                10:42\r\n");
    t.advance(b"\x1b]133;C\x07\x1b[?1049h");
    let starts = t
        .take_events()
        .into_iter()
        .filter(|event| matches!(event, TermEvent::CommandStarted { .. }))
        .count();
    assert_eq!(starts, 1);
}

#[test]
fn a_storm_of_titles_keeps_the_last_one() {
    let mut t = terminal();
    let storm: String = (0..3000).map(|n| format!("\x1b]2;title {n}\x07")).collect();
    t.advance(storm.as_bytes());
    assert_eq!(t.title(), "title 2999");
    assert_eq!(t.take_events(), vec![TermEvent::Title("title 2999".into())]);
}

#[test]
fn long_notifications_are_cut() {
    let mut t = terminal();
    t.advance(format!("\x1b]9;{}\x07", "x".repeat(5000)).as_bytes());
    let events = t.take_events();
    let Some(TermEvent::Notify { body, .. }) = events.first() else {
        panic!("{events:?}");
    };
    assert_eq!(body.len(), 1024);
}

#[test]
fn rows_far_outside_the_screen_are_harmless() {
    let mut t = terminal();
    t.advance(b"text\r\n");
    for mode in [
        SelectionMode::Simple,
        SelectionMode::Word,
        SelectionMode::Line,
        SelectionMode::Block,
    ] {
        t.select(at(i64::MIN, 0), at(i64::MAX, u16::MAX), mode);
        let _ = t.selection_text();
        let _ = t.selection_range();
        t.select(at(i64::MAX, 3), at(i64::MAX, 3), mode);
        let _ = t.selection_text();
    }
    let everything = t.text_in_rows(i64::MIN, i64::MAX);
    assert_eq!(
        everything,
        format!("text{}", "\n".repeat(23)),
        "rows joined by newlines"
    );
    assert!(t.hyperlink_at(at(i64::MAX, 0)).is_none());
}

#[test]
fn a_double_click_on_a_huge_word_stops_growing() {
    let mut t = WeztermTerminal::new(SIZE, 2000);
    t.advance(&[b'a'; 20_000]);
    t.select(at(0, 0), at(0, 0), SelectionMode::Word);
    let word = t.selection_text().unwrap();
    // Left: capped; right: up to the blob's end.
    let clicked = t.scrollback_len() * 80;
    assert_eq!(word.len(), 4096 + 1 + (20_000 - clicked - 1));
}

#[test]
fn osc7_paths_longer_than_the_limit_are_dropped() {
    let mut t = terminal();
    let path = |chars: usize| format!("/{}", "a".repeat(chars - 1));
    t.advance(format!("\x1b]7;file://host{}\x07", path(4097)).as_bytes());
    assert!(t.take_events().is_empty());
    t.advance(format!("\x1b]7;file://host{}\x07", path(4096)).as_bytes());
    assert_eq!(
        t.take_events(),
        vec![TermEvent::WorkingDirectory(path(4096))]
    );
}

#[test]
fn clipboard_writes_larger_than_the_limit_are_dropped() {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    let mut t = terminal();
    let osc52 = |bytes: usize| format!("\x1b]52;c;{}\x07", STANDARD.encode(vec![b'x'; bytes]));
    t.advance(osc52((1 << 20) + 1).as_bytes());
    assert!(t.take_events().is_empty());
    t.advance(osc52(1 << 20).as_bytes());
    assert_eq!(
        t.take_events(),
        vec![TermEvent::ClipboardWrite("x".repeat(1 << 20))]
    );
}

#[test]
fn the_command_is_looked_for_only_a_few_rows_above_the_cursor() {
    let guessed = |blank_rows: usize| {
        let mut t = terminal();
        let newlines = "\r\n".repeat(blank_rows + 1);
        t.advance(format!("me@host:~$ htop{newlines}\x1b[?1049h").as_bytes());
        t.take_events()
            .into_iter()
            .any(|event| matches!(event, TermEvent::CommandStarted { .. }))
    };
    assert!(guessed(6));
    assert!(!guessed(9), "eight rows at most");
}

/// The view tells the model its theme's default colours with OSC 10/11/12 (TERM-2): queries then
/// get the theme, and nothing on screen turns into fixed RGB.
#[test]
fn theme_colours_set_by_the_view_answer_colour_queries() {
    let mut t = terminal();
    t.advance(b"\x1b[32mok\x1b[0m plain");
    let dark = String::from_utf8(t.advance(b"\x1b]11;?\x1b\\")).unwrap();
    t.advance(b"\x1b]10;rgb:1010/2020/3030\x1b\\\x1b]11;rgb:fafa/f9f9/f8f8\x1b\\");
    t.advance(b"\x1b]12;rgb:0101/0202/0303\x1b\\");
    let replies = |t: &mut WeztermTerminal, query: &[u8]| String::from_utf8(t.advance(query));
    let background = replies(&mut t, b"\x1b]11;?\x1b\\").unwrap();
    assert_ne!(background, dark);
    assert!(background.contains("fafa/f9f9/f8f8"), "{background:?}");
    let foreground = replies(&mut t, b"\x1b]10;?\x07").unwrap();
    assert!(foreground.contains("1010/2020/3030"), "{foreground:?}");
    let cursor = replies(&mut t, b"\x1b]12;?\x07").unwrap();
    assert!(cursor.contains("0101/0202/0303"), "{cursor:?}");
    let runs = &t.visible_lines()[0].runs;
    assert_eq!(runs[0].fg, TermColor::Indexed(2));
    assert_eq!(runs[1].fg, TermColor::Default);
    assert_eq!(runs[1].bg, TermColor::Default);
}
