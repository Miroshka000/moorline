//! Where a stream may be cut without showing half a line: the redaction needs the start of a
//! line to see a value's name, and the end of a token to recognise it.

use std::collections::VecDeque;

/// Bytes next to a gap dropped with a line too long to drop whole: secrets are shorter.
pub const GAP_GUARD: usize = 4 * 1024;

/// How many bytes to drop from the front of `tail` to drop at least `excess`: up to the end of
/// the line that `excess` cuts, or [`GAP_GUARD`] more when that line goes on longer.
pub fn line_cut(tail: &VecDeque<u8>, excess: usize) -> usize {
    let from = excess.saturating_sub(1);
    let to = from.saturating_add(GAP_GUARD).min(tail.len());
    tail.range(from..to)
        .position(|&b| b == b'\n')
        .map_or(to, |at| from + at + 1)
}

/// The length of `head` without a last line that the gap after it cuts, or without its last
/// [`GAP_GUARD`] bytes when that line is longer.
pub fn written_lines(head: &[u8]) -> usize {
    let line_start = head
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |at| at + 1);
    if head.len() - line_start <= GAP_GUARD {
        line_start
    } else {
        head.len() - GAP_GUARD
    }
}

/// How much of `bytes`, read up to the live end of a stream, is finished lines: up to its last
/// line break. A piece without one waits unless it fills the whole `budget`.
pub fn trim_open_line(bytes: &[u8], budget: usize) -> usize {
    match bytes.iter().rposition(|&b| b == b'\n' || b == b'\r') {
        Some(at) => at + 1,
        None if bytes.len() >= budget => bytes.len(),
        None => 0,
    }
}

/// Text of `bytes` and how many were used: a character cut at the end is left for the next read.
pub fn decode(bytes: &[u8]) -> (String, usize) {
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_owned(), bytes.len()),
        Err(error) if error.error_len().is_none() && error.valid_up_to() > 0 => {
            let used = error.valid_up_to();
            (String::from_utf8_lossy(&bytes[..used]).into_owned(), used)
        }
        Err(_) => (String::from_utf8_lossy(bytes).into_owned(), bytes.len()),
    }
}
