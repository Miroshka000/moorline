//! `transfer_engine`: the destination path is where the copy lands (not a folder to copy into).
//! Rules: a transfer goes `Queued`/`Running` → `Done` with `files_done == files_total` and
//! `bytes_done == bytes_total`; it is in `list()` and `status()`; `Transfer` events come at most
//! 4 a second while running (state changes always); a folder needs `recursive` and a missing
//! source fails (`start` returns the error, or the transfer ends `Failed`); conflict policies,
//! `Resume` from `<name>.moorline-part` and `verify` behave as in `transfer_checks`; pause,
//! resume, cancel (also of a finished transfer) and unknown ids as in `transfer_control`.

use super::transfer_wait::{read_remote, wait_done};
use super::{EventProbe, ok, unique};
use super::{transfer_checks, transfer_control};
use bytes::Bytes;
use moorline_api::event::CoreEvent;
use moorline_api::ids::{HostId, TransferId};
use moorline_api::sftp::{
    ConflictPolicy, Endpoint, RemoteFs, TransferEngine, TransferSpec, TransferState,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

pub(super) const SUITE: &str = "transfer_engine";
/// Progress events allowed per second while running, plus slack for state changes.
const EVENTS_PER_SEC: f64 = 4.0;
const EVENT_SLACK: usize = 4;

/// One server side of the suite.
pub struct RemoteSide<'a> {
    pub host: HostId,
    pub fs: &'a dyn RemoteFs,
    /// An existing, writable folder on that host; the suite works in a subfolder.
    pub dir: &'a str,
}

pub struct TransferFixture<'a> {
    pub engine: &'a dyn TransferEngine,
    pub events: &'a broadcast::Sender<CoreEvent>,
    /// Two servers (they may be the same host twice).
    pub a: RemoteSide<'a>,
    pub b: RemoteSide<'a>,
    /// An existing, writable folder on this machine.
    pub local_dir: &'a Path,
}

/// Folders the suite made, removed at the end.
pub(super) struct Dirs {
    pub(super) a: String,
    pub(super) b: String,
    pub(super) local: PathBuf,
}

/// Runs the `transfer_engine` suite.
pub async fn transfer_engine(fx: &TransferFixture<'_>) {
    let dirs = make_dirs(fx).await;
    server_to_server(fx, &dirs).await;
    local_and_back(fx, &dirs).await;
    transfer_checks::folders(fx, &dirs).await;
    transfer_checks::conflicts(fx, &dirs).await;
    transfer_checks::resume_and_verify(fx, &dirs).await;
    transfer_control::pause_resume(fx, &dirs).await;
    transfer_control::cancel(fx, &dirs).await;
    transfer_control::finished(fx, &dirs).await;
    transfer_control::unknown_ids(fx).await;
    clean_up(fx, &dirs).await;
}

async fn make_dirs(fx: &TransferFixture<'_>) -> Dirs {
    let name = unique("moorline-conformance");
    let dirs = Dirs {
        a: format!("{}/{name}", fx.a.dir.trim_end_matches('/')),
        b: format!("{}/{name}", fx.b.dir.trim_end_matches('/')),
        local: fx.local_dir.join(&name),
    };
    ok(
        fx.a.fs.mkdir(&dirs.a, true).await,
        "transfer_engine: mkdir on a",
    );
    ok(
        fx.b.fs.mkdir(&dirs.b, true).await,
        "transfer_engine: mkdir on b",
    );
    let local = tokio::fs::create_dir_all(&dirs.local).await;
    ok(local.map_err(Into::into), "transfer_engine: local mkdir");
    dirs
}

async fn clean_up(fx: &TransferFixture<'_>, dirs: &Dirs) {
    ok(
        fx.a.fs.remove(&dirs.a, true).await,
        "transfer_engine: clean up a",
    );
    if dirs.b != dirs.a {
        ok(
            fx.b.fs.remove(&dirs.b, true).await,
            "transfer_engine: clean up b",
        );
    }
    let local = tokio::fs::remove_dir_all(&dirs.local).await;
    ok(local.map_err(Into::into), "transfer_engine: clean up");
}

async fn server_to_server(fx: &TransferFixture<'_>, dirs: &Dirs) {
    let data = content(1024 * 1024 + 7, 1);
    let src = format!("{}/one.bin", dirs.a);
    let dst = format!("{}/one-copy.bin", dirs.b);
    ok(
        fx.a.fs.write_file(&src, data.clone(), None, None).await,
        "transfer_engine: write",
    );
    let mut probe = EventProbe::new(fx.events);
    let started = Instant::now();
    let copy = spec(remote(fx.a.host, &src), remote(fx.b.host, &dst));
    let id = ok(fx.engine.start(copy).await, "transfer_engine: start");
    let done = wait_done(fx.engine, id, "server to server").await;
    let counts = (
        done.files_done,
        done.files_total,
        done.bytes_done,
        done.bytes_total,
    );
    let size = data.len() as u64;
    assert_eq!(
        counts,
        (1, 1, size, size),
        "{SUITE}: file and byte counts when done"
    );
    assert!(
        done.active_files.is_empty(),
        "{SUITE}: no active files when done"
    );
    assert!(
        fx.engine.list().iter().any(|p| p.id == id),
        "{SUITE}: list() has the transfer"
    );
    assert_eq!(
        read_remote(fx.b.fs, &dst).await,
        data,
        "{SUITE}: the copy equals the source"
    );
    event_rate(&mut probe, id, started.elapsed()).await;
}

/// A `Done` event came, and up to it no more progress events than 4 a second (plus state
/// changes). The probe must have been made before the transfer started.
pub(super) async fn event_rate(probe: &mut EventProbe, id: TransferId, elapsed: Duration) {
    let count = probe
        .count_until(
            "transfer_engine: a Done event",
            |e| matches!(e, CoreEvent::Transfer(p) if p.id == id),
            |e| matches!(e, CoreEvent::Transfer(p) if p.id == id && p.state == TransferState::Done),
        )
        .await;
    let allowed = (elapsed.as_secs_f64() * EVENTS_PER_SEC).ceil() as usize + EVENT_SLACK;
    assert!(
        count <= allowed,
        "{SUITE}: {count} progress events in {elapsed:?}"
    );
}

async fn local_and_back(fx: &TransferFixture<'_>, dirs: &Dirs) {
    let data = content(300 * 1024, 2);
    let local = dirs.local.join("up.bin");
    let written = tokio::fs::write(&local, &data).await;
    ok(
        written.map_err(Into::into),
        "transfer_engine: write a local file",
    );
    let remote_path = format!("{}/up.bin", dirs.a);
    let up = spec(local_endpoint(&local), remote(fx.a.host, &remote_path));
    let id = ok(
        fx.engine.start(up).await,
        "transfer_engine: start an upload",
    );
    wait_done(fx.engine, id, "upload").await;
    assert_eq!(
        read_remote(fx.a.fs, &remote_path).await,
        data,
        "{SUITE}: upload"
    );

    let back = dirs.local.join("down.bin");
    let down = spec(remote(fx.a.host, &remote_path), local_endpoint(&back));
    let id = ok(
        fx.engine.start(down).await,
        "transfer_engine: start a download",
    );
    wait_done(fx.engine, id, "download").await;
    let local_copy = tokio::fs::read(&back).await.map_err(Into::into);
    let local_copy = ok(local_copy, "transfer_engine: read the download");
    assert_eq!(local_copy, data.as_ref(), "{SUITE}: download");
}

/// Pseudo-random bytes, the same for the same seed.
pub(super) fn content(len: usize, seed: u64) -> Bytes {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[0]
        })
        .collect()
}

pub(super) fn remote(host: HostId, path: &str) -> Endpoint {
    Endpoint::Remote {
        host,
        path: path.to_owned(),
    }
}

pub(super) fn local_endpoint(path: &Path) -> Endpoint {
    Endpoint::Local {
        path: path.to_string_lossy().into_owned(),
    }
}

pub(super) fn spec(source: Endpoint, destination: Endpoint) -> TransferSpec {
    TransferSpec {
        source,
        destination,
        recursive: false,
        on_conflict: ConflictPolicy::Fail,
        preserve: false,
        verify: false,
    }
}
