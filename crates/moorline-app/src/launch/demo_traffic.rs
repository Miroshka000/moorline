use moorline_api::forward::{ForwardManager as _, ForwardState};
use moorline_testkit::FakeCore;
use std::sync::Arc;
use std::time::Duration;

/// How often the demo forwards carry something, and for how many turns out of [`ROUND`].
const TURN: Duration = Duration::from_secs(2);
const BUSY_TURNS: u32 = 5;
const ROUND: u32 = 8;
/// What a turn adds to the counters: in and out.
const PER_TURN: (u64, u64) = (48 * 1024, 6 * 1024);

/// Demo builds: data goes through the running forwards on and off, as through real ones, so the
/// forwards page can be seen at work.
pub(super) fn run_demo_traffic(fake: &FakeCore) {
    let forwards = Arc::clone(&fake.forwards);
    tokio::spawn(async move {
        for turn in (0..ROUND).cycle() {
            tokio::time::sleep(TURN).await;
            if turn >= BUSY_TURNS {
                continue;
            }
            for info in forwards.list() {
                if !matches!(info.state, ForwardState::Listening { .. }) {
                    continue;
                }
                let (bytes_in, bytes_out) =
                    (info.bytes_in + PER_TURN.0, info.bytes_out + PER_TURN.1);
                // Closed since the list was read: nothing to count.
                let _closed = forwards.record_traffic(info.id, 2, bytes_in, bytes_out);
            }
        }
    });
}
