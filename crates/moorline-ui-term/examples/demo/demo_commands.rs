//! The pretend shell's commands: full-screen apps for the TUI buttons, links, an OSC 52
//! clipboard write, a notification, a title and long output.

use bytes::Bytes;
use tokio::sync::mpsc;

pub const HELP: &str = "commands: nano FILE | vim | htop | less FILE | links | copy | notify | seq N | \
                        title TEXT | exit\r\n";
/// Lines printed per output message for long output.
const LINES_PER_CHUNK: usize = 500;

/// A full-screen app the demo pretends to run.
pub struct FullScreen {
    pub quit_key: u8,
}

pub async fn print_lines(output: &mpsc::Sender<Bytes>, count: usize) {
    let mut chunk = String::new();
    for n in 1..=count {
        let colour = 31 + n % 6;
        chunk.push_str(&format!(
            "\x1b[{colour}mline {n:>6}\x1b[0m the quick brown fox\r\n"
        ));
        let full = n % LINES_PER_CHUNK == 0 || n == count;
        if full
            && output
                .send(Bytes::from(std::mem::take(&mut chunk)))
                .await
                .is_err()
        {
            return;
        }
    }
}

/// Runs `command`; returns the full-screen app it started, if any.
pub async fn run_command(command: &str, output: &mpsc::Sender<Bytes>) -> Option<FullScreen> {
    let (name, rest) = command.split_once(' ').unwrap_or((command, ""));
    let (text, app) = match name {
        "nano" => (
            full_screen(&format!("GNU nano 8.3   {rest}"), "^O Write Out  ^X Exit"),
            Some(0x18),
        ),
        "vim" | "nvim" => (full_screen("VIM - Vi IMproved", ":q  quit"), Some(b':')),
        "htop" | "top" => (
            full_screen("htop - CPU[|||   12%]  Mem[|||| 1.2G/8G]", "F10 Quit"),
            Some(b'q'),
        ),
        "less" | "man" => (
            full_screen(&format!("{rest} (less)"), "q  quit"),
            Some(b'q'),
        ),
        "links" => (
            "OSC 8: \x1b]8;;https://example.com/moorline\x1b\\docs\x1b]8;;\x1b\\ \
             (Ctrl+click), plain: https://github.com/ \r\n"
                .to_owned(),
            None,
        ),
        "copy" => ("\x1b]52;c;bW9vcmxpbmUgZGVtbw==\x07".to_owned(), None),
        "notify" => ("\x1b]9;Build finished\x07".to_owned(), None),
        "title" => (format!("\x1b]0;{rest}\x07"), None),
        "seq" => {
            print_lines(output, rest.trim().parse().unwrap_or(100)).await;
            (String::new(), None)
        }
        "" => (String::new(), None),
        "help" => (HELP.to_owned(), None),
        _ => (format!("{name}: command not found\r\n"), None),
    };
    if output.send(Bytes::from(text)).await.is_err() {
        return None;
    }
    app.map(|quit_key| FullScreen { quit_key })
}

/// An alternate-screen page with a header and a footer.
fn full_screen(header: &str, footer: &str) -> String {
    let mut screen = format!("\x1b[?1049h\x1b[7m {header} \x1b[0m\r\n");
    for n in 1..=8 {
        screen.push_str(&format!("  line {n} of the pretend app\r\n"));
    }
    screen.push_str(&format!(
        "\x1b[7m {footer} \x1b[0m  (press the bar's buttons)"
    ));
    screen
}
