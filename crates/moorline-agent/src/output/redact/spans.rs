use super::REDACTED;
use super::keys::key_spans;
use super::rules::RULES;
use std::borrow::Cow;
use std::ops::Range;

/// Byte ranges of `text` that hold secrets, in order, overlapping ones merged.
pub fn secret_spans(text: &str) -> Vec<Range<usize>> {
    let mut spans = key_spans(text);
    for rule in RULES.iter() {
        for caps in rule.pattern.captures_iter(text) {
            let value = caps.name("v").or_else(|| caps.name("w"));
            let Some(secret) = value.or_else(|| caps.get(0)) else {
                continue;
            };
            let name = caps.name("n").map_or("", |n| n.as_str());
            if !secret.is_empty() && !(rule.keep)(name, secret.as_str()) {
                spans.push(secret.range());
            }
        }
    }
    merge(spans)
}

/// `text` with every secret-looking value replaced by [`REDACTED`].
pub fn redact(text: &str) -> Cow<'_, str> {
    let spans = secret_spans(text);
    if spans.is_empty() {
        return Cow::Borrowed(text);
    }
    Cow::Owned(replace(text, &spans, 0..text.len()))
}

/// [`redact`] into an owned string.
pub fn redacted(text: &str) -> String {
    redact(text).into_owned()
}

/// `piece`, a part of a longer text that `before` and `after` surround, with every secret that
/// touches it replaced. Secrets are looked for in the whole window, so a value whose name is
/// before the piece, or which the piece's edge cuts, is hidden too: the piece shows the marker
/// in its place.
pub fn redact_piece(before: &str, piece: &str, after: &str) -> String {
    let window = [before, piece, after].concat();
    let range = before.len()..before.len() + piece.len();
    replace(&window, &secret_spans(&window), range)
}

/// `text[range]` with every span that overlaps it replaced by one marker.
fn replace(text: &str, spans: &[Range<usize>], range: Range<usize>) -> String {
    let mut out = String::with_capacity(range.len());
    let mut pos = range.start;
    for span in spans
        .iter()
        .filter(|s| s.end > range.start && s.start < range.end)
    {
        out.push_str(&text[pos..span.start.max(range.start)]);
        out.push_str(REDACTED);
        pos = span.end.min(range.end);
    }
    out.push_str(&text[pos..range.end]);
    out
}

/// Sorted spans with overlapping and touching ones joined.
fn merge(mut spans: Vec<Range<usize>>) -> Vec<Range<usize>> {
    spans.sort_unstable_by_key(|span| span.start);
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(spans.len());
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => merged.push(span),
        }
    }
    merged
}
