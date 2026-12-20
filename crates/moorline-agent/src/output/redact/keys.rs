//! Private keys: whole keys, and the halves of one cut by the edge of a text.

use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

/// `-----BEGIN … PRIVATE KEY-----` (RSA, EC, OpenSSH, PKCS#8, encrypted, PGP).
const PEM_BEGIN: &str = r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----";
const PEM_END: &str = r"-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----";

static BEGIN: LazyLock<Regex> =
    // Invariant: a constant pattern, compiled by the tests of this module.
    LazyLock::new(|| Regex::new(PEM_BEGIN).expect("constant key pattern"));
static END: LazyLock<Regex> =
    // Invariant: a constant pattern, compiled by the tests of this module.
    LazyLock::new(|| Regex::new(PEM_END).expect("constant key pattern"));

/// Spans of private keys in `text`: every `BEGIN … END`; the text's start up to the first `END`
/// that closes no `BEGIN` (the text starts inside a key); a `BEGIN` left open up to the end.
pub fn key_spans(text: &str) -> Vec<Range<usize>> {
    let mut markers: Vec<(usize, usize, bool)> = BEGIN
        .find_iter(text)
        .map(|m| (m.start(), m.end(), true))
        .chain(END.find_iter(text).map(|m| (m.start(), m.end(), false)))
        .collect();
    markers.sort_unstable();
    let mut spans = Vec::new();
    let mut open: Option<usize> = None;
    let mut first_stray_end: Option<usize> = None;
    for (start, end, is_begin) in markers {
        match (is_begin, open) {
            (true, None) => open = Some(start),
            (true, Some(_)) => {}
            (false, Some(from)) => {
                spans.push(from..end);
                open = None;
            }
            (false, None) => {
                first_stray_end.get_or_insert(end);
            }
        }
    }
    if let Some(end) = first_stray_end {
        spans.push(0..end);
    }
    if let Some(from) = open {
        spans.push(from..text.len());
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str =
        "-----BEGIN OPENSSH PRIVATE KEY-----\nb3Bl\n-----END OPENSSH PRIVATE KEY-----";

    #[test]
    fn whole_keys_and_halves_at_the_edges() {
        let text = format!("a\n{KEY}\nb");
        assert_eq!(key_spans(&text), vec![2..2 + KEY.len()]);
        let (head, tail) = KEY.split_at(KEY.len() / 2);
        assert_eq!(key_spans(&format!("x {head}")), vec![2..2 + head.len()]);
        assert_eq!(key_spans(&format!("{tail} x")), vec![0..tail.len()]);
        assert!(key_spans("-----BEGIN PUBLIC KEY-----\nAAAA").is_empty());
    }
}
