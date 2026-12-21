use super::pause::{jittered, sleep_unless_closing};
use fs4::fs_std::FileExt as _;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::watch;

/// The file whose lock marks the window that serves agents (in the config folder).
pub const BRIDGE_LOCK_FILE_NAME: &str = "bridge.lock";
/// How often a waiting window checks whether the serving one has closed.
const TURN_POLL: Duration = Duration::from_millis(500);

/// One window at a time serves agents: it holds this lock while it does. Another window waits
/// for the lock, so it takes the bridge over as soon as the first one closes, before the bridge
/// would start a headless instance. The OS releases the lock when the process ends.
pub struct BridgeTurn {
    _lock: Option<File>,
}

impl BridgeTurn {
    /// Waits for this window's turn; `None` when the window closes first. A lock file that cannot
    /// be used (read-only folder) does not keep the bridge off: the turn is given without it.
    pub async fn wait(config_dir: &Path, mut closing: watch::Receiver<bool>) -> Option<Self> {
        let path = config_dir.join(BRIDGE_LOCK_FILE_NAME);
        let mut told = false;
        loop {
            match try_lock(path.clone()).await {
                Ok(Some(file)) => return Some(Self { _lock: Some(file) }),
                Ok(None) if !told => {
                    told = true;
                    tracing::info!(
                        "another window serves agents; this one takes over when it closes"
                    );
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(%error, "the bridge lock file is not usable; serving without it");
                    return Some(Self { _lock: None });
                }
            }
            if !sleep_unless_closing(jittered(TURN_POLL), &mut closing).await {
                return None;
            }
        }
    }
}

async fn try_lock(path: PathBuf) -> io::Result<Option<File>> {
    tokio::task::spawn_blocking(move || {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)?;
        Ok(file.try_lock_exclusive()?.then_some(file))
    })
    .await
    .map_err(io::Error::other)?
}
