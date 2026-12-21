//! Real vttest 2.7 output: menu 1 (cursor movements) at 80×24, recorded through `script` in a
//! Debian trixie container, every screen answered with Enter, then `0` to quit. The 132-column
//! passes are skipped: the pty stays 80 wide (wezterm treats DECCOLM as a clear, as xterm does
//! without `allowColumns`).

use crate::common::{screen, terminal};
use moorline_api::term::TerminalModel;

const VTTEST: &[u8] = include_bytes!("../streams/vttest.bin");
const PROMPT: &[u8] = b"Push <RETURN>";

/// The model after each screen of menu 1, in order.
fn screens() -> Vec<Vec<String>> {
    let mut t: Box<dyn TerminalModel> = terminal();
    let mut start = 0;
    let mut screens = Vec::new();
    let ends = VTTEST
        .windows(PROMPT.len())
        .enumerate()
        .filter(|(_, window)| *window == PROMPT)
        .map(|(at, _)| at + PROMPT.len());
    for end in ends {
        t.advance(&VTTEST[start..end]);
        screens.push(screen(&*t));
        start = end;
    }
    t.advance(&VTTEST[start..]);
    assert!(
        screen(&*t)
            .iter()
            .any(|row| row.contains("That's all, folks!"))
    );
    screens
}

#[test]
fn cursor_movements_draw_the_border_and_the_frame_of_es() {
    let screens = screens();
    assert_eq!(screens.len(), 6, "six screens in menu 1");
    let rows = &screens[0];
    assert_eq!(rows[0], "*".repeat(80));
    assert_eq!(rows[23], "*".repeat(80));
    assert_eq!(rows[1], format!("*{}*", "+".repeat(78)));
    assert_eq!(rows[22], rows[1]);
    for row in &rows[2..22] {
        assert!(row.starts_with("*+") && row.ends_with("+*"), "{rows:#?}");
    }
    let frame = format!("*+        {}        +*", "E".repeat(60));
    assert_eq!((&rows[8], &rows[15]), (&frame, &frame));
    for row in &rows[9..15] {
        assert_eq!(&row[10..11], "E");
        assert_eq!(&row[69..70], "E");
    }
    assert!(rows[10].contains("E The screen should be cleared,  and have an unbroken bor- E"));
    assert!(rows[13].contains("E with  one (1) free position around it.    Push <RETURN>  E"));
}

#[test]
fn autowrap_mixed_with_controls_keeps_both_margins() {
    let rows = &screens()[2];
    assert_eq!(
        rows[0],
        "Test of autowrap, mixing control and print characters."
    );
    for (row, letter) in rows[2..20].iter().zip('I'..='Z') {
        let lower = letter.to_ascii_lowercase();
        assert_eq!(*row, format!("{letter}{}{lower}", " ".repeat(78)));
    }
}

#[test]
fn controls_inside_escape_sequences_and_leading_zeros() {
    let screens = screens();
    let rows = &screens[4];
    assert_eq!(rows[1], "Below should be four identical lines:");
    assert!(
        rows[3..7].iter().all(|row| row == "A B C D E F G H I"),
        "{rows:#?}"
    );
    let rows = &screens[5];
    assert_eq!(rows[3], "This is a correct sentence");
}
