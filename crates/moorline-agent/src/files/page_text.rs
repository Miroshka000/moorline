//! A page of a file as the model gets it: text redacted together with the bytes around it, or
//! base64 when it is not UTF-8 and no reading of it as text shows a secret.

use crate::output::redact_piece;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

/// What a page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageText {
    pub content: String,
    pub is_base64: bool,
    /// Something was redacted: the page is not the file's bytes.
    pub hidden: bool,
}

/// `page` as text or base64; `before` and `after` are the file's bytes around it, so a value
/// whose name precedes the page, or which the page's end cuts, is hidden too. A UTF-16 page
/// (NUL bytes are valid UTF-8, so it would pass as text) is searched as UTF-16 first.
pub fn page_text(before: &[u8], page: &[u8], after: &[u8]) -> PageText {
    if let Some(order) = utf16_order(page) {
        let (before, after) = utf16_context(before, after);
        let text = utf16(page, order);
        let redacted = redact_piece(&utf16(before, order), &text, &utf16(after, order));
        if redacted != text {
            return hidden_text(redacted);
        }
    }
    let before = String::from_utf8_lossy(before);
    let after = String::from_utf8_lossy(after);
    let Ok(text) = std::str::from_utf8(page) else {
        return binary_page(&before, page, &after);
    };
    let content = redact_piece(&before, text, &after);
    PageText {
        hidden: content != text,
        content,
        is_base64: false,
    }
}

/// Bytes that are not UTF-8 (a Latin-1 `.env`) are read as text too: when that shows a secret,
/// the page goes out as that text, redacted, not as base64 the model could decode.
fn binary_page(before: &str, page: &[u8], after: &str) -> PageText {
    let lossy = String::from_utf8_lossy(page);
    let redacted = redact_piece(before, &lossy, after);
    if redacted != lossy {
        return hidden_text(redacted);
    }
    PageText {
        content: STANDARD.encode(page),
        is_base64: true,
        hidden: false,
    }
}

fn hidden_text(content: String) -> PageText {
    PageText {
        content,
        is_base64: false,
        hidden: true,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteOrder {
    Little,
    Big,
}

/// The byte order of `bytes` when they look like UTF-16: a quarter or more of the code units
/// have a zero byte on the same side (ASCII in UTF-16).
fn utf16_order(bytes: &[u8]) -> Option<ByteOrder> {
    let units = bytes.len() / 2;
    let (pairs, _odd_byte) = bytes.as_chunks::<2>();
    let zeros_at = |side: usize| pairs.iter().filter(|pair| pair[side] == 0).count();
    let (low_zero, high_zero) = (zeros_at(0), zeros_at(1));
    let enough = units.div_ceil(4).max(1);
    if high_zero >= enough && high_zero > low_zero {
        Some(ByteOrder::Little)
    } else if low_zero >= enough && low_zero > high_zero {
        Some(ByteOrder::Big)
    } else {
        None
    }
}

/// The context bytes cut to whole code units next to the page.
fn utf16_context<'a>(before: &'a [u8], after: &'a [u8]) -> (&'a [u8], &'a [u8]) {
    (
        &before[before.len() % 2..],
        &after[..after.len() - after.len() % 2],
    )
}

fn utf16(bytes: &[u8], order: ByteOrder) -> String {
    let (pairs, _odd_byte) = bytes.as_chunks::<2>();
    let code_units = pairs.iter().map(|&pair| match order {
        ByteOrder::Little => u16::from_le_bytes(pair),
        ByteOrder::Big => u16::from_be_bytes(pair),
    });
    char::decode_utf16(code_units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::REDACTED;

    fn wide(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn a_value_named_before_the_page_is_hidden() {
        let shown = page_text(b"DB_PASSWORD=hun", b"ter2\nnext\n", b"");
        assert_eq!(
            (shown.content.as_str(), shown.hidden),
            (format!("{REDACTED}\nnext\n").as_str(), true)
        );
        let plain = page_text(b"", b"x=1\n", b"");
        assert_eq!((plain.content.as_str(), plain.hidden), ("x=1\n", false));
    }

    #[test]
    fn latin1_and_utf16_secrets_are_not_sent_as_bytes() {
        let latin1 = b"caf\xe9\nDB_PASSWORD=hunter2\n";
        let shown = page_text(b"", latin1, b"");
        assert!(!shown.is_base64 && shown.hidden, "{shown:?}");
        assert!(!shown.content.contains("hunter2"));

        let file = wide("DB_PASSWORD=hunter2\r\n");
        let shown = page_text(b"", &file, b"");
        assert!(
            shown.hidden && !shown.content.contains("hunter2"),
            "{shown:?}"
        );
        let (before, page) = file.split_at(26);
        let shown = page_text(before, page, b"");
        assert!(shown.hidden && !shown.content.contains("er2"), "{shown:?}");

        let binary = page_text(b"", &[0xff, 0xfe, 0x00, 0x01, 0x80], b"");
        assert!(binary.is_base64 && !binary.hidden);
    }
}
