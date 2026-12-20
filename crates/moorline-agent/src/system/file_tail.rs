//! The tail of a remote log file over SFTP: read backwards from the end in chunks, grep and
//! `since` applied here, so a big log is never read whole and no shell is involved.

use crate::output::{MAX_LOG_SCAN_LINES, last_lines, redacted};
use chrono::{DateTime, NaiveDateTime, Utc};
use moorline_api::agent::{DEFAULT_RESULT_BYTES, TextResult};
use moorline_api::sftp::{FileKind, RemoteFs};
use moorline_api::{KError, KResult};

/// Bytes read per request, from the end backwards.
const CHUNK: u64 = 256 * 1024;
/// Most of a log read for one call.
const MAX_SCAN_BYTES: u64 = 32 * 1024 * 1024;
/// A line longer than this is cut: only its end is kept.
const MAX_LINE_BYTES: usize = 1024 * 1024;

/// What to keep from a log.
pub struct TailQuery<'a> {
    pub count: u32,
    pub grep: Option<&'a str>,
    /// Lines with a leading timestamp older than this are left out, and end the scan: logs are
    /// written in time order.
    pub since: Option<DateTime<Utc>>,
}

pub async fn tail_file(
    fs: &dyn RemoteFs,
    path: &str,
    query: &TailQuery<'_>,
) -> KResult<TextResult> {
    let mut lines = BackwardLines::open(fs, path).await?;
    let wanted = query.count.min(MAX_LOG_SCAN_LINES) as usize;
    let mut found: Vec<String> = Vec::new();
    while found.len() < wanted {
        let Some(line) = lines.next().await? else {
            break;
        };
        if query.since.is_some_and(|since| older(&line, since)) {
            lines.stop();
            break;
        }
        if query.grep.is_none_or(|g| line.contains(g)) {
            found.push(line);
        }
    }
    found.reverse();
    let (text, dropped) = last_lines(&found, wanted, DEFAULT_RESULT_BYTES);
    Ok(TextResult {
        text,
        truncated: dropped || lines.more_left(),
    })
}

/// The lines of a remote file, newest first.
struct BackwardLines<'a> {
    fs: &'a dyn RemoteFs,
    path: &'a str,
    size: u64,
    /// Bytes before this are not read yet.
    end: u64,
    /// The start of a line whose beginning lies in the unread part.
    pending: Vec<u8>,
    /// Complete lines of the chunks read, oldest first, redacted.
    ready: Vec<String>,
}

impl<'a> BackwardLines<'a> {
    async fn open(fs: &'a dyn RemoteFs, path: &'a str) -> KResult<Self> {
        let entry = fs.stat(path).await?;
        if entry.kind == FileKind::Dir {
            return Err(KError::Invalid(format!(
                "{path} is a folder, not a log file"
            )));
        }
        Ok(Self {
            fs,
            path,
            size: entry.size,
            end: entry.size,
            pending: Vec::new(),
            ready: Vec::new(),
        })
    }

    async fn next(&mut self) -> KResult<Option<String>> {
        loop {
            if let Some(line) = self.ready.pop() {
                return Ok(Some(line));
            }
            if self.end == 0 || self.size - self.end >= MAX_SCAN_BYTES {
                return Ok(None);
            }
            self.read_chunk().await?;
        }
    }

    async fn read_chunk(&mut self) -> KResult<()> {
        let start = self.end.saturating_sub(CHUNK);
        let mut data = self
            .fs
            .read_range(self.path, start, self.end - start)
            .await?
            .to_vec();
        if data.is_empty() {
            // The file shrank since `stat`.
            self.end = 0;
            return Ok(());
        }
        data.append(&mut self.pending);
        let ends_file = self.end == self.size;
        self.end = start;
        let mut pieces: Vec<&[u8]> = data.split(|&b| b == b'\n').collect();
        if ends_file && pieces.last().is_some_and(|p| p.is_empty()) {
            pieces.pop();
        }
        if start > 0 && !pieces.is_empty() {
            let first = pieces.remove(0);
            if first.len() > MAX_LINE_BYTES {
                pieces.insert(0, &first[first.len() - MAX_LINE_BYTES..]);
            } else {
                self.pending = first.to_vec();
            }
        }
        // Whole lines are redacted together: a key spread over lines (and cut by a chunk at
        // a line, which the key rules see as an open or a closed half) never shows a line.
        self.ready = if pieces.is_empty() {
            Vec::new()
        } else {
            let whole = String::from_utf8_lossy(&pieces.join(&b'\n')).into_owned();
            redacted(&whole).split('\n').map(str::to_owned).collect()
        };
        Ok(())
    }

    /// Lines older than what was read are not wanted.
    fn stop(&mut self) {
        self.end = 0;
        self.pending.clear();
        self.ready.clear();
    }

    /// The file holds lines that were not read.
    fn more_left(&self) -> bool {
        self.end > 0 || !self.ready.is_empty() || !self.pending.is_empty()
    }
}

/// The line starts with a timestamp (`2026-12-20T10:00:01Z`, `2026-12-20 10:00:01`) before
/// `since`. Lines without one are kept.
fn older(line: &str, since: DateTime<Utc>) -> bool {
    let mut words = line.split_whitespace();
    let Some(first) = words.next() else {
        return false;
    };
    let stamp = DateTime::parse_from_rfc3339(first)
        .map(|t| t.with_timezone(&Utc))
        .ok()
        .or_else(|| {
            let both = format!("{first} {}", words.next()?);
            NaiveDateTime::parse_from_str(&both, "%Y-%m-%d %H:%M:%S")
                .ok()
                .map(|t| t.and_utc())
        });
    stamp.is_some_and(|stamp| stamp < since)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leading_timestamps_are_read() {
        let since = DateTime::parse_from_rfc3339("2026-12-20T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert!(older("2026-12-20T09:59:59Z INFO x", since));
        assert!(!older("2026-12-20T10:00:01Z INFO x", since));
        assert!(older("2026-12-20 09:00:00 x", since));
        assert!(!older("no stamp here", since));
    }
}
