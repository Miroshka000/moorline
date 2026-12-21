//! What a server can make the terminal model do on this machine (docs/security/findings.md).
//!
//! - Text the server chose never comes back as input to the remote shell: no title, icon,
//!   clipboard, path or setting is echoed in a reply, and no reply ends a line.
//! - OSC 52 writes reach the view as a question; the clipboard is never read back to the server.
//! - Open findings are pinned by `#[should_panic]` tests that assert the safe behaviour: each
//!   passes while the hole is there and fails once it is fixed; then drop the attribute.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use moorline_api::term::{TermEvent, TermSize, TerminalModel};
use moorline_term::WeztermTerminal;
use std::path::Path;

/// U+FDD0 (a noncharacter) with shell syntax around it: text of the server's choosing.
const CANARY: &str = "\u{FDD0};id;";

fn term() -> WeztermTerminal {
    let size = TermSize {
        cols: 80,
        rows: 24,
        cell_width_px: 8,
        cell_height_px: 16,
    };
    WeztermTerminal::new(size, 100)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn shown(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).escape_debug().to_string()
}

/// Every place an OSC or DCS sequence stores server text in the terminal.
fn store_server_text(term: &mut WeztermTerminal) {
    let encoded = STANDARD.encode(CANARY);
    let setters = [
        format!("\x1b]0;{CANARY}\x07\x1b]1;{CANARY}\x07\x1b]2;{CANARY}\x1b\\"),
        format!("\x1b]7;file://host/tmp/{CANARY}\x07"),
        format!("\x1b]1337;SetUserVar=v={encoded}\x07"),
        format!("\x1b]52;c;{encoded}\x07"),
        format!("\x1b]8;;https://example.com/{CANARY}\x1b\\link\x1b]8;;\x1b\\"),
        format!("\x1b]133;A\x07$ \x1b]133;B\x07{CANARY}\x1b]133;C\x07"),
        format!("\x1b]9;{CANARY}\x07\x1b]777;notify;{CANARY};{CANARY}\x07"),
    ];
    for setter in setters {
        let reply = term.advance(setter.as_bytes());
        assert!(reply.is_empty(), "{setter:?} got {}", shown(&reply));
    }
}

#[test]
fn server_text_never_comes_back_in_a_reply() {
    let mut term = term();
    store_server_text(&mut term);
    let hex = CANARY
        .bytes()
        .map(|byte| format!("{byte:02X}"))
        .collect::<String>();
    let queries = [
        "\x1b[c".to_owned(),
        "\x1b[>c".into(),
        "\x1b[=c".into(),
        "\x1b[5n".into(),
        "\x1b[6n".into(),
        "\x1b[?6n".into(),
        "\x1b[?2004$p".into(),
        "\x1b[>q".into(),
        "\x1b[?u".into(),
        "\x05".into(),
        "\x1b[18t\x1b[14t\x1b[16t\x1b[19t".into(),
        "\x1b]10;?\x07\x1b]11;?\x1b\\\x1b]12;?\x07\x1b]4;1;?\x07".into(),
        "\x1b]1337;ReportCellSize\x07".into(),
        "\x1bP$qm\x1b\\\x1bP$q\"p\x1b\\\x1bP$qr\x1b\\".into(),
        format!("\x1bP$q{CANARY}\x1b\\"),
        format!("\x1bP+q{hex};544E\x1b\\"),
    ];
    for query in &queries {
        let reply = term.advance(query.as_bytes());
        assert!(
            !contains(&reply, CANARY.as_bytes())
                && !reply.contains(&b'\n')
                && !reply.contains(&b'\r'),
            "{query:?} echoed server text or ended a line: {}",
            shown(&reply)
        );
    }
}

#[test]
fn reports_that_would_echo_server_text_stay_off() {
    let mut term = term();
    store_server_text(&mut term);
    let silent = [
        ("title report", "\x1b[21t"),
        ("icon report", "\x1b[20t"),
        ("clipboard read", "\x1b]52;c;?\x07"),
        ("primary selection read", "\x1b]52;p;?\x1b\\"),
        ("screen checksum (DECRQCRA)", "\x1b[1;1;1;1;24;80*y"),
    ];
    for (what, query) in silent {
        let reply = term.advance(query.as_bytes());
        assert!(reply.is_empty(), "{what} answered {}", shown(&reply));
    }
    // An unknown DECRQSS request is refused without repeating it.
    let refused = term.advance(format!("\x1bP$q{CANARY}\x1b\\").as_bytes());
    assert_eq!(refused, b"\x1bP0$r\x1b\\", "{}", shown(&refused));
}

#[test]
fn clipboard_writes_reach_the_view_as_a_question_only() {
    let mut term = term();
    let reply = term.advance(b"\x1b]52;c;aGVsbG8=\x07");
    assert!(reply.is_empty(), "{}", shown(&reply));
    let events = term.take_events();
    assert!(
        events.contains(&TermEvent::ClipboardWrite("hello".into())),
        "{events:?}"
    );
}

/// A file on this machine that a test points kitty graphics at.
struct LocalFile {
    _dir: tempfile::TempDir,
    path: String,
}

impl LocalFile {
    /// 16 bytes: exactly one 2×2 RGBA image. The folder is below the current directory, so
    /// `/tmp/..` + the path without a drive letter names it on Windows too.
    fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("i5-kitty-")
            .tempdir_in(".")
            .expect("temp dir");
        let path = dir.path().join("victim.bin");
        std::fs::write(&path, b"0123456789abcdef").expect("victim file");
        let path = std::fs::canonicalize(&path).expect("canonical path");
        let path = path.to_str().expect("UTF-8 path").to_owned();
        Self { _dir: dir, path }
    }

    #[cfg_attr(target_os = "macos", allow(dead_code))]
    fn exists(&self) -> bool {
        Path::new(&self.path).exists()
    }

    /// The same file through `/tmp/..`: wezterm deletes a `t=t` file whose name starts with
    /// `/tmp/` after reading it, without resolving `..` first.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    fn under_tmp(&self) -> String {
        let plain = self.path.strip_prefix(r"\\?\").unwrap_or(&self.path);
        let rooted = match plain.split_once(':') {
            Some((drive, rest)) if drive.len() == 1 => rest,
            _ => plain,
        };
        format!("/tmp/..{}", rooted.replace('\\', "/"))
    }
}

fn kitty(keys: &str, path: &str) -> Vec<u8> {
    format!("\x1b_G{keys};{}\x1b\\", STANDARD.encode(path)).into_bytes()
}

#[test]
#[should_panic(expected = "open finding I5-01")]
fn kitty_graphics_tell_nothing_about_local_files() {
    let file = LocalFile::new();
    let mut term = term();
    let existing = term.advance(&kitty("a=q,i=1,t=f", &file.path));
    let missing = term.advance(&kitty("a=q,i=1,t=f", &format!("{}.missing", file.path)));
    assert_eq!(
        existing,
        missing,
        "open finding I5-01: the server learns which local files exist: {} / {}",
        shown(&existing),
        shown(&missing)
    );
}

#[test]
#[should_panic(expected = "open finding I5-01")]
fn kitty_graphics_never_show_a_local_file() {
    let file = LocalFile::new();
    let mut term = term();
    term.advance(&kitty("a=T,i=2,t=f,f=32,s=2,v=2", &file.path));
    assert!(
        term.images().is_empty(),
        "open finding I5-01: a local file was read and drawn as an image"
    );
}

// On macOS `/tmp` links to `/private/tmp`, so `/tmp/..` is `/private`: the same deletion goes
// through `$TMPDIR` there, which this test does not build.
#[cfg(not(target_os = "macos"))]
#[test]
#[should_panic(expected = "open finding I5-01")]
fn kitty_graphics_never_delete_a_local_file() {
    let file = LocalFile::new();
    let mut term = term();
    term.advance(&kitty("a=q,i=3,t=t", &file.under_tmp()));
    assert!(
        file.exists(),
        "open finding I5-01: server output deleted {}",
        file.path
    );
}

#[test]
#[should_panic(expected = "open finding I5-02")]
fn raw_paste_text_cannot_end_bracketed_paste_early() {
    let mut term = term();
    term.advance(b"\x1b[?2004h");
    // wezterm removes end markers in one pass: removing the inner one assembles another.
    let bytes = term.encode_paste("echo safe\x1b[20\x1b[201~1~\nrm -rf ~\n");
    let inner = bytes
        .strip_prefix(b"\x1b[200~")
        .and_then(|rest| rest.strip_suffix(b"\x1b[201~"))
        .expect("a bracketed paste");
    assert!(
        !contains(inner, b"\x1b[201~"),
        "open finding I5-02: the paste ends early and its next line runs: {}",
        shown(&bytes)
    );
}
