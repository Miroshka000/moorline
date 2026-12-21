//! The queue's lines of text: state, sizes and what a transfer left out.

use super::queue_model::ratio;
use crate::common::format;
use moorline_api::sftp::{TransferProgress, TransferState};
use rust_i18n::t;

/// `40 MB / 200 MB · 12 MB/s · 3 of 10 files` while running, size and files otherwise.
pub(super) fn detail_text(progress: &TransferProgress) -> String {
    let files = t!(
        "transfers.files",
        done = progress.files_done,
        total = progress.files_total
    );
    match progress.state {
        TransferState::Running => format!(
            "{} / {} · {} · {files}",
            format::bytes(progress.bytes_done),
            format::bytes(progress.bytes_total),
            format::speed(progress.bytes_per_sec),
        ),
        _ => format!("{} · {files}", format::bytes(progress.bytes_total)),
    }
}

pub(super) fn state_text(progress: &TransferProgress) -> String {
    match &progress.state {
        TransferState::Queued => t!("transfers.queued").into_owned(),
        TransferState::Running => format!("{:.0}%", ratio(progress) * 100.0),
        TransferState::Paused => t!("transfers.paused").into_owned(),
        TransferState::Done => t!("transfers.done").into_owned(),
        TransferState::Failed { error } => t!("transfers.failed", error = error).into_owned(),
        TransferState::Cancelled => t!("transfers.cancelled").into_owned(),
    }
}

/// `Skipped 2: /srv/link, /srv/fifo` (with "and 40 more" past the names the engine sent);
/// `None` when nothing was left out.
pub(super) fn skipped_text(progress: &TransferProgress) -> Option<String> {
    let total = progress.skipped_total.max(progress.skipped.len() as u64);
    if total == 0 {
        return None;
    }
    let names = progress.skipped.join(", ");
    let more = total - progress.skipped.len() as u64;
    let text = if more == 0 {
        t!("transfers.skipped", count = total, names = names)
    } else {
        t!(
            "transfers.skipped_more",
            count = total,
            names = names,
            more = more
        )
    };
    Some(text.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ids::TransferId;

    fn done_with_skipped(skipped: &[&str], skipped_total: u64) -> TransferProgress {
        TransferProgress {
            id: TransferId::new(),
            state: TransferState::Done,
            files_total: 3,
            files_done: 3,
            bytes_total: 10,
            bytes_done: 10,
            bytes_per_sec: 0,
            active_files: vec![],
            skipped: skipped.iter().map(|name| (*name).to_owned()).collect(),
            skipped_total,
        }
    }

    #[test]
    fn skipped_files_are_named_and_counted() {
        rust_i18n::set_locale("en");
        assert_eq!(skipped_text(&done_with_skipped(&[], 0)), None);
        let text = skipped_text(&done_with_skipped(&["/srv/out-link", "/srv/fifo"], 2)).unwrap();
        assert!(
            text.contains("2") && text.contains("/srv/out-link, /srv/fifo"),
            "{text}"
        );
        let text = skipped_text(&done_with_skipped(&["/srv/a"], 41)).unwrap();
        assert!(text.contains("41") && text.contains("40"), "{text}");
    }
}
