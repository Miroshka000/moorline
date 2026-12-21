//! Helpers of the transfer tests: endpoints, a default spec, waiting for progress.

use super::world::World;
use moorline_api::ids::{HostId, TransferId};
use moorline_api::sftp::{ConflictPolicy, Endpoint, TransferEngine, TransferSpec, TransferState};
use std::path::Path;

pub fn remote(host: HostId, path: &str) -> Endpoint {
    Endpoint::Remote {
        host,
        path: path.to_owned(),
    }
}

pub fn local(path: &Path) -> Endpoint {
    Endpoint::Local {
        path: path.to_string_lossy().into_owned(),
    }
}

pub fn spec(source: Endpoint, destination: Endpoint) -> TransferSpec {
    TransferSpec {
        source,
        destination,
        recursive: false,
        on_conflict: ConflictPolicy::Fail,
        preserve: false,
        verify: false,
    }
}

/// Waits until `id` has copied more than `bytes` (or stopped).
pub async fn wait_bytes(world: &World, id: TransferId, bytes: u64) {
    loop {
        let progress = world.engine.status(id).unwrap();
        if progress.bytes_done > bytes
            || progress.state != TransferState::Queued && progress.state != TransferState::Running
        {
            return;
        }
        // Not a sleep: under a paused clock the whole copy would run before it ends.
        tokio::task::yield_now().await;
    }
}
