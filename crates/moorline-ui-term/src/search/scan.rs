//! The search itself, off the UI thread: the model's text is read a chunk of rows at a time
//! under its lock, which is handed back between chunks so output and frames go on, and matched
//! outside the lock. A chunk grows or shrinks so that one read stays within [`LOCK_BUDGET`],
//! however fast the model and the build are. Newest lines first; at most [`MAX_MATCHES`] (the
//! newest) are kept. A match across a soft wrap that falls on the border of two chunks is not
//! found.

use super::{AbsMatch, LogicalLine, SearchQuery, Viewport, read_lines};
use crate::shell::SharedModel;
use regex::Regex;
use std::future::poll_fn;
use std::task::Poll;
use std::time::{Duration, Instant};

/// Longest the search holds the model's lock at once: a small part of a frame.
const LOCK_BUDGET: Duration = Duration::from_millis(2);
/// Rows of the first read; later reads adapt between the two bounds below.
const FIRST_CHUNK_LINES: i64 = 16;
const MIN_CHUNK_LINES: i64 = 4;
const MAX_CHUNK_LINES: i64 = 4096;
/// Most matches kept: a search for `e` over 100k lines must stay cheap to draw and step through.
pub(crate) const MAX_MATCHES: usize = 10_000;

/// Every match of `query` in scrollback and screen, oldest first.
pub(crate) async fn scan(model: SharedModel, query: SearchQuery) -> Vec<AbsMatch> {
    let Some(re) = query.compile() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut end = model.read(|model| Viewport::of(model).lines());
    let mut chunk_lines = FIRST_CHUNK_LINES;
    while end > 0 && found.len() < MAX_MATCHES {
        let start = (end - chunk_lines).max(0);
        let (lines, took) = model.read(|model| {
            let started = Instant::now();
            (read_lines(model, start..end), started.elapsed())
        });
        chunk_lines = next_chunk_lines(chunk_lines, took);
        keep_newest(&re, &lines, &mut found);
        end = start;
        yield_now().await;
    }
    found.sort_by_key(|m| m.start);
    found
}

/// Rows for the next read, so that a read takes about [`LOCK_BUDGET`].
fn next_chunk_lines(lines: i64, took: Duration) -> i64 {
    if took > LOCK_BUDGET {
        (lines / 2).max(MIN_CHUNK_LINES)
    } else if took < LOCK_BUDGET / 4 {
        (lines * 2).min(MAX_CHUNK_LINES)
    } else {
        lines
    }
}

/// Adds the matches in `lines`, the newest ones when [`MAX_MATCHES`] would be passed.
fn keep_newest(re: &Regex, lines: &[LogicalLine], found: &mut Vec<AbsMatch>) {
    let mut chunk = Vec::new();
    for line in lines {
        line.find(re, &mut chunk);
    }
    let keep = chunk.len().min(MAX_MATCHES - found.len());
    found.extend(chunk.drain(chunk.len() - keep..));
}

/// Gives the executor a turn between chunks: a search whose task was dropped stops there.
async fn yield_now() {
    let mut yielded = false;
    poll_fn(|cx| {
        if yielded {
            return Poll::Ready(());
        }
        yielded = true;
        cx.waker().wake_by_ref();
        Poll::Pending
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;
    use moorline_api::term::{TermSize, TerminalModel};
    use moorline_testkit::FakeTerminal;

    fn model_with(lines: usize) -> SharedModel {
        let size = TermSize {
            cols: 80,
            rows: 24,
            cell_width_px: 8,
            cell_height_px: 16,
        };
        let mut model = FakeTerminal::blank(size, 100_000);
        let text: String = (0..lines).map(|n| format!("entry {n}\r\n")).collect();
        model.advance(text.as_bytes());
        SharedModel::new(Box::new(model))
    }

    fn query(text: &str) -> SearchQuery {
        SearchQuery {
            text: text.to_owned(),
            regex: false,
            case_sensitive: false,
        }
    }

    #[test]
    fn matches_come_back_in_absolute_lines_across_chunks() {
        let model = model_with(2_000);
        let found = block_on(scan(model.clone(), query("ENTRY 1999")));
        assert_eq!(
            found,
            vec![AbsMatch {
                start: (1999, 0),
                end: (1999, 9)
            }]
        );
        let all = block_on(scan(model, query("entry 1")));
        assert_eq!(all.len(), 1_111, "1, 10-19, 100-199, 1000-1999");
        assert!(all.windows(2).all(|pair| pair[0].start < pair[1].start));
    }

    #[test]
    fn reads_shrink_when_slow_and_grow_when_fast() {
        assert_eq!(next_chunk_lines(256, LOCK_BUDGET * 3), 128);
        assert_eq!(
            next_chunk_lines(MIN_CHUNK_LINES, LOCK_BUDGET * 3),
            MIN_CHUNK_LINES
        );
        assert_eq!(next_chunk_lines(256, LOCK_BUDGET / 8), 512);
        assert_eq!(
            next_chunk_lines(MAX_CHUNK_LINES, Duration::ZERO),
            MAX_CHUNK_LINES
        );
        assert_eq!(next_chunk_lines(256, LOCK_BUDGET / 2), 256);
    }

    #[test]
    fn only_the_newest_matches_are_kept() {
        let model = model_with(MAX_MATCHES + 50);
        let found = block_on(scan(model, query("entry")));
        assert_eq!(found.len(), MAX_MATCHES);
        assert_eq!(found.first().map(|m| m.start), Some((50, 0)));
    }
}
