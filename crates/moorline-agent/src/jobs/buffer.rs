use crate::output::inside_private_key;
use moorline_api::agent::{DEFAULT_RESULT_BYTES, JOB_OUTPUT_KEPT_BYTES};
use std::collections::VecDeque;

/// Bytes kept from the start of a stream: the head an `exec` result shows.
const HEAD_BYTES: usize = DEFAULT_RESULT_BYTES;
/// Bytes before a chunk searched for an open private key (keys are a few KiB).
const KEY_CONTEXT_BYTES: usize = 64 * 1024;

/// One output stream of a job: its first [`HEAD_BYTES`] and its last
/// [`JOB_OUTPUT_KEPT_BYTES`]. Positions count bytes from the start of the stream, so a cursor
/// stays valid while the stream grows; what fell out between head and tail is reported missed.
#[derive(Debug, Default)]
pub struct StreamBuffer {
    head: Vec<u8>,
    tail: VecDeque<u8>,
    total: u64,
}

/// A piece of a stream read from a cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub text: String,
    /// Where the next read starts.
    pub next: u64,
    /// Part of what was asked for is no longer kept.
    pub missed: bool,
    /// The chunk starts inside a private key: its first lines carry no marker.
    pub inside_key: bool,
}

impl StreamBuffer {
    pub fn push(&mut self, mut data: &[u8]) {
        self.total += data.len() as u64;
        if self.head.len() < HEAD_BYTES {
            let room = (HEAD_BYTES - self.head.len()).min(data.len());
            self.head.extend_from_slice(&data[..room]);
            data = &data[room..];
        }
        self.tail.extend(data);
        let excess = self.tail.len().saturating_sub(JOB_OUTPUT_KEPT_BYTES);
        self.tail.drain(..excess);
    }

    /// Bytes no longer kept.
    pub fn dropped(&self) -> bool {
        self.tail_start() > self.head.len() as u64
    }

    /// At most `budget` bytes from `from` on, cut on a character boundary.
    pub fn read(&self, from: u64, budget: usize) -> Chunk {
        let head_end = self.head.len() as u64;
        let tail_start = self.tail_start();
        let mut start = from.min(self.total);
        let missed = start >= head_end && start < tail_start;
        if missed {
            start = tail_start;
        }
        let bytes: Vec<u8> = if start < head_end {
            let end = (start as usize + budget).min(self.head.len());
            let mut bytes = self.head[start as usize..end].to_vec();
            if end == self.head.len() && tail_start == head_end {
                bytes.extend(self.tail.iter().take(budget - bytes.len()));
            }
            bytes
        } else {
            let offset = usize::try_from(start - tail_start).unwrap_or(usize::MAX);
            self.tail
                .iter()
                .skip(offset)
                .take(budget)
                .copied()
                .collect()
        };
        let (text, used) = decode(&bytes);
        let before = self.before(start, KEY_CONTEXT_BYTES);
        Chunk {
            text,
            next: start + used as u64,
            missed,
            inside_key: inside_private_key(&String::from_utf8_lossy(&before)),
        }
    }

    /// Up to `len` kept bytes that end at `pos` (none right after bytes fell out).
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

/// Text of `bytes` and how many were used: a character cut at the end is left for the next read.
fn decode(bytes: &[u8]) -> (String, usize) {
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_owned(), bytes.len()),
        Err(error) if error.error_len().is_none() && error.valid_up_to() > 0 => {
            let used = error.valid_up_to();
            (String::from_utf8_lossy(&bytes[..used]).into_owned(), used)
        }
        Err(_) => (String::from_utf8_lossy(bytes).into_owned(), bytes.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_continue_from_the_cursor() {
        let mut buffer = StreamBuffer::default();
        buffer.push(b"hello ");
        buffer.push(b"world");
        let first = buffer.read(0, 6);
        assert_eq!(
            (first.text.as_str(), first.next, first.missed),
            ("hello ", 6, false)
        );
        let rest = buffer.read(first.next, 100);
        assert_eq!((rest.text.as_str(), rest.next), ("world", 11));
        assert_eq!(buffer.read(11, 100).text, "");
        assert_eq!(buffer.read(500, 100).next, 11);
    }

    #[test]
    fn a_long_stream_keeps_head_and_tail_and_reports_the_gap() {
        let mut buffer = StreamBuffer::default();
        let chunk = vec![b'x'; 64 * 1024];
        for _ in 0..40 {
            buffer.push(&chunk);
        }
        buffer.push(b"END");
        assert!(buffer.dropped());
        let head = buffer.read(0, HEAD_BYTES * 2);
        assert_eq!(head.next, HEAD_BYTES as u64, "the head ends at the gap");
        let after_gap = buffer.read(head.next, 16);
        assert!(after_gap.missed);
        let total = 40 * 64 * 1024 + 3;
        let last = buffer.read(total - 3, 16);
        assert_eq!((last.text.as_str(), last.missed), ("END", false));
        assert!(buffer.kept_text().contains("\n…\n"));
    }

    #[test]
    fn a_chunk_from_inside_a_key_says_so() {
        let mut buffer = StreamBuffer::default();
        buffer.push(b"log\n-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaA==\n");
        let at = buffer.total;
        buffer.push(b"QUJD\n-----END OPENSSH PRIVATE KEY-----\nafter\n");
        assert!(buffer.read(at, 16).inside_key);
        assert!(!buffer.read(0, 16).inside_key);
        assert!(!buffer.read(buffer.total, 16).inside_key);
    }

    #[test]
    fn a_character_cut_by_the_budget_waits_for_the_next_read() {
        let mut buffer = StreamBuffer::default();
        buffer.push("aж".as_bytes());
        let first = buffer.read(0, 2);
        assert_eq!((first.text.as_str(), first.next), ("a", 1));
        assert_eq!(buffer.read(first.next, 2).text, "ж");
    }
}
