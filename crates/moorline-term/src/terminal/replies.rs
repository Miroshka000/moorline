//! What wezterm writes back to the remote: replies to queries (DA, DSR, DECRQM, …) and encoded
//! input.
//!
//! wezterm hands its writer to a thread of its own, so a reply lands in our buffer some time
//! after the call that caused it, while `advance` and the `encode_*` methods must return it.
//! Every such call therefore ends with a fence: a unique marker pushed through the same writer
//! (as a paste, the only way in from outside). What arrives before the marker belongs to the call.

use crate::sync::lock;
use moorline_api::term::Outbound;
use std::cell::Cell;
use std::io::Write;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use wezterm_term::Terminal;

const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";
/// Brackets of a fence marker: Unicode noncharacters, which no terminal reply contains.
const MARKER_OPEN: char = '\u{FDD0}';
const MARKER_CLOSE: &str = "\u{FDD1}";
/// How long a call waits for wezterm's writer thread to deliver its fence.
const FENCE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Buffer {
    bytes: Mutex<Vec<u8>>,
    arrived: Condvar,
}

/// The writer wezterm gets: appends to the shared buffer and wakes a waiting fence.
pub(super) struct ReplyWriter(Arc<Buffer>);

impl Write for ReplyWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        lock(&self.0.bytes).extend_from_slice(buf);
        self.0.arrived.notify_all();
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Collects what the terminal writes into the paired [`ReplyWriter`].
pub(super) struct Replies {
    buffer: Arc<Buffer>,
    /// Start of every marker of this terminal: `MARKER_OPEN`, a random tag, `:`.
    prefix: String,
    next_fence: Cell<u64>,
}

impl Replies {
    pub(super) fn new() -> (Self, ReplyWriter) {
        let buffer = Arc::new(Buffer::default());
        let tag = uuid::Uuid::new_v4().simple();
        let replies = Self {
            buffer: Arc::clone(&buffer),
            prefix: format!("{MARKER_OPEN}moorline-fence-{tag}:"),
            next_fence: Cell::new(0),
        };
        (replies, ReplyWriter(buffer))
    }

    /// Everything `term` has written so far, once its writer thread has delivered it.
    pub(super) fn collect(&self, term: &mut Terminal) -> Outbound {
        let fence = self.next_fence.get();
        self.next_fence.set(fence.wrapping_add(1));
        let marker = format!("{}{fence}{MARKER_CLOSE}", self.prefix);
        let bracketed = term.bracketed_paste_enabled();
        if let Err(error) = term.send_paste(&marker) {
            tracing::warn!(%error, "terminal reply writer is gone");
            return self.take_ready();
        }
        self.wait_for(marker.as_bytes(), bracketed)
    }

    /// What has arrived so far, without waiting.
    pub(super) fn take_ready(&self) -> Outbound {
        let mut reply = std::mem::take(&mut *lock(&self.buffer.bytes));
        self.strip_stale(&mut reply);
        reply
    }

    fn wait_for(&self, marker: &[u8], bracketed: bool) -> Outbound {
        let deadline = Instant::now() + FENCE_TIMEOUT;
        let mut bytes = lock(&self.buffer.bytes);
        let mut scanned = 0;
        loop {
            if let Some(reply) = self.split_at(&mut bytes, marker, bracketed, &mut scanned) {
                return reply;
            }
            let now = Instant::now();
            if now >= deadline {
                tracing::warn!("terminal reply fence timed out");
                let mut reply = std::mem::take(&mut *bytes);
                self.strip_stale(&mut reply);
                return reply;
            }
            bytes = match self.buffer.arrived.wait_timeout(bytes, deadline - now) {
                Ok((guard, _)) => guard,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
    }

    /// Once `marker` (and the paste bracket around it) has arrived: removes everything up to it
    /// from `bytes` and returns what came before. `scanned` skips what earlier calls checked.
    fn split_at(
        &self,
        bytes: &mut Vec<u8>,
        marker: &[u8],
        bracketed: bool,
        scanned: &mut usize,
    ) -> Option<Outbound> {
        let Some(at) = find(&bytes[*scanned..], marker).map(|at| at + *scanned) else {
            *scanned = bytes.len().saturating_sub(marker.len());
            return None;
        };
        let (head, tail) = if bracketed {
            let head = at.saturating_sub(PASTE_START.len());
            (head, at + marker.len() + PASTE_END.len())
        } else {
            (at, at + marker.len())
        };
        if bytes.len() < tail {
            *scanned = at;
            return None;
        }
        let mut reply: Vec<u8> = bytes.drain(..tail).take(head).collect();
        self.strip_stale(&mut reply);
        Some(reply)
    }

    /// Drops markers of fences that timed out and arrived late, with their paste brackets.
    fn strip_stale(&self, reply: &mut Vec<u8>) {
        let prefix = self.prefix.as_bytes();
        let close = MARKER_CLOSE.as_bytes();
        while let Some(start) = find(reply, prefix) {
            let Some(length) = find(&reply[start..], close) else {
                break;
            };
            let mut from = start;
            let mut to = start + length + close.len();
            if reply[..from].ends_with(PASTE_START) {
                from -= PASTE_START.len();
            }
            if reply[to..].starts_with(PASTE_END) {
                to += PASTE_END.len();
            }
            reply.drain(from..to);
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_markers_are_stripped_with_their_brackets() {
        let (replies, mut writer) = Replies::new();
        let stale = format!("{}7{MARKER_CLOSE}", replies.prefix);
        let mut late = b"\x1b[0n\x1b[200~".to_vec();
        late.extend_from_slice(stale.as_bytes());
        late.extend_from_slice(b"\x1b[201~\x1b[?62c");
        writer.write_all(&late).unwrap();
        assert_eq!(replies.take_ready(), b"\x1b[0n\x1b[?62c");
        assert!(replies.take_ready().is_empty());
    }
}
