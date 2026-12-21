//! Which forwards carry data right now.

use moorline_api::forward::ForwardInfo;
use moorline_api::ids::ForwardId;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Data counts as running this long after a counter last grew: a little longer than the panel
/// takes to read the counters again.
const FRESH: Duration = Duration::from_millis(2500);

/// The byte counters of running forwards, as last read, and when they last grew.
#[derive(Default)]
pub(super) struct Traffic {
    seen: HashMap<ForwardId, Seen>,
}

struct Seen {
    bytes: u64,
    grew: Option<Instant>,
}

impl Traffic {
    /// Takes in the counters read at `now`; forwards that are gone are forgotten.
    pub fn note(&mut self, live: &[ForwardInfo], now: Instant) {
        self.seen = live
            .iter()
            .map(|info| {
                let bytes = info.bytes_in.saturating_add(info.bytes_out);
                let before = self.seen.get(&info.id);
                let grew = match before {
                    Some(before) if bytes > before.bytes => Some(now),
                    Some(before) => before.grew,
                    None => None,
                };
                (info.id, Seen { bytes, grew })
            })
            .collect();
    }

    /// Whether data went through `id` a moment before `now`.
    pub fn runs(&self, id: ForwardId, now: Instant) -> bool {
        self.seen
            .get(&id)
            .and_then(|seen| seen.grew)
            .is_some_and(|grew| now.duration_since(grew) < FRESH)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::forward::{ForwardKind, ForwardSpec, ForwardState};
    use moorline_api::ids::HostId;

    fn info(id: ForwardId, bytes_in: u64) -> ForwardInfo {
        ForwardInfo {
            id,
            spec: ForwardSpec {
                host: HostId::new(),
                kind: ForwardKind::Dynamic {
                    bind_addr: "127.0.0.1".into(),
                    bind_port: 1080,
                },
                auto_start: false,
                label: None,
                created_by: None,
                expires_at: None,
            },
            state: ForwardState::Listening { bound_port: 1080 },
            active_connections: 1,
            bytes_in,
            bytes_out: 0,
        }
    }

    #[test]
    fn data_runs_from_the_moment_a_counter_grows_until_it_rests() {
        let (id, start) = (ForwardId::new(), Instant::now());
        let after = |millis| start + Duration::from_millis(millis);
        let mut traffic = Traffic::default();
        traffic.note(&[info(id, 500)], start);
        assert!(!traffic.runs(id, start), "the first reading says nothing");
        traffic.note(&[info(id, 900)], after(2000));
        assert!(traffic.runs(id, after(2000)));
        // Read again before anything new came: still the same moment.
        traffic.note(&[info(id, 900)], after(2100));
        assert!(traffic.runs(id, after(4000)));
        assert!(!traffic.runs(id, after(5000)));
        traffic.note(&[], after(5000));
        assert!(!traffic.runs(id, after(5000)));
    }
}
