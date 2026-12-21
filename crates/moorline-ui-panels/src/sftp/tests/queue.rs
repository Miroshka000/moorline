//! The transfer queue's buttons: pause, resume and cancel a running copy.

use super::{HOME, open_panel};
use crate::test_support::{click, draw_both_themes, enter_tokio, wait_until};
use gpui::TestAppContext;
use moorline_api::core::Core;
use moorline_api::ids::TransferId;
use moorline_api::sftp::TransferState;
use moorline_testkit::fixtures::ids;
use moorline_testkit::{FakeCore, FakeTransferEngine, TransferPace};
use std::sync::Arc;
use std::time::Duration;

/// 512 KiB at 2 KiB every 10 ms: about two and a half seconds of copying.
const BIG_FILE_BYTES: usize = 512 * 1024;
const SLOW: TransferPace = TransferPace {
    chunk_bytes: 2 * 1024,
    tick: Duration::from_millis(10),
};

/// The fake core with a transfer engine slow enough to press buttons while it copies.
fn slow_core(fake: &FakeCore) -> Core {
    let mut core = fake.core.clone();
    core.transfers = Arc::new(FakeTransferEngine::with_pace(
        fake.fs_world.clone(),
        core.events.clone(),
        SLOW,
    ));
    core
}

fn state(core: &Core, id: TransferId) -> TransferState {
    core.transfers.status(id).map(|p| p.state).unwrap()
}

#[gpui::test]
fn a_copy_is_paused_resumed_and_cancelled_from_the_queue(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let fake = FakeCore::builder().build();
    let big = format!("{HOME}/p10-big.bin");
    fake.fs_world
        .write_file(ids::WEB_1, &big, vec![7u8; BIG_FILE_BYTES])
        .unwrap();
    let core = slow_core(&fake);
    let (_panel, cx) = open_panel(cx, core.clone(), Some(ids::WEB_1), Some(ids::WEB_2));
    click(cx, "left-row-p10-big.bin");
    cx.simulate_keystrokes("f5");
    wait_until(cx, "the copy runs", |_| {
        core.transfers
            .list()
            .iter()
            .any(|p| p.state == TransferState::Running)
    });
    let id = core.transfers.list()[0].id;

    click(cx, "transfer-pause");
    wait_until(cx, "paused", |_| state(&core, id) == TransferState::Paused);
    draw_both_themes(cx);
    click(cx, "transfer-resume");
    wait_until(cx, "running again", |_| {
        state(&core, id) == TransferState::Running
    });
    click(cx, "transfer-cancel");
    wait_until(cx, "cancelled", |_| {
        state(&core, id) == TransferState::Cancelled
    });
    assert!(
        fake.fs_world.read_file(ids::WEB_2, &big).is_none(),
        "a cancelled copy leaves no finished file"
    );
}
