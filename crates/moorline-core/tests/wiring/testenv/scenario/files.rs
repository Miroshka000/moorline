//! SFTP on the shared session, then the transfer engine on connections of its own.

use super::super::path_text;
use crate::support::servers::{run, wait_done};
use crate::support::unique;
use bytes::Bytes;
use moorline_api::KError;
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::ids::TransferId;
use moorline_api::model::Host;
use moorline_api::sftp::{ConflictPolicy, Endpoint, TransferSpec, TransferState};
use moorline_api::shell::quote_posix;
use moorline_api::ssh::SessionLease;
use moorline_testkit::conformance::EventProbe;
use sha2::{Digest, Sha256};
use std::path::Path;

/// Bytes sent up and back: many pipelined requests, below the size that is split into segments.
const PAYLOAD_BYTES: usize = 3 * 1024 * 1024;

/// A folder with a file of fixed mode, a round trip through the engine, then the folder is gone.
pub(super) async fn sftp(core: &Core, lease: &SessionLease, host: &Host, probe: &mut EventProbe) {
    let fs = core.fs.fs(lease.id).await.unwrap();
    let dir = format!("/tmp/{}", unique("scenario"));
    fs.mkdir(&dir, false).await.unwrap();
    let note = format!("{dir}/note.txt");
    let text = Bytes::from_static(b"written by i1");
    fs.write_file(&note, text.clone(), Some(0o600), None)
        .await
        .unwrap();
    assert_eq!(fs.read_range(&note, 0, 1024).await.unwrap(), text);
    let mode = fs.stat(&note).await.unwrap().mode;
    assert_eq!(mode.map(|m| m & 0o777), Some(0o600));
    let local = tempfile::tempdir().unwrap();
    round_trip(core, lease, host, &dir, local.path(), probe).await;
    fs.remove(&dir, true).await.unwrap();
    let gone = fs.stat(&dir).await;
    assert!(matches!(gone, Err(KError::NotFound(_))), "{gone:?}");
}

/// A file goes up with `verify`, matches on the server and comes back unchanged.
async fn round_trip(
    core: &Core,
    lease: &SessionLease,
    host: &Host,
    dir: &str,
    local: &Path,
    probe: &mut EventProbe,
) {
    let payload: Vec<u8> = (0..PAYLOAD_BYTES).map(|i| (i % 251) as u8).collect();
    let digest = hex::encode(Sha256::digest(&payload));
    let source = local.join("up.bin");
    std::fs::write(&source, &payload).unwrap();
    let remote = Endpoint::Remote {
        host: host.id,
        path: format!("{dir}/up.bin"),
    };
    let up = start(core, local_end(&source), remote.clone()).await;
    let done = wait_done(core, up).await;
    assert_eq!(
        (done.files_done, done.bytes_done),
        (1, PAYLOAD_BYTES as u64)
    );
    probe
        .expect(
            "Transfer done",
            |e| matches!(e, CoreEvent::Transfer(p) if p.id == up && p.state == TransferState::Done),
        )
        .await;
    let sum = format!(
        "sha256sum {}",
        quote_posix(&format!("{dir}/up.bin")).unwrap()
    );
    assert!(run(core, lease, &sum).await.stdout.starts_with(&digest));

    let back = local.join("down.bin");
    let down = start(core, remote, local_end(&back)).await;
    wait_done(core, down).await;
    assert_eq!(
        hex::encode(Sha256::digest(std::fs::read(&back).unwrap())),
        digest
    );
}

fn local_end(path: &Path) -> Endpoint {
    Endpoint::Local {
        path: path_text(path),
    }
}

async fn start(core: &Core, source: Endpoint, destination: Endpoint) -> TransferId {
    let spec = TransferSpec {
        source,
        destination,
        recursive: false,
        on_conflict: ConflictPolicy::Fail,
        preserve: false,
        verify: true,
    };
    core.transfers.start(spec).await.unwrap()
}
