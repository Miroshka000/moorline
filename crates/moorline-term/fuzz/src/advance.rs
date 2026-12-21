//! Fuzz body of `TerminalModel::advance`: whatever a server prints, cut into chunks anywhere,
//! goes through the model, and the model keeps answering every call of the view. What it writes
//! back to the server is its own reply: never a fence marker of the model, never text the server
//! printed (U+FDD0 in the seeds stands for such text) and never a line break (a reply that ends a
//! line would run a command in the remote shell). Clipboard text cleaned the way the view cleans
//! it stays inside one bracketed paste.
//!
//! Input: `[seed, shape, cut, rest…]`. `seed` below `SEEDS.len()` puts that sequence in front of
//! `rest`, so the fuzzer starts from the escape sequences servers really print; `shape` picks the
//! screen size and modifiers, `cut` the chunk length `advance` gets.

use moorline_api::term::{
    GridPoint, Key, Modifiers, MouseAction, MouseButton, SelectionMode, TermSize, TerminalModel,
};
use moorline_term::WeztermTerminal;

/// Lines kept above the screen: enough to scroll, few enough to keep runs fast.
const SCROLLBACK_LINES: usize = 64;
/// Start of every fence marker the model pushes through wezterm's writer.
const FENCE_PREFIX: &[u8] = "\u{FDD0}moorline-fence-".as_bytes();
/// U+FDD0, a noncharacter: the seeds print it inside titles, paths and settings, so a reply
/// holding it echoed text of the server's choosing.
const CANARY: &[u8] = "\u{FDD0}".as_bytes();
const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";
/// Chunks between two full reads of the screen (the view draws far less often than it gets
/// output; drawing after every byte would make the fuzzer slow).
const DRAW_EVERY: usize = 8;
/// Longest piece of the output that is also pasted.
const PASTED_BYTES: usize = 256;
/// Kitty graphics keys with which wezterm opens a local file or shared memory by name. Open
/// finding I5-01 (`docs/security/findings.md`): until the model refuses them, input holding one
/// is skipped, so a fuzzing run never reads or deletes files of the machine it runs on.
const LOCAL_MEDIUMS: [&[u8]; 3] = [b"t=f", b"t=t", b"t=s"];

/// Output servers print, queries included: the starting points of the fuzzer.
pub const SEEDS: &[&[u8]] = &[
    b"plain text\r\nnext line\x1b[31mred\x1b[0m\ttab\x08\x07",
    b"\x1b[c\x1b[>c\x1b[=c\x1b[5n\x1b[6n\x1b[?6n\x1b[?2004$p\x1b[>q\x1b[?u\x05",
    b"\x1b]0;\xef\xb7\x90title\r\n\x07\x1b]2;two\x1b\\\x1b[21t\x1b[20t\x1b[18t\x1b[14t\x1b[16t",
    b"\x1b]52;c;aGVsbG8=\x07\x1b]52;c;?\x07\x1b]52;p;?\x1b\\",
    b"\x1bP$qm\x1b\\\x1bP$q\"p\x1b\\\x1bP$qr\x1b\\\x1bP$q\xef\xb7\x90\r\n\x1b\\",
    b"\x1bP+q544e;436f;524742;6869\x1b\\",
    b"\x1b]10;?\x07\x1b]11;?\x1b\\\x1b]12;?\x07\x1b]4;1;?;200;?\x07",
    b"\x1b[1;1;1;1;80;24*y\x1b[?996n\x1b[?1;2;3$p",
    b"\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1006h\x1b[?2004h\x1b[?1004h\x1b[?1h\x1b[=5u",
    b"\x1b]8;id=1;https://example.com/a\x1b\\link\x1b]8;;\x1b\\\x1b]8;;file:///etc/passwd\x07f",
    b"\x1b]7;file://host/tmp/\xef\xb7\x90\x07\x1b]1337;SetUserVar=a=YmFzZTY0\x07",
    b"\x1b]133;A\x07$ \x1b]133;B\x07ls -la\x1b]133;C\x07out\r\n\x1b]133;D;0\x07",
    b"\x1b]9;note\x07\x1b]777;notify;title;body\x07\x1b]9;4;1;50\x07",
    b"\x1bPq\"1;1;2;2#0;2;100;0;0#0~~-~~\x1b\\",
    b"\x1b_Ga=T,f=32,s=1,v=1,i=7;AAAA/w==\x1b\\\x1b_Ga=p,i=7,x=0,y=0\x1b\\\x1b_Ga=d\x1b\\",
    b"\x1b_Ga=q,i=31,s=1,v=1,f=24;AAAA\x1b\\\x1b_Gm=1;AAAA\x1b\\\x1b_Gm=0;AAAA\x1b\\",
    b"\x1b]1337;File=inline=1;size=4:AAAA/w==\x07",
    b"\x1bP1000p%begin 1 1 1\r\n%output %1 hi\r\n%end 1 1 1\r\n\x1b\\",
    b"\xff\xfe\x9b31m\xc3(\x80\x9d0;t\x9c\x90q\x9c\x9f",
    b"\x1b[99999999999999999999;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0;0m",
    b"\x1b[2;3r\x1b[10L\x1b[10M\x1b[5@\x1b[5P\x1b[?6h\x1b[3;3H\x1b#8\x1b[?69h\x1b[2;5s",
    b"x\x1b[65535b\x1b[1000000000X\x1b[200T\x1b[200S",
    "e\u{0301}\u{1F600}\u{6F22}\u{5B57}\u{200d}\u{202e}\u{FDD0}".as_bytes(),
];

/// Feeds the server output in `data` to a fresh terminal and exercises the view's calls.
pub fn run(data: &[u8]) {
    let [seed, shape, cut, rest @ ..] = data else {
        return;
    };
    let mut output = SEEDS
        .get(usize::from(*seed))
        .map_or_else(Vec::new, |seed| seed.to_vec());
    output.extend_from_slice(rest);
    if LOCAL_MEDIUMS.iter().any(|key| contains(&output, key)) {
        return;
    }
    let mut term = WeztermTerminal::new(screen(*shape), SCROLLBACK_LINES);
    let chunk = usize::from(*cut % 128) + 1;
    for (n, piece) in output.chunks(chunk).enumerate() {
        check_reply(&term.advance(piece));
        glance(&mut term);
        if n % DRAW_EVERY == 0 {
            look(&mut term);
        }
    }
    poke(&mut term, *shape, &output);
}

/// From 1×1 to 125×29 cells.
fn screen(shape: u8) -> TermSize {
    TermSize {
        cols: 1 + u16::from(shape & 0x1f) * 4,
        rows: 1 + u16::from(shape >> 5) * 4,
        cell_width_px: 8,
        cell_height_px: 16,
    }
}

/// What `advance` writes back must be a reply of the model's own making.
fn check_reply(reply: &[u8]) {
    assert!(
        !contains(reply, CANARY),
        "a reply echoes server text or a fence: {}",
        shown(reply)
    );
    assert!(
        !reply.iter().any(|byte| matches!(byte, b'\r' | b'\n')),
        "a reply ends a line in the remote shell: {}",
        shown(reply)
    );
}

/// Input the model encodes must not carry its fence marker along.
fn check_fence(bytes: &[u8]) {
    assert!(
        !contains(bytes, FENCE_PREFIX),
        "a fence marker went to the server: {}",
        shown(bytes)
    );
}

/// What the view reads after every chunk.
fn glance(term: &mut WeztermTerminal) {
    let _ = term.cursor();
    let _ = term.take_damage();
    let _ = term.take_events();
    let _ = term.title();
    let _ = term.is_alt_screen();
    let _ = term.scrollback_len();
    let _ = term.mouse_reporting();
}

/// What the view reads to draw a frame: the whole screen and its images.
fn look(term: &mut WeztermTerminal) {
    glance(term);
    let _ = term.visible_lines();
    let _ = term.images();
}

/// The rest of what the view does with a terminal: select, search, links, zones, input, resize.
fn poke(term: &mut WeztermTerminal, shape: u8, output: &[u8]) {
    let size = term.size();
    let corner = GridPoint {
        row: i64::from(size.rows) - 1,
        col: size.cols - 1,
    };
    let top = GridPoint {
        row: -(SCROLLBACK_LINES as i64),
        col: 0,
    };
    for mode in [
        SelectionMode::Simple,
        SelectionMode::Word,
        SelectionMode::Line,
        SelectionMode::Block,
    ] {
        term.select(top, corner, mode);
        let _ = term.selection_text();
        let _ = term.selection_range();
    }
    term.clear_selection();
    let _ = term.search("e", false, false);
    let _ = term.search(r"[0-9]+\S*", true, true);
    let _ = term.hyperlink_at(GridPoint { row: 0, col: 0 });
    let _ = term.command_zones();
    let _ = term.text_in_rows(top.row, corner.row);
    input(term, shape, corner);
    paste(term, output);
    term.scroll_to(SCROLLBACK_LINES / 2);
    look(term);
    term.resize(screen(shape.rotate_left(3)));
    look(term);
}

/// Keys, mouse and focus in whatever modes the output switched on.
fn input(term: &mut WeztermTerminal, shape: u8, at: GridPoint) {
    let mods = Modifiers {
        shift: shape & 1 == 1,
        alt: shape & 2 == 2,
        ctrl: shape & 4 == 4,
        super_: false,
    };
    for key in [Key::Enter, Key::Up, Key::F(5), Key::Char('é')] {
        check_fence(&term.encode_key(&key, mods));
    }
    for button in [MouseButton::Left, MouseButton::WheelUp] {
        if let Some(bytes) = term.encode_mouse(button, MouseAction::Press, at, mods) {
            check_fence(&bytes);
        }
    }
    if let Some(bytes) = term.encode_focus(true) {
        check_fence(&bytes);
    }
}

/// Text cleaned as the view cleans clipboard text (controls but tab and line breaks dropped)
/// stays one bracketed paste: nothing in it ends the paste early.
fn paste(term: &mut WeztermTerminal, output: &[u8]) {
    let head = &output[..output.len().min(PASTED_BYTES)];
    let text: String = String::from_utf8_lossy(head)
        .chars()
        .filter(|&c| matches!(c, '\t' | '\n' | '\r') || !c.is_control())
        .collect();
    let bytes = term.encode_paste(&text);
    let bracketed = [PASTE_START, text.as_bytes(), PASTE_END].concat();
    // Unbracketed, every line break is a typed Enter.
    let typed = text.replace("\r\n", "\r").replace('\n', "\r").into_bytes();
    assert!(
        bytes == bracketed || bytes == typed,
        "the paste is not the cleaned text: {}",
        shown(&bytes)
    );
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn shown(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).escape_debug().to_string()
}
