use moorline_api::event::SessionState;
use moorline_api::sftp::{TransferProgress, TransferState};
use moorline_api::ssh::SessionInfo;

/// Sessions by state, for the status line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SessionCounts {
    pub connected: usize,
    /// Connecting or authenticating.
    pub connecting: usize,
    pub reconnecting: usize,
    pub disconnected: usize,
}

/// Sessions counted by state.
pub fn count_sessions(sessions: &[SessionInfo]) -> SessionCounts {
    let mut counts = SessionCounts::default();
    for session in sessions {
        match session.state {
            SessionState::Connected => counts.connected += 1,
            SessionState::Connecting { .. } | SessionState::Authenticating => {
                counts.connecting += 1
            }
            SessionState::Reconnecting { .. } => counts.reconnecting += 1,
            SessionState::Disconnected { .. } => counts.disconnected += 1,
        }
    }
    counts
}

/// Transfers still in the queue, summed up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TransferTotals {
    /// Running, queued or paused.
    pub active: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub bytes_per_sec: u64,
    pub files_in_flight: usize,
}

impl TransferTotals {
    /// Whole percent done, `None` while the size is unknown.
    pub fn percent(&self) -> Option<u64> {
        (self.bytes_total > 0)
            .then(|| self.bytes_done.min(self.bytes_total) * 100 / self.bytes_total)
    }
}

/// Transfers still queued, running or paused, summed up.
pub fn transfer_totals(transfers: &[TransferProgress]) -> TransferTotals {
    transfers
        .iter()
        .filter(|t| {
            matches!(
                t.state,
                TransferState::Queued | TransferState::Running | TransferState::Paused
            )
        })
        .fold(TransferTotals::default(), |mut totals, t| {
            totals.active += 1;
            totals.bytes_done = totals.bytes_done.saturating_add(t.bytes_done);
            totals.bytes_total = totals.bytes_total.saturating_add(t.bytes_total);
            totals.bytes_per_sec = totals.bytes_per_sec.saturating_add(t.bytes_per_sec);
            totals.files_in_flight += t.active_files.len();
            totals
        })
}

/// `1.5 MB`, `830 KB`, `12 B` (decimal units, one decimal from MB up).
pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1_000;
    const MB: u64 = 1_000_000;
    const GB: u64 = 1_000_000_000;
    match bytes {
        b if b >= GB => format!("{:.1} GB", b as f64 / GB as f64),
        b if b >= MB => format!("{:.1} MB", b as f64 / MB as f64),
        b if b >= KB => format!("{} KB", b / KB),
        b => format!("{b} B"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ids::{HostId, SessionId, TransferId};

    fn session(state: SessionState) -> SessionInfo {
        SessionInfo {
            id: SessionId::new(),
            host: HostId::new(),
            state,
            server_version: None,
            remote_os: None,
            connected_at: None,
        }
    }

    fn transfer(state: TransferState, done: u64, total: u64) -> TransferProgress {
        TransferProgress {
            id: TransferId::new(),
            state,
            files_total: 1,
            files_done: 0,
            bytes_total: total,
            bytes_done: done,
            bytes_per_sec: 1_000,
            active_files: vec!["a.bin".into()],
            skipped: Vec::new(),
            skipped_total: 0,
        }
    }

    #[test]
    fn sessions_are_counted_by_state() {
        let counts = count_sessions(&[
            session(SessionState::Connected),
            session(SessionState::Connected),
            session(SessionState::Reconnecting { attempt: 2 }),
            session(SessionState::Authenticating),
        ]);
        assert_eq!(counts.connected, 2);
        assert_eq!(counts.reconnecting, 1);
        assert_eq!(counts.connecting, 1);
    }

    #[test]
    fn finished_transfers_leave_the_totals() {
        let totals = transfer_totals(&[
            transfer(TransferState::Running, 50, 100),
            transfer(TransferState::Queued, 0, 100),
            transfer(TransferState::Done, 100, 100),
        ]);
        assert_eq!(totals.active, 2);
        assert_eq!(totals.percent(), Some(25));
        assert_eq!(totals.bytes_per_sec, 2_000);
        assert_eq!(TransferTotals::default().percent(), None);
    }

    #[test]
    fn sizes_read_like_a_human_wrote_them() {
        assert_eq!(format_bytes(12), "12 B");
        assert_eq!(format_bytes(830_000), "830 KB");
        assert_eq!(format_bytes(1_500_000), "1.5 MB");
        assert_eq!(format_bytes(2_000_000_000), "2.0 GB");
    }
}
