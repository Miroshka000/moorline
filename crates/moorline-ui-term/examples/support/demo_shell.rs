//! A pretend shell for the demo: echoes typing, and a few commands show what the view does
//! (a full-screen app for the TUI buttons, links, OSC 52, notifications, long output).

use async_trait::async_trait;
use bytes::Bytes;
use moorline_api::KResult;
use moorline_api::ids::ShellId;
use moorline_api::ssh::{PtyRequest, ShellHandle, ShellInput};
use moorline_api::term::LocalShellSpawner;
use tokio::sync::{mpsc, oneshot};

const PROMPT: &str = "\x1b[1;32mdemo@moorline\x1b[0m:\x1b[1;34m~\x1b[0m$ ";
const HELP: &str = "commands: nano FILE | vim | htop | less FILE | links | copy | notify | seq N | \
                    title TEXT | exit\r\n";
/// Lines printed per output message for long output.
const LINES_PER_CHUNK: usize = 500;

pub struct DemoShells {
    /// Numbered lines printed before the first prompt (scrollback test).
    pub preload_lines: usize,
}

#[async_trait]
impl LocalShellSpawner for DemoShells {
    async fn spawn(
        &self,
        _pty: PtyRequest,
        _program: Option<String>,
        _cwd: Option<String>,
    ) -> KResult<ShellHandle> {
        let (input, input_rx) = mpsc::channel(64);
        let (output, output_rx) = mpsc::channel(64);
        let (exit_tx, exit) = oneshot::channel();
        let preload = self.preload_lines;
        tokio::spawn(async move {
            let code = run(input_rx, output, preload).await;
            if exit_tx.send(code).is_err() {
                eprintln!("demo shell ended unobserved");
            }
        });
        Ok(ShellHandle {
            id: ShellId::new(),
            session: None,
            input,
            output: output_rx,
            exit,
        })
    }
}

/// A full-screen app the demo pretends to run.
struct FullScreen {
    quit_key: u8,
}

/// What a key did.
enum Step {
    Next,
    /// The rest of the key sequence (`:q` Enter) belonged to the app that just quit.
    SkipRest,
    Exit,
}

/// The pretend shell between keys.
struct DemoSession {
    output: mpsc::Sender<Bytes>,
    line: String,
    app: Option<FullScreen>,
}

impl DemoSession {
    async fn send(&self, text: impl Into<String>) {
        if self.output.send(Bytes::from(text.into())).await.is_err() {
            eprintln!("demo shell output closed");
        }
    }

    async fn key(&mut self, byte: u8) -> Step {
        if let Some(app) = &self.app {
            if byte != app.quit_key {
                return Step::Next;
            }
            self.app = None;
            self.send(format!("\x1b[?1049l{PROMPT}")).await;
            return Step::SkipRest;
        }
        match byte {
            b'\r' => return self.enter().await,
            0x7f | 0x08 => {
                if self.line.pop().is_some() {
                    self.send("\x08 \x08").await;
                }
            }
            0x03 => {
                self.line.clear();
                self.send(format!("^C\r\n{PROMPT}")).await;
            }
            0x20..=0x7e => {
                self.line.push(char::from(byte));
                self.send(char::from(byte).to_string()).await;
            }
            _ => {}
        }
        Step::Next
    }

    async fn enter(&mut self) -> Step {
        self.send("\r\n").await;
        let command = std::mem::take(&mut self.line);
        if command.trim() == "exit" {
            return Step::Exit;
        }
        self.app = run_command(command.trim(), &self.output).await;
        if self.app.is_none() {
            self.send(PROMPT).await;
        }
        Step::Next
    }
}

async fn run(
    mut input: mpsc::Receiver<ShellInput>,
    output: mpsc::Sender<Bytes>,
    preload: usize,
) -> Option<i32> {
    let mut session = DemoSession {
        output,
        line: String::new(),
        app: None,
    };
    session.send(format!("moorline-ui-term demo. {HELP}")).await;
    if preload > 0 {
        print_lines(&session.output, preload).await;
    }
    session.send(PROMPT).await;
    while let Some(item) = input.recv().await {
        let ShellInput::Data(bytes) = item else {
            continue;
        };
        for &byte in bytes.iter() {
            match session.key(byte).await {
                Step::Next => {}
                Step::SkipRest => break,
                Step::Exit => return Some(0),
            }
        }
    }
    Some(0)
}

async fn print_lines(output: &mpsc::Sender<Bytes>, count: usize) {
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
async fn run_command(command: &str, output: &mpsc::Sender<Bytes>) -> Option<FullScreen> {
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
