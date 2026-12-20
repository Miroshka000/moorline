use super::{last_lines, redacted};
use moorline_api::agent::{DEFAULT_RESULT_BYTES, TextResult};

/// Lines read for a `grep`, so the last matches are found even when they are not in the tail.
pub const DEFAULT_LOG_SCAN_LINES: u32 = 10_000;

/// The last `count` lines of `text` that contain `grep` (a plain substring), redacted, within
/// the result budget. `truncated` when lines were left out, also by the reader (`cut_before`).
pub fn grep_tail(text: &str, count: u32, grep: Option<&str>, cut_before: bool) -> TextResult {
    let matching: Vec<String> = text
        .lines()
        .filter(|line| grep.is_none_or(|g| line.contains(g)))
        .map(redacted)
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
}
