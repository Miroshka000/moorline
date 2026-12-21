//! The transfer queue's rows: the engine's list kept current by progress events.

use moorline_api::ids::TransferId;
use moorline_api::sftp::{TransferProgress, TransferState};
use std::collections::{HashMap, HashSet};

/// Finished one way or another: nothing more will happen to it.
pub fn is_finished(state: &TransferState) -> bool {
    matches!(
        state,
        TransferState::Done | TransferState::Failed { .. } | TransferState::Cancelled
    )
}

/// 0.0..=1.0 for the progress bar.
pub fn ratio(progress: &TransferProgress) -> f32 {
    if progress.state == TransferState::Done {
        return 1.0;
    }
    if progress.bytes_total == 0 {
        return 0.0;
    }
    (progress.bytes_done as f64 / progress.bytes_total as f64).clamp(0.0, 1.0) as f32
}

/// Transfers in start order, with the titles the panel gave the ones it started.
#[derive(Debug, Default)]
pub struct TransferBook {
    rows: Vec<TransferProgress>,
    titles: HashMap<TransferId, String>,
    /// Finished transfers the user cleared from view.
    cleared: HashSet<TransferId>,
}

impl TransferBook {
    /// Replaces the rows with the engine's list (on open and after missed events).
    pub fn reset(&mut self, list: Vec<TransferProgress>) {
        self.rows = list;
    }

    /// One progress event: updates the row or appends a new transfer.
    pub fn apply(&mut self, progress: TransferProgress) {
        match self.rows.iter_mut().find(|row| row.id == progress.id) {
            Some(row) => *row = progress,
            None => self.rows.push(progress),
        }
    }

    /// Names a transfer the panel started.
    pub fn set_title(&mut self, id: TransferId, title: String) {
        self.titles.insert(id, title);
    }

    /// The name the panel gave the transfer, if it started it.
    pub fn title(&self, id: TransferId) -> Option<&str> {
        self.titles.get(&id).map(String::as_str)
    }

    /// Hides every finished transfer.
    pub fn clear_finished(&mut self) {
        let finished = self.rows.iter().filter(|row| is_finished(&row.state));
        self.cleared.extend(finished.map(|row| row.id));
    }

    /// Rows still shown, newest last.
    pub fn visible(&self) -> impl DoubleEndedIterator<Item = &TransferProgress> {
        self.rows
            .iter()
            .filter(|row| !self.cleared.contains(&row.id))
    }

    /// Whether a shown transfer is finished, so "clear finished" applies.
    pub fn has_finished(&self) -> bool {
        self.visible().any(|row| is_finished(&row.state))
    }

    /// Running transfers and their combined speed, for the queue header.
    pub fn activity(&self) -> (usize, u64) {
        self.rows
            .iter()
            .filter(|row| row.state == TransferState::Running)
            .fold((0, 0), |(count, speed), row| {
                (count + 1, speed + row.bytes_per_sec)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(id: TransferId, state: TransferState, done: u64) -> TransferProgress {
        TransferProgress {
            id,
            state,
            files_total: 1,
            files_done: 0,
            bytes_total: 200,
            bytes_done: done,
            bytes_per_sec: 50,
            active_files: vec![],
            skipped: vec![],
            skipped_total: 0,
        }
    }

    #[test]
    fn events_update_rows_in_start_order() {
        let (a, b) = (TransferId::new(), TransferId::new());
        let mut book = TransferBook::default();
        book.apply(progress(a, TransferState::Queued, 0));
        book.apply(progress(b, TransferState::Running, 10));
        book.apply(progress(a, TransferState::Running, 100));
        let rows: Vec<_> = book.visible().collect();
        assert_eq!((rows[0].id, rows[0].bytes_done), (a, 100));
        assert_eq!(book.activity(), (2, 100));
        assert_eq!(ratio(rows[0]), 0.5);
    }

    #[test]
    fn clearing_hides_only_finished_transfers() {
        let (a, b) = (TransferId::new(), TransferId::new());
        let mut book = TransferBook::default();
        book.reset(vec![
            progress(a, TransferState::Done, 200),
            progress(b, TransferState::Paused, 20),
        ]);
        assert!(book.has_finished());
        book.clear_finished();
        let ids: Vec<_> = book.visible().map(|row| row.id).collect();
        assert_eq!(ids, [b]);
        assert!(!book.has_finished());
    }

    #[test]
    fn empty_and_done_transfers_have_sane_ratios() {
        let id = TransferId::new();
        let mut empty = progress(id, TransferState::Running, 0);
        empty.bytes_total = 0;
        assert_eq!(ratio(&empty), 0.0);
        empty.state = TransferState::Done;
        assert_eq!(ratio(&empty), 1.0);
    }
}
