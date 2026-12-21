//! The threads of a running pty: output to the view, input and resizes to the pty, and the
//! wait for the process to exit.

use crate::sync::lock;
use bytes::Bytes;
use moorline_api::ssh::ShellInput;
use moorline_api::term::ADVANCE_CHUNK_BYTES;
use portable_pty::{Child, ChildKiller, ExitStatus, MasterPty, PtySize};
use std::io::{ErrorKind, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

/// How long output may still arrive after the process exited, from programs it left behind
/// holding the pty; then the output channel closes.
const OUTPUT_GRACE: Duration = Duration::from_millis(500);

pub(super) type SharedMaster = Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>;
/// The output sender while output is still wanted.
pub(super) type SharedOutput = Arc<Mutex<Option<mpsc::Sender<Bytes>>>>;

pub(super) fn pump_output(mut reader: Box<dyn Read + Send>, output: &SharedOutput) {
    let mut buffer = vec![0; ADVANCE_CHUNK_BYTES];
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            // EIO on Linux once the process and everything it left behind are gone.
            Err(error) => {
                tracing::debug!(%error, "local pty output ended");
                break;
            }
        };
        // Without a receiver keep reading anyway: ConPTY waits for its pipe to drain on close.
        let sender = lock(output).clone();
        if let Some(sender) = sender {
            let chunk = Bytes::copy_from_slice(&buffer[..read]);
            if sender.blocking_send(chunk).is_err() {
                lock(output).take();
            }
        }
    }
    lock(output).take();
}

pub(super) fn pump_input(
    mut input: mpsc::Receiver<ShellInput>,
    writer: Box<dyn Write + Send>,
    master: &SharedMaster,
    mut killer: Box<dyn ChildKiller + Send + Sync>,
) {
    let mut writer = Some(writer);
    while let Some(message) = input.blocking_recv() {
        match message {
            ShellInput::Data(bytes) => write_input(&mut writer, &bytes),
            ShellInput::Resize {
                cols,
                rows,
                pixel_width,
                pixel_height,
            } => {
                let size = PtySize {
                    rows: rows.max(1),
                    cols: cols.max(1),
                    pixel_width,
                    pixel_height,
                };
                if let Some(Err(error)) = lock(master).as_ref().map(|pty| pty.resize(size)) {
                    tracing::debug!(error = %error, "local pty resize failed");
                }
            }
            // Dropping the writer sends EOF (VEOF on Unix, a closed pipe on Windows).
            ShellInput::Eof => writer = None,
        }
    }
    // The handle is gone: end the shell, as closing a terminal window does.
    drop(writer);
    if let Err(error) = killer.kill() {
        tracing::debug!(%error, "local shell ended already");
    }
    lock(master).take();
}

fn write_input(writer: &mut Option<Box<dyn Write + Send>>, bytes: &[u8]) {
    let Some(pty) = writer.as_mut() else {
        return;
    };
    if let Err(error) = pty.write_all(bytes).and_then(|()| pty.flush()) {
        tracing::debug!(%error, "local pty input closed");
        *writer = None;
    }
}

pub(super) fn wait_exit(
    mut child: Box<dyn Child + Send + Sync>,
    exit: oneshot::Sender<Option<i32>>,
    master: &SharedMaster,
    output: &SharedOutput,
) {
    let code = match child.wait() {
        Ok(status) => exit_code(&status),
        Err(error) => {
            tracing::debug!(%error, "waiting for the local shell failed");
            None
        }
    };
    if exit.send(code).is_err() {
        tracing::debug!("nobody waits for the local shell's exit code");
    }
    // After the exit code: closing a ConPTY may wait until its output is read.
    lock(master).take();
    std::thread::sleep(OUTPUT_GRACE);
    lock(output).take();
}

/// `None` when a signal ended the process; Windows codes above `i32::MAX` keep their bits.
fn exit_code(status: &ExitStatus) -> Option<i32> {
    if status.signal().is_some() {
        return None;
    }
    Some(i32::from_ne_bytes(status.exit_code().to_ne_bytes()))
}
