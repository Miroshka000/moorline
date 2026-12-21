//! A shell that plays back a recorded full-screen app: it echoes what is typed after its
//! prompt, plays the recording up to the app's last frame when the app's command is run, and
//! the rest (the app leaving the screen) when the app's quit key arrives.

use async_trait::async_trait;
use bytes::Bytes;
use moorline_api::KResult;
use moorline_api::ids::ShellId;
use moorline_api::ssh::{PtyRequest, ShellHandle, ShellInput};
use moorline_api::term::LocalShellSpawner;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

const PROMPT: &[u8] = b"tester@p8-replay:~$ ";

/// One recorded app.
#[derive(Clone)]
pub struct Recording {
    pub command: &'static str,
    /// From the start to the last frame on screen.
    pub running: &'static [u8],
    /// Leaving the alternate screen, after `quit_key`.
    pub quitting: &'static [u8],
    pub quit_key: &'static [u8],
}

#[derive(Clone)]
pub struct ReplayShells {
    recording: Recording,
    /// Every byte typed while the app was on screen.
    keys: Arc<Mutex<Vec<u8>>>,
}

impl ReplayShells {
    pub fn new(recording: Recording) -> Self {
        Self {
            recording,
            keys: Arc::default(),
        }
    }

    pub fn keys_in_app(&self) -> Vec<u8> {
        self.keys.lock().unwrap().clone()
    }
}

#[async_trait]
impl LocalShellSpawner for ReplayShells {
    async fn spawn(
        &self,
        _pty: PtyRequest,
        _program: Option<String>,
        _cwd: Option<String>,
    ) -> KResult<ShellHandle> {
        let (input, input_rx) = mpsc::channel(64);
        let (output, output_rx) = mpsc::channel(64);
        let (exit_tx, exit) = oneshot::channel();
        let shell = self.clone();
        tokio::spawn(async move {
            shell.play(input_rx, output).await;
            exit_tx.send(Some(0)).ok();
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

impl ReplayShells {
    async fn play(&self, mut input: mpsc::Receiver<ShellInput>, output: mpsc::Sender<Bytes>) {
        if output.send(Bytes::from_static(PROMPT)).await.is_err() {
            return;
        }
        let (mut line, mut in_app) = (Vec::new(), false);
        while let Some(item) = input.recv().await {
            let ShellInput::Data(bytes) = item else {
                continue;
            };
            let reply = if in_app {
                self.keys.lock().unwrap().extend_from_slice(&bytes);
                in_app = bytes != self.recording.quit_key;
                if in_app {
                    continue;
                }
                [self.recording.quitting, PROMPT].concat()
            } else {
                self.typed(&bytes, &mut line, &mut in_app)
            };
            if output.send(Bytes::from(reply)).await.is_err() {
                return;
            }
        }
    }

    /// Echo of typed bytes; Enter runs the line: the recording for its command, a new prompt
    /// for anything else.
    fn typed(&self, bytes: &[u8], line: &mut Vec<u8>, in_app: &mut bool) -> Vec<u8> {
        let mut echo = Vec::new();
        for &byte in bytes {
            if byte != b'\r' {
                line.push(byte);
                echo.push(byte);
                continue;
            }
            echo.extend_from_slice(b"\r\n");
            if std::mem::take(line) == self.recording.command.as_bytes() {
                echo.extend_from_slice(self.recording.running);
                *in_app = true;
                return echo;
            }
            echo.extend_from_slice(PROMPT);
        }
        echo
    }
}
