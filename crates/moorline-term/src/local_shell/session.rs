//! One running pty. A thread reads output, one writes input and applies resizes, one waits for
//! the process. Dropping the handle's input kills the process; when the process exits the pty
//! is closed, which ends the output (ConPTY keeps it open otherwise).

use super::command::Launch;
use crate::sync::lock;
use bytes::Bytes;
use moorline_api::ids::ShellId;
use moorline_api::ssh::{ShellHandle, ShellInput};
use moorline_api::term::ADVANCE_CHUNK_BYTES;
use moorline_api::{KError, KResult};
use portable_pty::{Child, ChildKiller, ExitStatus, MasterPty, PtySize, native_pty_system};
use std::io::{ErrorKind, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

/// Queued input messages (keystrokes, pastes, resizes) before senders wait.
const INPUT_QUEUE: usize = 64;
/// Queued output chunks before the reader waits for the view.
const OUTPUT_QUEUE: usize = 64;
/// How long output may still arrive after the process exited, from programs it left behind
/// holding the pty; then the output channel closes.
const OUTPUT_GRACE: Duration = Duration::from_millis(500);

type SharedMaster = Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>;
/// The output sender while output is still wanted.
type SharedOutput = Arc<Mutex<Option<mpsc::Sender<Bytes>>>>;

pub(super) fn start(launch: Launch) -> KResult<ShellHandle> {
    let pty_error = |error: anyhow::Error| KError::Io(format!("local pty: {error:#}"));
    let pair = native_pty_system()
        .openpty(launch.size)
        .map_err(pty_error)?;
    let reader = pair.master.try_clone_reader().map_err(pty_error)?;
    let writer = pair.master.take_writer().map_err(pty_error)?;
    let child = pair
        .slave
        .spawn_command(launch.command)
        .map_err(|error| spawn_error(&launch.name, &error))?;
    // The child has its own copy; ours would keep the pty open after it exits.
    drop(pair.slave);
    let mut killer = child.clone_killer();
    start_threads(child, reader, writer, pair.master).inspect_err(|_| {
        if let Err(error) = killer.kill() {
            tracing::debug!(%error, "local shell ended already");
        }
    })
}

/// Why `name` did not start. portable-pty's Windows message quotes the whole command line and
/// folder, which may hold secrets: only the OS error after it is kept.
fn spawn_error(name: &str, error: &anyhow::Error) -> KError {
    if let Some(io) = error.downcast_ref::<std::io::Error>() {
        return match io.kind() {
            ErrorKind::NotFound => KError::NotFound(format!("program {name}")),
            _ => KError::Io(format!("cannot start {name}: {io}")),
        };
    }
    let message = error.to_string();
    match message.rsplit_once(" failed: ") {
        Some((_, reason)) if reason.contains("(os error") => {
            KError::Io(format!("cannot start {name}: {reason}"))
        }
        _ => KError::Io(format!("cannot start {name}")),
    }
}

fn start_threads(
    child: Box<dyn Child + Send + Sync>,
    reader: Box<dyn Read + Send>,
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
) -> KResult<ShellHandle> {
    let (input_tx, input_rx) = mpsc::channel(INPUT_QUEUE);
    let (output_tx, output_rx) = mpsc::channel(OUTPUT_QUEUE);
    let (exit_tx, exit_rx) = oneshot::channel();
    let master: SharedMaster = Arc::new(Mutex::new(Some(master)));
    let output: SharedOutput = Arc::new(Mutex::new(Some(output_tx)));
    let killer = child.clone_killer();
    let read_output = Arc::clone(&output);
    spawn("moorline-pty-read", move || {
        pump_output(reader, &read_output)
    })?;
    let write_master = Arc::clone(&master);
    spawn("moorline-pty-write", move || {
        pump_input(input_rx, writer, &write_master, killer);
    })?;
    spawn("moorline-pty-wait", move || {
        wait_exit(child, exit_tx, &master, &output);
    })?;
    Ok(ShellHandle {
        id: ShellId::new(),
        session: None,
        input: input_tx,
        output: output_rx,
        exit: exit_rx,
    })
}

fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> KResult<()> {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(body)
        .map(drop)
        .map_err(|error| KError::Internal(format!("cannot start thread {name}: {error}")))
}

fn pump_output(mut reader: Box<dyn Read + Send>, output: &SharedOutput) {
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

fn pump_input(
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

fn wait_exit(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_errors_keep_the_os_reason_but_not_the_command_line() {
        let windows = anyhow::anyhow!(
            "CreateProcessW `\"mysql\" -psecret` in cwd `Some(\"C:\\\\x\")` failed: \
             The system cannot find the file specified. (os error 2)"
        );
        let error = spawn_error("mysql", &windows).to_string();
        assert!(
            !error.contains("secret") && !error.contains("C:"),
            "{error}"
        );
        assert!(
            error.contains("cannot start mysql: The system cannot find"),
            "{error}"
        );
        let unix = anyhow::Error::from(std::io::Error::from(ErrorKind::NotFound));
        assert!(matches!(spawn_error("x", &unix), KError::NotFound(_)));
        let odd = anyhow::anyhow!("something with -psecret");
        assert_eq!(spawn_error("x", &odd).to_string(), "io: cannot start x");
    }
}
