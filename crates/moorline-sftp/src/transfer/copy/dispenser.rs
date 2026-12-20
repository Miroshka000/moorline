//! Hands out the chunks of a range in offset order to whichever reader asks first.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) struct Dispenser {
    next: AtomicU64,
    end: u64,
    chunk: u32,
}

impl Dispenser {
    pub(super) fn new(range: Range<u64>, chunk: u32) -> Self {
        Self {
            next: AtomicU64::new(range.start),
            end: range.end,
            chunk: chunk.max(1),
        }
    }

    pub(super) fn chunk(&self) -> u32 {
        self.chunk
    }

    /// The next `(offset, len)`, `None` once the range is handed out.
    pub(super) fn next(&self) -> Option<(u64, u32)> {
        let offset = self
            .next
            .fetch_add(u64::from(self.chunk), Ordering::Relaxed);
        if offset >= self.end {
            return None;
        }
        let len = (self.end - offset).min(u64::from(self.chunk)) as u32;
        Some((offset, len))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_cover_the_range_once_in_order() {
        let dispenser = Dispenser::new(10..35, 10);
        let chunks: Vec<_> = std::iter::from_fn(|| dispenser.next()).collect();
        assert_eq!(chunks, [(10, 10), (20, 10), (30, 5)]);
        assert_eq!(dispenser.next(), None);
        assert_eq!(Dispenser::new(5..5, 10).next(), None);
    }
}
