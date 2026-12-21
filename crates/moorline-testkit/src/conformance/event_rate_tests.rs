//! The progress-rate rule of `transfer_engine` catches floods.

use super::EventProbe;
use super::transfer_engine::event_rate;
use moorline_api::event::CoreEvent;
use moorline_api::ids::TransferId;
use moorline_api::sftp::{TransferProgress, TransferState};
use std::time::Duration;
use tokio::sync::broadcast;

fn progress(id: TransferId, state: TransferState) -> CoreEvent {
    CoreEvent::Transfer(TransferProgress {
        id,
        state,
        files_total: 1,
        files_done: 0,
        bytes_total: 1,
        bytes_done: 0,
        bytes_per_sec: 0,
        active_files: Vec::new(),
        skipped: Vec::new(),
        skipped_total: 0,
    })
}

/// Sends `running` progress events and then `Done` for one transfer.
fn send_transfer(events: &broadcast::Sender<CoreEvent>, id: TransferId, running: usize) {
    for _ in 0..running {
        events.send(progress(id, TransferState::Running)).unwrap();
    }
    events.send(progress(id, TransferState::Done)).unwrap();
}

#[tokio::test]
async fn a_few_events_pass() {
    let (events, _keep) = broadcast::channel(64);
    let mut probe = EventProbe::new(&events);
    let id = TransferId::new();
    send_transfer(&events, id, 3);
    event_rate(&mut probe, id, Duration::from_secs(1)).await;
}

#[tokio::test]
#[should_panic(expected = "progress events")]
async fn a_flood_before_done_fails() {
    let (events, _keep) = broadcast::channel(4096);
    let mut probe = EventProbe::new(&events);
    let id = TransferId::new();
    send_transfer(&events, id, 1000);
    event_rate(&mut probe, id, Duration::from_secs(1)).await;
}

#[tokio::test]
#[should_panic(expected = "progress events")]
async fn a_flood_that_overruns_the_bus_fails() {
    let (events, _keep) = broadcast::channel(16);
    let mut probe = EventProbe::new(&events);
    let id = TransferId::new();
    send_transfer(&events, id, 1000);
    event_rate(&mut probe, id, Duration::from_secs(1)).await;
}

#[tokio::test]
async fn other_transfers_do_not_count() {
    let (events, _keep) = broadcast::channel(4096);
    let mut probe = EventProbe::new(&events);
    let (id, other) = (TransferId::new(), TransferId::new());
    for _ in 0..1000 {
        events
            .send(progress(other, TransferState::Running))
            .unwrap();
    }
    send_transfer(&events, id, 2);
    event_rate(&mut probe, id, Duration::from_secs(1)).await;
}
