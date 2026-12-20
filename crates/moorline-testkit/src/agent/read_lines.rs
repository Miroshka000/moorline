//! `fs_read` paging: by lines, within the result budget, continued by a byte-offset cursor
//! (`<byte>:<line>`) so a next page never re-reads the file from the start.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use moorline_api::agent::{DEFAULT_RESULT_BYTES, FsReadReq, FsReadResult, MAX_FS_WRITE_BYTES};
use sha2::{Digest, Sha256};

pub(super) fn page(path: &str, data: &[u8], req: &FsReadReq) -> FsReadResult {
    let (start, first_line) = match req.cursor.as_deref().and_then(parse_cursor) {
        Some((byte, line)) => (byte.min(data.len()), line),
        None => (skip_lines(data, req.offset_line), req.offset_line),
    };
    let mut end = start;
    let mut lines = 0u64;
    while end < data.len() && lines < u64::from(req.max_lines) {
        let line_end = data[end..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(data.len(), |i| end + i + 1);
        if line_end - start > DEFAULT_RESULT_BYTES && lines > 0 {
            break;
        }
        // A first line longer than the budget is cut; the next page continues it.
        end = line_end.min(start + DEFAULT_RESULT_BYTES);
        lines += 1;
    }
    let chunk = &data[start..end];
    let (content, is_base64) = match std::str::from_utf8(chunk) {
        Ok(text) => (text.to_owned(), false),
        Err(_) => (STANDARD.encode(chunk), true),
    };
    let whole = start == 0 && end == data.len() && data.len() as u64 <= MAX_FS_WRITE_BYTES;
    FsReadResult {
        path: path.to_owned(),
        total_size: data.len() as u64,
        offset_line: first_line,
        next_cursor: (end < data.len()).then(|| format!("{end}:{}", first_line + lines)),
        content,
        is_base64,
        sha256: whole.then(|| hex::encode(Sha256::digest(data))),
    }
}

fn parse_cursor(cursor: &str) -> Option<(usize, u64)> {
    let (byte, line) = cursor.split_once(':')?;
    Some((byte.parse().ok()?, line.parse().ok()?))
}

/// Byte offset of line `lines` (counted from 0).
fn skip_lines(data: &[u8], lines: u64) -> usize {
    let mut offset = 0;
    for _ in 0..lines {
        match data[offset..].iter().position(|&b| b == b'\n') {
            Some(i) => offset += i + 1,
            None => return data.len(),
        }
    }
    offset
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::shell::RemotePath;

    fn req(offset_line: u64, max_lines: u32, cursor: Option<String>) -> FsReadReq {
        FsReadReq {
            host: "web-1".into(),
            path: RemotePath::new("/var/log/app.log").unwrap(),
            offset_line,
            max_lines,
            cursor,
        }
    }

    #[test]
    fn pages_by_lines_and_continues_from_the_cursor() {
        let data = b"a\nb\nc\nd\n";
        let first = page("/x", data, &req(0, 2, None));
        assert_eq!(first.content, "a\nb\n");
        assert!(first.sha256.is_none());
        let second = page("/x", data, &req(0, 2, first.next_cursor.clone()));
        assert_eq!((second.content.as_str(), second.offset_line), ("c\nd\n", 2));
        assert!(second.next_cursor.is_none());
        let whole = page("/x", data, &req(0, 10, None));
        assert!(whole.sha256.is_some());
        assert_eq!(page("/x", data, &req(3, 10, None)).content, "d\n");
        assert!(page("/x", &[0xff, 0xfe], &req(0, 10, None)).is_base64);
    }
}
