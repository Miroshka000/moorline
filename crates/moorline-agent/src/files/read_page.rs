//! `fs_read` paging: by lines, within the result budget, over `read_range` so a file is never
//! read whole. The cursor (`<byte>:<line>`) continues where a page ended; any cursor is safe,
//! because a page is redacted together with the bytes around it.

use super::page_text::page_text;
use moorline_api::agent::{DEFAULT_RESULT_BYTES, FsReadReq, FsReadResult, MAX_FS_WRITE_BYTES};
use moorline_api::sftp::{FileKind, RemoteFs};
use moorline_api::{KError, KResult};
use sha2::{Digest, Sha256};

/// Bytes asked for per `read_range` while paging.
const READ_CHUNK: u64 = 64 * 1024;
/// Bytes scanned per request while looking for `offset_line`.
const SCAN_CHUNK: u64 = 256 * 1024;
/// Farthest `offset_line` is looked for from the start of a file.
const MAX_LINE_SCAN_BYTES: u64 = 256 * 1024 * 1024;
/// Bytes before a page the redaction looks at (a key is a few KiB, a line rarely longer).
const BEFORE_CONTEXT: u64 = 64 * 1024;
/// Bytes after a page the redaction looks at (a token or value the page's end cuts).
const AFTER_CONTEXT: u64 = 16 * 1024;

pub async fn read_page(fs: &dyn RemoteFs, path: &str, req: &FsReadReq) -> KResult<FsReadResult> {
    let entry = fs.stat(path).await?;
    if entry.kind == FileKind::Dir {
        return Err(KError::Invalid(format!("{path} is a folder: use fs_list")));
    }
    let size = entry.size;
    let (start, first_line) = match req.cursor.as_deref() {
        Some(cursor) => parse_cursor(cursor)?,
        None => (
            line_start(fs, path, req.offset_line, size).await?,
            req.offset_line,
        ),
    };
    let start = start.min(size);
    let max_lines = req.max_lines.max(1) as usize;
    let data = read_ahead(fs, path, start, size, max_lines).await?;
    let (used, lines) = page_bytes(&data, max_lines);
    let end = start + used as u64;
    let before = read_before(fs, path, start).await?;
    let after = read_after(fs, path, end, &data[used..], size).await?;
    let page = &data[..used];
    let text = page_text(&before, page, &after);
    // A hash of a file whose secrets were hidden would let them be guessed offline.
    let whole = start == 0 && end == size && size <= MAX_FS_WRITE_BYTES && !text.hidden;
    Ok(FsReadResult {
        path: path.to_owned(),
        total_size: size,
        offset_line: first_line,
        next_cursor: (end < size).then(|| format!("{end}:{}", first_line + lines)),
        content: text.content,
        is_base64: text.is_base64,
        sha256: whole.then(|| hex::encode(Sha256::digest(page))),
    })
}

/// How many bytes of `data` the page takes and how many whole lines they hold; a character cut
/// by the budget waits for the next page.
fn page_bytes(data: &[u8], max_lines: usize) -> (usize, u64) {
    let (mut used, lines) = page_end(data, max_lines, DEFAULT_RESULT_BYTES);
    if let Err(error) = std::str::from_utf8(&data[..used])
        && error.error_len().is_none()
        && error.valid_up_to() > 0
    {
        used = error.valid_up_to();
    }
    (used, lines)
}

/// The bytes just before `start`, for the redaction.
async fn read_before(fs: &dyn RemoteFs, path: &str, start: u64) -> KResult<Vec<u8>> {
    let from = start.saturating_sub(BEFORE_CONTEXT);
    if from == start {
        return Ok(Vec::new());
    }
    Ok(fs.read_range(path, from, start - from).await?.to_vec())
}

/// The bytes just after `end`, for the redaction: what was read ahead, topped up from the file.
async fn read_after(
    fs: &dyn RemoteFs,
    path: &str,
    end: u64,
    read: &[u8],
    size: u64,
) -> KResult<Vec<u8>> {
    let wanted = AFTER_CONTEXT.min(size.saturating_sub(end));
    let mut after = read[..read.len().min(wanted as usize)].to_vec();
    let have = after.len() as u64;
    if have < wanted {
        let more = fs.read_range(path, end + have, wanted - have).await?;
        after.extend_from_slice(&more);
    }
    Ok(after)
}

/// Reads from `start` until `max_lines` lines or the budget are in, or the file ends.
async fn read_ahead(
    fs: &dyn RemoteFs,
    path: &str,
    start: u64,
    size: u64,
    max_lines: usize,
) -> KResult<Vec<u8>> {
    let mut data: Vec<u8> = Vec::new();
    let mut pos = start;
    while pos < size
        && data.len() < DEFAULT_RESULT_BYTES
        && data.iter().filter(|&&b| b == b'\n').count() < max_lines
    {
        let chunk = fs.read_range(path, pos, READ_CHUNK.min(size - pos)).await?;
        if chunk.is_empty() {
            break;
        }
        pos += chunk.len() as u64;
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

/// How many bytes of `data` the page takes and how many whole lines they hold: at most
/// `max_lines` lines within `budget` bytes; a first line longer than the budget is cut.
fn page_end(data: &[u8], max_lines: usize, budget: usize) -> (usize, u64) {
    let mut end = 0;
    let mut lines = 0;
    while end < data.len() && lines < max_lines {
        let line_end = data[end..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(data.len(), |i| end + i + 1);
        if line_end > budget {
            if lines == 0 {
                return (budget.min(data.len()), 0);
            }
            break;
        }
        end = line_end;
        if data[end - 1] == b'\n' {
            lines += 1;
        }
    }
    (end, lines as u64)
}

/// Byte offset of line `line` (counted from 0), or the end of the file.
async fn line_start(fs: &dyn RemoteFs, path: &str, line: u64, size: u64) -> KResult<u64> {
    if line == 0 {
        return Ok(0);
    }
    let mut found = 0;
    let mut pos = 0;
    while pos < size {
        if pos >= MAX_LINE_SCAN_BYTES {
            return Err(KError::Invalid(format!(
                "line {line} is too far into the file: page there with next_cursor"
            )));
        }
        let chunk = fs.read_range(path, pos, SCAN_CHUNK.min(size - pos)).await?;
        if chunk.is_empty() {
            break;
        }
        for (index, _) in chunk.iter().enumerate().filter(|(_, b)| **b == b'\n') {
            found += 1;
            if found == line {
                return Ok(pos + index as u64 + 1);
            }
        }
        pos += chunk.len() as u64;
    }
    Ok(size)
}

fn parse_cursor(cursor: &str) -> KResult<(u64, u64)> {
    let parsed = cursor
        .split_once(':')
        .and_then(|(byte, line)| Some((byte.parse().ok()?, line.parse().ok()?)));
    parsed.ok_or_else(|| KError::Invalid(format!("cursor `{cursor}` is not a next_cursor")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_end_on_lines_within_the_budget() {
        assert_eq!(page_end(b"a\nb\nc\n", 2, 100), (4, 2));
        assert_eq!(page_end(b"a\nb\nc", 10, 100), (5, 2));
        assert_eq!(page_end(b"aaaa\nbbbb\n", 10, 7), (5, 1));
        assert_eq!(page_end(b"aaaaaaaaaa\n", 10, 4), (4, 0));
    }

    #[test]
    fn cursors_round_trip_and_junk_is_refused() {
        assert_eq!(parse_cursor("120:7").unwrap(), (120, 7));
        assert!(parse_cursor("7").is_err());
        assert!(parse_cursor("a:b").is_err());
    }
}
