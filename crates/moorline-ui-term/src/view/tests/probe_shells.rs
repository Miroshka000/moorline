//! Local shells whose far end the test holds: what the view typed and resized, and output,
//! exit and the pty request on the other side.

use async_trait::async_trait;
use bytes::Bytes;
use moorline_api::KResult;
use moorline_api::ids::ShellId;
use moorline_api::ssh::{PtyRequest, ShellHandle, ShellInput};
use moorline_api::term::LocalShellSpawner;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

/// The far end of a shell the view started.
struct ShellEnd {
    pty: PtyRequest,
    input: mpsc::Receiver<ShellInput>,
    received: Vec<ShellInput>,
    output: mpsc::Sender<Bytes>,
    exit: Option<oneshot::Sender<Option<i32>>>,
}

/// Local shells whose other end the test holds.
#[derive(Clone, Default)]
pub(super) struct ProbeShells {
    ends: Arc<Mutex<Vec<ShellEnd>>>,
}

#[async_trait]
impl LocalShellSpawner for ProbeShells {
    async fn spawn(
        &self,
        pty: PtyRequest,
        _program: Option<String>,
        _cwd: Option<String>,
    ) -> KResult<ShellHandle> {
        let (input, input_rx) = mpsc::channel(1024);
        let (output_tx, output) = mpsc::channel(1024);
        let (exit_tx, exit) = oneshot::channel();
        self.ends.lock().unwrap().push(ShellEnd {
            pty,
            input: input_rx,
            received: Vec::new(),
            output: output_tx,
            exit: Some(exit_tx),
        });
        Ok(ShellHandle {
            id: ShellId::new(),
            session: None,
            input,
            output,
            exit,
        })
    }
}

impl ProbeShells {
    pub(super) fn count(&self) -> usize {
        self.ends.lock().unwrap().len()
    }

    pub(super) fn print(&self, shell: usize, text: &str) {
        let output = self.ends.lock().unwrap()[shell].output.clone();
        output.try_send(Bytes::from(text.to_owned())).unwrap();
    }

    pub(super) fn exit(&self, shell: usize, code: Option<i32>) {
        let mut ends = self.ends.lock().unwrap();
        let end = &mut ends[shell];
        end.exit.take().unwrap().send(code).unwrap();
        let (closed, _) = mpsc::channel(1);
        end.output = closed;
    }

    pub(super) fn pty(&self, shell: usize) -> PtyRequest {
        self.ends.lock().unwrap()[shell].pty.clone()
    }

    /// Everything the view wrote to `shell` so far: data bytes and resizes.
    pub(super) fn received(&self, shell: usize) -> (Vec<u8>, Vec<(u16, u16)>) {
        let mut ends = self.ends.lock().unwrap();
        let end = &mut ends[shell];
        while let Ok(item) = end.input.try_recv() {
            end.received.push(item);
        }
        let mut data = Vec::new();
        let mut resizes = Vec::new();
        for item in &end.received {
            match item {
                ShellInput::Data(bytes) => data.extend_from_slice(bytes),
                ShellInput::Resize { cols, rows, .. } => resizes.push((*cols, *rows)),
                ShellInput::Eof => {}
            }
        }
        (data, resizes)
    }

    pub(super) fn typed(&self, shell: usize) -> String {
        String::from_utf8_lossy(&self.received(shell).0).into_owned()
    }
}
