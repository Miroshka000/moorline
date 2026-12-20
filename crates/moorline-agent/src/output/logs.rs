use super::{last_lines, redact};
use moorline_api::agent::{DEFAULT_RESULT_BYTES, TextResult};

/// Lines read for a `grep`, so the last matches are found even when they are not in the tail.
pub const DEFAULT_LOG_SCAN_LINES: u32 = 10_000;
/// Most lines a log call reads: the answer holds far fewer within its budget anyway, and a
/// reader that caps its output keeps the oldest lines, not the newest.
pub const MAX_LOG_SCAN_LINES: u32 = 10_000;

/// Lines to read for the last `lines` lines (with `grep`, of the matching ones).
pub fn scan_lines(lines: u32, grep: bool) -> u32 {
    if grep {
        DEFAULT_LOG_SCAN_LINES
    } else {
        lines.min(MAX_LOG_SCAN_LINES)
    }
}

/// The last `count` lines of `text` that contain `grep` (a plain substring), within the result
/// budget. The whole text is redacted first, so a key spread over many lines never shows, not
/// even a line `grep` picks from its middle. `truncated` when lines were left out, also by the
/// reader (`cut_before`).
pub fn grep_tail(text: &str, count: u32, grep: Option<&str>, cut_before: bool) -> TextResult {
    let text = redact(text);
    let matching: Vec<String> = text
        .lines()
        .filter(|line| grep.is_none_or(|g| line.contains(g)))
        .map(str::to_owned)
        .collect();
    let (text, dropped) = last_lines(&matching, count as usize, DEFAULT_RESULT_BYTES);
    TextResult {
        text,
        truncated: dropped || cut_before,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grep_then_tail_then_redact() {
        let log = "tick 1\nerror token=abc\ntick 2\nerror again\ntick 3\n";
        let errors = grep_tail(log, 5, Some("error"), false);
        assert_eq!(errors.text, "error token=«redacted»\nerror again");
        assert!(!errors.truncated);
        let tail = grep_tail(log, 2, None, false);
        assert_eq!(
            (tail.text.as_str(), tail.truncated),
            ("error again\ntick 3", true)
        );
    }

    #[test]
    fn a_key_in_the_log_never_shows_line_by_line() {
        let log = "start\n-----BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEA\nb3Blbg==\n\
                   -----END RSA PRIVATE KEY-----\nend\n";
        let picked = grep_tail(log, 5, Some("MII"), false);
        assert_eq!(picked.text, "");
        let all = grep_tail(log, 10, None, false);
        assert_eq!(all.text, "start\n«redacted»\nend");
    }

    #[test]
    fn scans_are_bounded() {
        assert_eq!(scan_lines(200, false), 200);
        assert_eq!(scan_lines(u32::MAX, false), MAX_LOG_SCAN_LINES);
        assert_eq!(scan_lines(5, true), DEFAULT_LOG_SCAN_LINES);
    }
}
