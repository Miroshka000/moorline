//! Starting `moorline --headless-agent` when a tool call finds no app: the binary comes from
//! `<config_dir>/app_path`, runs detached (own process group, no console window) and never
//! inherits the bridge's stdout, which carries MCP.

use crate::app_path::{HEADLESS_AGENT_FLAG, read_app_path};
use crate::sync::locked;
use moorline_api::{KError, KResult};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::Instant;

/// A headless app started this recently is still coming up: wait for it instead of starting
/// another one.
const RELAUNCH_INTERVAL: Duration = Duration::from_secs(30);

pub(super) struct Launcher {
    config_dir: PathBuf,
    last_launch: Mutex<Option<Instant>>,
}

impl Launcher {
    pub(super) fn new(config_dir: PathBuf) -> Self {
        Self {
            config_dir,
            last_launch: Mutex::new(None),
        }
    }

    /// Starts the headless app unless one was started in the last [`RELAUNCH_INTERVAL`].
    pub(super) async fn launch(&self) -> KResult<()> {
        let recent = locked(&self.last_launch).is_some_and(|at| at.elapsed() < RELAUNCH_INTERVAL);
        if recent {
            return Ok(());
        }
        let binary = read_app_path(&self.config_dir).await?;
        spawn_detached(&binary)?;
        *locked(&self.last_launch) = Some(Instant::now());
        tracing::info!(app = %binary.display(), "started Moorline in the background");
        Ok(())
    }
}

fn spawn_detached(binary: &Path) -> KResult<()> {
    let mut command = Command::new(binary);
    command
        .arg(HEADLESS_AGENT_FLAG)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(false);
    detach(&mut command);
    let mut child = command
        .spawn()
        .map_err(|e| KError::Io(format!("starting {}: {e}", binary.display())))?;
    tokio::spawn(async move {
        match child.wait().await {
            Ok(status) if !status.success() => {
                tracing::warn!(%status, "the background Moorline exited");
            }
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e, "lost track of the background Moorline"),
        }
    });
    Ok(())
}

/// Signals aimed at the bridge (Ctrl+C in a terminal) must not reach the app.
#[cfg(unix)]
fn detach(command: &mut Command) {
    command.process_group(0);
}

/// No console window, and its own process group so console signals stay with the bridge.
#[cfg(windows)]
fn detach(command: &mut Command) {
    use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
    stop_lending_stdio();
    command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
}

/// `CreateProcess` hands a child every inheritable handle the bridge holds, `Stdio::null` or
/// not, and the MCP client's pipes are inheritable: the app would keep them open after the
/// bridge exits, and a client waiting for EOF on our stdout or stderr would wait for the app.
/// The bridge never lends its stdio to a child, so it clears the flag for good.
#[cfg(windows)]
fn stop_lending_stdio() {
    use windows_sys::Win32::Foundation::{
        HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation,
    };
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: GetStdHandle only reads the process parameters.
        let handle = unsafe { GetStdHandle(which) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            continue;
        }
        // SAFETY: the handle is this process's own standard handle, open for its lifetime.
        if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) } == 0 {
            let error = std::io::Error::last_os_error();
            tracing::warn!(%error, "the background Moorline may hold the bridge's stdio open");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn without_a_recorded_app_nothing_starts() {
        let dir = tempfile::tempdir().unwrap();
        let launcher = Launcher::new(dir.path().to_owned());
        assert!(matches!(launcher.launch().await, Err(KError::NotFound(_))));
        assert!(locked(&launcher.last_launch).is_none());
    }
}
