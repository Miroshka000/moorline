//! The MCP client name a bridge relays in `Hello`. It is self-reported and shows up in approval
//! requests, rules and the audit log, so it is cleaned before use: no control, bidi or
//! zero-width characters, at most [`MAX_CLIENT_NAME_CHARS`] characters.

/// Longest client name kept.
pub(crate) const MAX_CLIENT_NAME_CHARS: usize = 64;
/// The name used when a bridge relays none.
const UNKNOWN_CLIENT: &str = "unknown";

pub(super) fn sanitize(raw: &str) -> String {
    let kept: String = raw
        .chars()
        .filter(|&c| !c.is_control() && !is_invisible_format(c))
        .take(MAX_CLIENT_NAME_CHARS)
        .collect();
    let trimmed = kept.trim();
    if trimmed.is_empty() {
        UNKNOWN_CLIENT.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Format characters that reorder or hide text: bidi controls, zero-width marks, BOM.
fn is_invisible_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_invisible_and_control_characters() {
        assert_eq!(sanitize("claude-code"), "claude-code");
        assert_eq!(sanitize("claude\u{202e}edoc\n"), "claudeedoc");
        assert_eq!(sanitize("a\u{200b}b\u{feff}"), "ab");
        assert_eq!(sanitize("  \t "), UNKNOWN_CLIENT);
        assert_eq!(sanitize(""), UNKNOWN_CLIENT);
        assert_eq!(
            sanitize(&"x".repeat(500)).chars().count(),
            MAX_CLIENT_NAME_CHARS
        );
    }
}
