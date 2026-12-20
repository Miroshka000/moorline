//! An interactive fake shell: echoes typing like a tty, runs each line through a runner (the
//! exec table), prints a prompt. `exit [N]` or Ctrl-D ends it. Used for SSH and local shells.

use super::CannedOutput;
use bytes::Bytes;
use moorline_api::ids::{SessionId, ShellId};
use moorline_api::ssh::{ShellHandle, ShellInput};
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot, watch};

/// How a fake shell runs one line.
pub(crate) type LineRunner = Arc<dyn Fn(&str) -> CannedOutput + Send + Sync>;

/// Capacity of the input and output channels of a shell.
const SHELL_CHANNEL: usize = 64;

pub(crate) struct ShellSpec {
    pub(crate) session: Option<SessionId>,
    pub(crate) banner: String,
    pub(crate) prompt: String,
    pub(crate) run: LineRunner,
    /// The shell ends without an exit status when this changes (the connection dropped).
    pub(crate) epoch: Option<watch::Receiver<u64>>,
}

pub(crate) fn spawn_shell(spec: ShellSpec) -> ShellHandle {
    let (input, input_rx) = mpsc::channel(SHELL_CHANNEL);
    let (output_tx, output) = mpsc::channel(SHELL_CHANNEL);
    let (exit_tx, exit) = oneshot::channel();
    let session = spec.session;
    tokio::spawn(async move {
        let status = run_shell(spec, input_rx, output_tx).await;
        let _nobody_waits = exit_tx.send(status);
    });
    ShellHandle {
        id: ShellId::new(),
        session,
        input,
        output,
        exit,
    }
}

/// What a typed byte does.
enum Edit {
    Echo(Vec<u8>),
    Submit(String),
    Interrupt,
    EndOfInput,
    Nothing,
}

#[derive(Default)]
struct LineEditor {
    line: Vec<u8>,
    /// Inside an escape sequence (arrow keys and the like), which the fake shell ignores.
    escape: bool,
}

impl LineEditor {
    fn key(&mut self, byte: u8) -> Edit {
        if self.escape {
            self.escape = !(byte.is_ascii_alphabetic() || byte == b'~');
            return Edit::Nothing;
        }
        match byte {
            b'\r' | b'\n' => {
                Edit::Submit(String::from_utf8_lossy(&std::mem::take(&mut self.line)).into_owned())
            }
            0x7f | 0x08 if self.line.pop().is_some() => Edit::Echo(b"\x08 \x08".to_vec()),
            0x03 => {
                self.line.clear();
                Edit::Interrupt
            }
            0x04 if self.line.is_empty() => Edit::EndOfInput,
            0x1b => {
                self.escape = true;
                Edit::Nothing
            }
            0x20.. => {
                self.line.push(byte);
                Edit::Echo(vec![byte])
            }
            _ => Edit::Nothing,
        }
    }
}

/// Runs until `exit`, end of input, a dropped connection or a closed output. Returns the status.
async fn run_shell(
    spec: ShellSpec,
    mut input: mpsc::Receiver<ShellInput>,
    output: mpsc::Sender<Bytes>,
) -> Option<i32> {
    let mut epoch = spec.epoch.clone();
    let mut editor = LineEditor::default();
    send(&output, format!("{}{}", spec.banner, spec.prompt)).await?;
    loop {
        let next = match epoch.as_mut() {
            Some(epoch) => tokio::select! {
                next = input.recv() => next,
                _ = epoch.changed() => return None,
            },
            None => input.recv().await,
        };
        let bytes = match next {
            None | Some(ShellInput::Eof) => return Some(0),
            Some(ShellInput::Resize { .. }) => continue,
            Some(ShellInput::Data(bytes)) => bytes,
        };
        for &byte in bytes.iter() {
            match editor.key(byte) {
                Edit::Echo(echo) => send(&output, echo).await?,
                Edit::Submit(line) => {
                    send(&output, "\r\n").await?;
                    if let Some(code) = exit_code(&line) {
                        return Some(code);
                    }
                    let result = (spec.run)(line.trim());
                    tokio::time::sleep(result.duration).await;
                    let text = format!("{}{}{}", result.stdout, result.stderr, spec.prompt);
                    send(&output, text.replace('\n', "\r\n")).await?;
                }
                Edit::Interrupt => send(&output, format!("^C\r\n{}", spec.prompt)).await?,
                Edit::EndOfInput => return Some(0),
                Edit::Nothing => {}
            }
        }
    }
}

/// `exit` → 0, `exit N` → N.
fn exit_code(line: &str) -> Option<i32> {
    let mut words = line.split_whitespace();
    (words.next()? == "exit").then(|| words.next().and_then(|n| n.parse().ok()).unwrap_or(0))
}

/// `None` once nobody reads the output: the shell then stops.
async fn send(output: &mpsc::Sender<Bytes>, data: impl Into<Bytes>) -> Option<()> {
    output.send(data.into()).await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn read_until(handle: &mut ShellHandle, needle: &str) -> String {
        let mut seen = String::new();
        while !seen.contains(needle) {
            let chunk = handle.output.recv().await.expect("shell output ended");
            seen.push_str(&String::from_utf8_lossy(&chunk));
        }
        seen
    }

    #[tokio::test]
    async fn runs_lines_edits_and_exits_with_the_code() {
        let run: LineRunner = Arc::new(|line| CannedOutput::stdout(format!("ran {line}\n")));
        let mut shell = spawn_shell(ShellSpec {
            session: None,
            banner: "hi\r\n".into(),
            prompt: "$ ".into(),
            run,
            epoch: None,
        });
        read_until(&mut shell, "$ ").await;
        let typed = Bytes::from_static(b"lsx\x7f -la\r");
        shell.input.send(ShellInput::Data(typed)).await.unwrap();
        let seen = read_until(&mut shell, "ran ls -la\r\n$ ").await;
        assert!(seen.contains("\x08 \x08"));
        shell
            .input
            .send(ShellInput::Data(Bytes::from_static(b"exit 4\r")))
            .await
            .unwrap();
        assert_eq!(shell.exit.await.unwrap(), Some(4));
    }
}
