//! One running pty. A thread reads output, one writes input and applies resizes, one waits for
//! the process (see `pumps.rs`). Dropping the handle's input kills the process; when the
//! process exits the pty is closed, which ends the output (ConPTY keeps it open otherwise).

use super::command::Launch;
use super::pumps::{SharedMaster, SharedOutput, pump_input, pump_output, wait_exit};
use moorline_api::ids::ShellId;
use moorline_api::ssh::ShellHandle;
use moorline_api::{KError, KResult};
use portable_pty::{Child, MasterPty, native_pty_system};
use std::io::{ErrorKind, Read, Write};
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

/// Queued input messages (keystrokes, pastes, resizes) before senders wait.
const INPUT_QUEUE: usize = 64;
/// Queued output chunks before the reader waits for the view.
const OUTPUT_QUEUE: usize = 64;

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
