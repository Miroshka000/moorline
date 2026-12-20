use super::lines::{decode, line_cut, trim_open_line, written_lines};
use crate::output::redact_piece;
use moorline_api::agent::{DEFAULT_RESULT_BYTES, JOB_OUTPUT_KEPT_BYTES};
use std::collections::VecDeque;

/// Bytes kept from the start of a stream: the head an `exec` result shows.
const HEAD_BYTES: usize = DEFAULT_RESULT_BYTES;
/// Bytes before a chunk the redaction looks at (keys are a few KiB, a line rarely longer).
const BEFORE_CONTEXT: usize = 64 * 1024;
/// Bytes after a chunk the redaction looks at (a token or value the chunk's end cuts).
const AFTER_CONTEXT: usize = 16 * 1024;

/// One output stream of a job: its first [`HEAD_BYTES`] and its last
/// [`JOB_OUTPUT_KEPT_BYTES`]. Positions count bytes from the start of the stream, so a cursor
/// stays valid while the stream grows; what fell out between head and tail is reported missed.
/// Both sides of that gap end on whole lines: the rest of a line whose start fell out (a value
/// without its name) is never shown.
#[derive(Debug, Default)]
pub struct StreamBuffer {
    head: Vec<u8>,
    tail: VecDeque<u8>,
    total: u64,
}

/// A piece of a stream read from a cursor, with the kept text around it for the redaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    text: String,
    before: String,
    after: String,
    /// Where the next read starts.
    pub next: u64,
    /// Part of what was asked for is no longer kept.
    pub missed: bool,
}

impl Chunk {
    /// The piece as the model may see it: secrets hidden, also those its edges cut.
    pub fn redacted(&self) -> String {
        redact_piece(&self.before, &self.text, &self.after)
    }
}

impl StreamBuffer {
    pub fn push(&mut self, mut data: &[u8]) {
        let had_gap = self.dropped();
        self.total += data.len() as u64;
        if self.head.len() < HEAD_BYTES && !had_gap {
            let room = (HEAD_BYTES - self.head.len()).min(data.len());
            self.head.extend_from_slice(&data[..room]);
            data = &data[room..];
        }
        self.tail.extend(data);
        let excess = self.tail.len().saturating_sub(JOB_OUTPUT_KEPT_BYTES);
        if excess > 0 {
            let cut = line_cut(&self.tail, excess);
            self.tail.drain(..cut);
            if !had_gap {
                let keep = written_lines(&self.head);
                self.head.truncate(keep);
            }
        }
    }

    /// Bytes no longer kept.
    pub fn dropped(&self) -> bool {
        self.tail_start() > self.head.len() as u64
    }

    /// At most `budget` bytes from `from` on, cut on a character boundary, with the kept text
    /// around them. While the stream is `open`, a line still being written waits for its end
    /// (the rest of a token may still come).
    pub fn read(&self, from: u64, budget: usize, open: bool) -> Chunk {
        let mut start = from.min(self.total);
        let missed = start >= self.head.len() as u64 && start < self.tail_start();
        if missed {
            start = self.tail_start();
        }
        let mut bytes = self.bytes_from(start, budget);
        if open && start + bytes.len() as u64 == self.total {
            bytes.truncate(trim_open_line(&bytes, budget));
        }
        let (text, used) = decode(&bytes);
        let next = start + used as u64;
        Chunk {
            text,
            before: String::from_utf8_lossy(&self.before(start, BEFORE_CONTEXT)).into_owned(),
            after: String::from_utf8_lossy(&self.bytes_from(next, AFTER_CONTEXT)).into_owned(),
            next,
            missed,
        }
    }

    /// Up to `len` kept bytes from `start` on, without crossing the gap.
    fn bytes_from(&self, start: u64, len: usize) -> Vec<u8> {
        let head_end = self.head.len() as u64;
        let tail_start = self.tail_start();
        if start < head_end {
            let from = usize::try_from(start).unwrap_or(usize::MAX);
            let end = from.saturating_add(len).min(self.head.len());
            let mut bytes = self.head[from..end].to_vec();
            if end == self.head.len() && tail_start == head_end {
                bytes.extend(self.tail.iter().take(len - bytes.len()));
            }
            return bytes;
        }
        let offset = usize::try_from(start.saturating_sub(tail_start)).unwrap_or(usize::MAX);
        self.tail.iter().skip(offset).take(len).copied().collect()
    }

    /// Up to `len` kept bytes that end at `pos` (none right after the gap).
    fn before(&self, pos: u64, len: usize) -> Vec<u8> {
        let head_end = self.head.len() as u64;
        let tail_start = self.tail_start();
        if pos <= head_end {
            let end = usize::try_from(pos).unwrap_or(usize::MAX);
            return self.head[end.saturating_sub(len)..end].to_vec();
        }
        if pos <= tail_start {
            return Vec::new();
        }
        let end = usize::try_from(pos - tail_start)
            .unwrap_or(usize::MAX)
            .min(self.tail.len());
        let start = end.saturating_sub(len);
        let mut bytes: Vec<u8> = self.tail.range(start..end).copied().collect();
        if start == 0 && tail_start == head_end {
            // Nothing fell out: the head goes on right before the tail.
            let from = self.head.len().saturating_sub(len - bytes.len());
            bytes.splice(0..0, self.head[from..].iter().copied());
        }
        bytes
    }

    /// Everything kept, head and tail joined by a `…` line when bytes fell out between them.
    pub fn kept_text(&self) -> String {
        let tail: Vec<u8> = self.tail.iter().copied().collect();
        if self.dropped() {
            format!(
                "{}\n…\n{}",
                String::from_utf8_lossy(&self.head),
                String::from_utf8_lossy(&tail)
            )
        } else {
            let mut all = self.head.clone();
            all.extend(tail);
            String::from_utf8_lossy(&all).into_owned()
        }
    }

    fn tail_start(&self) -> u64 {
        self.total - self.tail.len() as u64
    }
}
