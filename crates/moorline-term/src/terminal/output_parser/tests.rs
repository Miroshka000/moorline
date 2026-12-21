//! `OutputParser` must give wezterm exactly what `Parser::parse` gives, however the stream is
//! cut into chunks: the same actions in the same order, with text merged.

use super::*;

/// Pieces of output, picked to cross every path: text, UTF-8 (whole, cut, invalid, C1),
/// controls, complete and broken CSIs, OSC with both terminators, DCS, APC, SOS/PM, 8-bit C1.
const TOKENS: &[&[u8]] = &[
    b"plain text",
    b"a",
    b" ",
    b"~",
    "€ж東😀".as_bytes(),
    "\u{a0}\u{ff}".as_bytes(),
    b"\xc2\x85",
    b"\xc2\x9b2J",
    b"\x7f",
    b"\xff",
    b"\xc3",
    b"\x80",
    b"\xe2\x82",
    b"\xed\xa0\x80",
    b"\xf4\x90\x80\x80",
    b"\x9b31m",
    b"\x9c",
    b"\x90q#0!3~\x9c",
    b"\r",
    b"\n",
    b"\r\n",
    b"\t",
    b"\x08",
    b"\x07",
    b"\x00",
    b"\x18",
    b"\x1a",
    b"\x0e",
    b"\x0f",
    b"\x1b",
    b"\x1b[",
    b"\x1b[31m",
    b"\x1b[1;33m",
    b"\x1b[0m",
    b"\x1b[?1049h",
    b"\x1b[?1049l",
    b"\x1b[2J\x1b[H",
    b"\x1b[38:2::1:2:3m",
    b"\x1b[>c",
    b"\x1b[6n",
    b"\x1b[2 q",
    b"\x1b[1<2m",
    b"\x1b[3",
    b"\x1b[1\n2H",
    b"\x1b[\x7f1m",
    b"m",
    b";",
    b"1",
    b"[",
    b"\\",
    b"\x1b]0;title \xd0\xb6\x07",
    b"\x1b]8;;https://example.com/\x1b\\link\x1b]8;;\x1b\\",
    b"\x1b]133;A\x07",
    b"\x1b]",
    b"\x1b\\",
    b"\x1bP",
    b"\x1bPq#0;2;0;0;0#0!10~-\x1b\\",
    b"\x1bP$qm\x1b\\",
    b"\x1b_Gf=24,s=1,v=1;AAAA\x1b\\",
    b"\x1bXsos\x1b\\",
    b"\x1b^pm\x1b\\",
    b"\x1b(0lqk\x1b(B",
    b"\x1b7",
    b"\x1b8",
    b"\x1b#8",
    b"\x1bc",
    b"\x1b=",
];

/// Prints merged into one `PrintString` per run, the form both parsers can be compared in.
fn merged(actions: Vec<Action>) -> Vec<Action> {
    let mut out: Vec<Action> = Vec::new();
    for action in actions {
        let text = match action {
            Action::Print(c) => c.to_string(),
            Action::PrintString(text) => text,
            other => {
                out.push(other);
                continue;
            }
        };
        match out.last_mut() {
            Some(Action::PrintString(run)) => run.push_str(&text),
            _ => out.push(Action::PrintString(text)),
        }
    }
    out
}

fn reference(chunks: &[&[u8]]) -> Vec<Action> {
    let mut parser = Parser::new();
    let mut actions = Vec::new();
    for chunk in chunks {
        parser.parse(chunk, |action| actions.push(action));
    }
    merged(actions)
}

fn fast(chunks: &[&[u8]]) -> Vec<Action> {
    let mut parser = OutputParser::default();
    let mut actions = Vec::new();
    for chunk in chunks {
        parser.parse(chunk, &mut actions);
    }
    merged(actions)
}

fn split_at<'a>(stream: &'a [u8], cuts: &[usize]) -> Vec<&'a [u8]> {
    let mut chunks = Vec::new();
    let mut start = 0;
    for &cut in cuts {
        chunks.push(&stream[start..cut]);
        start = cut;
    }
    chunks.push(&stream[start..]);
    chunks
}

fn assert_same(stream: &[u8], cuts: &[usize]) {
    let chunks = split_at(stream, cuts);
    assert_eq!(
        fast(&chunks),
        reference(&chunks),
        "stream {:?} cut at {cuts:?}",
        String::from_utf8_lossy(stream)
    );
}

#[test]
fn every_token_matches_vtparse_whole_and_cut_anywhere() {
    for token in TOKENS {
        let stream = [b"x".as_slice(), token, b"y\x1b[0mz"].concat();
        for cut in 0..=stream.len() {
            assert_same(&stream, &[cut]);
        }
    }
}

/// Random streams of tokens, cut at random places (a fixed seed: failures reproduce).
#[test]
fn random_streams_match_vtparse() {
    let mut seed: u64 = 0x5eed_0f7e_5700;
    let mut next = |bound: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).unwrap_or(0) % bound
    };
    for _ in 0..3000 {
        let stream: Vec<u8> = (0..1 + next(40))
            .flat_map(|_| TOKENS[next(TOKENS.len())].iter().copied())
            .collect();
        let mut cuts: Vec<usize> = (0..next(4)).map(|_| next(stream.len() + 1)).collect();
        cuts.sort_unstable();
        assert_same(&stream, &cuts);
    }
}

#[test]
fn text_and_line_ends_skip_vtparse() {
    let mut parser = OutputParser::default();
    let mut actions = Vec::new();
    parser.parse(
        "long line of text, ж\r\nINFO\x1b[0m".as_bytes(),
        &mut actions,
    );
    assert_eq!(
        actions[..3],
        [
            Action::PrintString("long line of text, ж".into()),
            Action::Control(ControlCode::CarriageReturn),
            Action::Control(ControlCode::LineFeed),
        ]
    );
    assert_eq!(
        actions[3..7],
        "INFO".chars().map(Action::Print).collect::<Vec<_>>()[..]
    );
    assert!(parser.ground);
}

#[test]
fn tmux_control_mode_hands_the_rest_to_termwiz() {
    let chunks: [&[u8]; 3] = [
        b"\x1bP1000p",
        b"%begin 1 1 0\r\n",
        b"%end 1 1 0\r\n\x1b[31mx",
    ];
    let mut parser = OutputParser::default();
    let mut actions = Vec::new();
    parser.parse(chunks[0], &mut actions);
    assert!(parser.whole);
    for chunk in &chunks[1..] {
        parser.parse(chunk, &mut actions);
    }
    assert_eq!(merged(actions), reference(&chunks));
}

#[test]
fn ground_is_known_again_after_a_cut_sequence_completes() {
    let mut parser = OutputParser::default();
    let mut actions = Vec::new();
    parser.parse(b"ab\x1b[3", &mut actions);
    assert!(!parser.ground);
    parser.parse(b"1mcd", &mut actions);
    assert!(parser.ground);
}
