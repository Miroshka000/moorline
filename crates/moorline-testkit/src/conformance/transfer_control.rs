//! Pause, resume and cancel in `transfer_engine`. Rules: after `pause` nothing new starts, so
//! once the requests already sent land, `bytes_done` stands still and the state stays `Paused`
//! until `resume`; pause and resume keep the content right; a cancelled transfer ends
//! `Cancelled` and leaves no file under the destination name; `pause`, `resume` and `cancel` of
//! a finished transfer return `Ok` and change nothing; unknown ids are `None` / `NotFound`.
//!
//! A check starts a big copy and controls it at once. On a fast link the copy may still end
//! first; then the check tries again with a new copy and fails only if no attempt was caught.

use super::ok;
use super::transfer_engine::{Dirs, SUITE, TransferFixture, content, remote, spec};
use super::transfer_wait::{read_remote, wait_done, wait_finished, wait_state};
use bytes::Bytes;
use moorline_api::KError;
use moorline_api::ids::TransferId;
use moorline_api::sftp::TransferState;
use std::time::Duration;

/// Size of the file the pause and cancel checks copy: big enough to still be running.
const BIG_FILE_BYTES: usize = 8 * 1024 * 1024;
/// Copies a check starts before it gives up catching one running.
const ATTEMPTS: usize = 3;
/// Time for requests sent before a pause to land.
const PAUSE_SETTLE: Duration = Duration::from_millis(200);
/// How long a paused transfer must then stand still.
const PAUSE_HOLD: Duration = Duration::from_millis(200);

/// Starts copying a big file to `name` on b.
async fn start_big(
    fx: &TransferFixture<'_>,
    dirs: &Dirs,
    name: &str,
) -> (TransferId, Bytes, String) {
    let data = content(BIG_FILE_BYTES, 4);
    let src = format!("{}/big.bin", dirs.a);
    ok(
        fx.a.fs.write_file(&src, data.clone(), None, None).await,
        "transfer_engine: write",
    );
    let dst = format!("{}/{name}", dirs.b);
    let started = fx
        .engine
        .start(spec(remote(fx.a.host, &src), remote(fx.b.host, &dst)))
        .await;
    (ok(started, "transfer_engine: start"), data, dst)
}

pub(super) async fn pause_resume(fx: &TransferFixture<'_>, dirs: &Dirs) {
    for attempt in 1..=ATTEMPTS {
        if pause_once(fx, dirs, attempt).await {
            return;
        }
    }
    panic!("{SUITE}: pause: all {ATTEMPTS} copies of {BIG_FILE_BYTES} bytes ended before it");
}

/// Pauses and resumes one copy; false when the copy ended before the pause.
async fn pause_once(fx: &TransferFixture<'_>, dirs: &Dirs, attempt: usize) -> bool {
    let (id, data, dst) = start_big(fx, dirs, &format!("paused-{attempt}.bin")).await;
    ok(fx.engine.pause(id).await, "transfer_engine: pause");
    let paused_or_done =
        |s: &TransferState| matches!(s, TransferState::Paused | TransferState::Done);
    let state = wait_state(fx.engine, id, "pause", paused_or_done)
        .await
        .state;
    let caught = state == TransferState::Paused;
    if caught {
        stands_still(fx, id).await;
    }
    ok(fx.engine.resume(id).await, "transfer_engine: resume");
    wait_done(fx.engine, id, "pause and resume").await;
    assert_eq!(
        read_remote(fx.b.fs, &dst).await,
        data,
        "{SUITE}: content after pause and resume"
    );
    caught
}

async fn stands_still(fx: &TransferFixture<'_>, id: TransferId) {
    tokio::time::sleep(PAUSE_SETTLE).await;
    let before = paused_bytes(fx, id);
    tokio::time::sleep(PAUSE_HOLD).await;
    let after = paused_bytes(fx, id);
    assert_eq!(
        before, after,
        "{SUITE}: bytes_done of a paused transfer stands still"
    );
}

fn paused_bytes(fx: &TransferFixture<'_>, id: TransferId) -> u64 {
    let progress = fx.engine.status(id);
    let progress = progress.unwrap_or_else(|| panic!("{SUITE}: status() lost a paused transfer"));
    assert_eq!(
        progress.state,
        TransferState::Paused,
        "{SUITE}: a paused transfer stays paused"
    );
    progress.bytes_done
}

pub(super) async fn cancel(fx: &TransferFixture<'_>, dirs: &Dirs) {
    for attempt in 1..=ATTEMPTS {
        let (id, _, dst) = start_big(fx, dirs, &format!("cancelled-{attempt}.bin")).await;
        ok(fx.engine.cancel(id).await, "transfer_engine: cancel");
        match wait_finished(fx.engine, id, "cancel").await.state {
            TransferState::Cancelled => {
                let at_destination = fx.b.fs.stat(&dst).await;
                expect_err!(
                    at_destination,
                    KError::NotFound(_),
                    "{SUITE}: no file under the destination name after cancel"
                );
                return;
            }
            TransferState::Done => {}
            other => panic!("{SUITE}: cancel ends Cancelled (or Done if too late), got {other:?}"),
        }
    }
    panic!("{SUITE}: cancel: all {ATTEMPTS} copies of {BIG_FILE_BYTES} bytes ended before it");
}

/// Controls of a finished transfer are accepted and change nothing.
pub(super) async fn finished(fx: &TransferFixture<'_>, dirs: &Dirs) {
    let src = format!("{}/finished.txt", dirs.a);
    let written =
        fx.a.fs
            .write_file(&src, Bytes::from_static(b"done"), None, None)
            .await;
    ok(written, "transfer_engine: write");
    let dst = format!("{}/finished.txt", dirs.b);
    let started = fx
        .engine
        .start(spec(remote(fx.a.host, &src), remote(fx.b.host, &dst)))
        .await;
    let id = ok(started, "transfer_engine: start");
    wait_done(fx.engine, id, "a small copy").await;
    let paused = fx.engine.pause(id).await;
    ok(paused, "transfer_engine: pause a finished transfer");
    let resumed = fx.engine.resume(id).await;
    ok(resumed, "transfer_engine: resume a finished transfer");
    let cancelled = fx.engine.cancel(id).await;
    ok(cancelled, "transfer_engine: cancel a finished transfer");
    let state = fx.engine.status(id).map(|p| p.state);
    assert_eq!(
        state,
        Some(TransferState::Done),
        "{SUITE}: controls leave a finished transfer Done"
    );
    let kept = read_remote(fx.b.fs, &dst).await;
    assert_eq!(kept.as_ref(), b"done", "{SUITE}: a finished copy stays");
}

pub(super) async fn unknown_ids(fx: &TransferFixture<'_>) {
    let unknown = TransferId::new();
    assert!(
        fx.engine.status(unknown).is_none(),
        "{SUITE}: status of an unknown id"
    );
    expect_err!(
        fx.engine.pause(unknown).await,
        KError::NotFound(_),
        "{SUITE}: pause an unknown id"
    );
    expect_err!(
        fx.engine.resume(unknown).await,
        KError::NotFound(_),
        "{SUITE}: resume an unknown id"
    );
    expect_err!(
        fx.engine.cancel(unknown).await,
        KError::NotFound(_),
        "{SUITE}: cancel an unknown id"
    );
}
