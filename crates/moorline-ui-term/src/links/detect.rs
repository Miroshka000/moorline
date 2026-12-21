//! Plain `http(s)://` URLs printed as text (without OSC 8).

use super::LineText;
use regex::Regex;
use std::sync::LazyLock;

/// A URL found in the text of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DetectedUrl {
    pub start_col: u16,
    /// Last cell of the URL (inclusive).
    pub end_col: u16,
    pub text: String,
}

/// Anything up to whitespace, quotes and the characters URLs never contain unescaped.
static URL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?i)\bhttps?://[^\s<>"'`{}|\\^\x00-\x1f\x7f]+"#).ok());

/// The URL that covers column `col` of `line`, if any.
pub(crate) fn url_at(line: &LineText, col: u16) -> Option<DetectedUrl> {
    let byte = line.byte_at_col(col)?;
    let regex = URL.as_ref()?;
    regex
        .find_iter(line.text())
        .map(|m| (m.start(), m.start() + trimmed_len(m.as_str())))
        .find(|&(start, end)| start <= byte && byte < end)
        .map(|(start, end)| {
            let (start_col, end_col) = line.cols_of(start, end);
            DetectedUrl {
                start_col,
                end_col,
                text: line.text()[start..end].to_owned(),
            }
        })
}

/// Length of `url` without trailing punctuation that belongs to the sentence around it; a closing
/// bracket stays when the URL opened one (`…/Rust_(language)`).
fn trimmed_len(url: &str) -> usize {
    let mut end = url.len();
    while let Some(last) = url[..end].chars().next_back() {
        let keep = match last {
            '.' | ',' | ';' | ':' | '!' | '?' => false,
            ')' => url[..end].matches('(').count() >= url[..end].matches(')').count(),
            ']' => url[..end].matches('[').count() >= url[..end].matches(']').count(),
            _ => true,
        };
        if keep {
            break;
        }
        end -= last.len_utf8();
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{line, run};

    fn text(s: &str) -> LineText {
        LineText::from_line(&line(vec![run(0, s)]))
    }

    #[test]
    fn finds_the_url_under_the_column() {
        let line = text("see https://example.com/docs. ok");
        let url = url_at(&line, 10).unwrap();
        assert_eq!(url.text, "https://example.com/docs");
        assert_eq!((url.start_col, url.end_col), (4, 27));
        assert_eq!(url_at(&line, 28), None);
        assert_eq!(url_at(&line, 1), None);
    }

    #[test]
    fn brackets_and_punctuation() {
        let line = text("(https://en.wikipedia.org/wiki/Rust_(lang)), http://x.io/a?b=1!");
        assert_eq!(
            url_at(&line, 3).unwrap().text,
            "https://en.wikipedia.org/wiki/Rust_(lang)"
        );
        assert_eq!(url_at(&line, 50).unwrap().text, "http://x.io/a?b=1");
    }

    #[test]
    fn only_http_schemes() {
        assert_eq!(url_at(&text("ftp://example.com/file"), 3), None);
        assert_eq!(url_at(&text("javascript:alert(1)"), 3), None);
    }
}
