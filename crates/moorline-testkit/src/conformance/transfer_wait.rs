//! Waiting for transfers in the `transfer_engine` suite.

use super::transfer_engine::SUITE;
use super::{WAIT, ok};
use bytes::Bytes;
use moorline_api::KResult;
use moorline_api::ids::TransferId;
use moorline_api::sftp::{RemoteFs, TransferEngine, TransferProgress, TransferState};
use std::time::{Duration, Instant};

/// How often the suite looks at a transfer's state.
const POLL: Duration = Duration::from_millis(10);

pub(super) async fn read_remote(fs: &dyn RemoteFs, path: &str) -> Bytes {
    ok(
        fs.read_range(path, 0, u64::MAX >> 1).await,
        &format!("{SUITE}: read {path}"),
    )
}

/// Polls until the state of `id` satisfies `wanted`.
pub(super) async fn wait_state(
    engine: &dyn TransferEngine,
    id: TransferId,
    what: &str,
    wanted: impl Fn(&TransferState) -> bool,
) -> TransferProgress {
    let deadline = Instant::now() + WAIT;
    loop {
        let progress = engine.status(id);
        let progress =
            progress.unwrap_or_else(|| panic!("{SUITE}: {what}: status() lost the transfer"));
        if wanted(&progress.state) {
            return progress;
        }
        let state = &progress.state;
        assert!(
            Instant::now() < deadline,
            "{SUITE}: {what}: still {state:?} after {WAIT:?}"
        );
        tokio::time::sleep(POLL).await;
    }
}

pub(super) fn finished(state: &TransferState) -> bool {
    matches!(
        state,
        TransferState::Done | TransferState::Failed { .. } | TransferState::Cancelled
    )
}

/// Waits until the transfer is no longer queued, running or paused.
pub(super) async fn wait_finished(
    engine: &dyn TransferEngine,
    id: TransferId,
    what: &str,
) -> TransferProgress {
    wait_state(engine, id, what, finished).await
}

pub(super) async fn wait_done(
    engine: &dyn TransferEngine,
    id: TransferId,
    what: &str,
) -> TransferProgress {
    let progress = wait_finished(engine, id, what).await;
    assert_eq!(progress.state, TransferState::Done, "{SUITE}: {what}");
    progress
}

/// `start` failed, or the transfer ended `Failed`.
pub(super) async fn expect_failure(
    engine: &dyn TransferEngine,
    started: KResult<TransferId>,
    what: &str,
) {
    if let Ok(id) = started {
        let state = wait_finished(engine, id, what).await.state;
        let failed = matches!(state, TransferState::Failed { .. });
        assert!(failed, "{SUITE}: {what}: expected Failed, got {state:?}");
    }
}
