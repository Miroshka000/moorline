//! A pretend shell for the demo: echoes typing and runs the commands of `demo_commands.rs`.

use crate::demo_commands::{FullScreen, HELP, print_lines, run_command};
use async_trait::async_trait;
use bytes::Bytes;
use moorline_api::KResult;
use moorline_api::ids::ShellId;
use moorline_api::ssh::{PtyRequest, ShellHandle, ShellInput};
use moorline_api::term::LocalShellSpawner;
use tokio::sync::{mpsc, oneshot};

const PROMPT: &str = "\x1b[1;32mdemo@moorline\x1b[0m:\x1b[1;34m~\x1b[0m$ ";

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
