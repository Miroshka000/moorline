//! Remote text shown in our own UI (link targets, clipboard requests, notifications, paste
//! previews): control, bidi and zero-width characters become visible escapes, so a remote
//! cannot hide or reorder what the user is asked about.

/// Bidi controls, invisible format characters, blank fillers and line separators: they change
/// how text reads without showing (`is_control` covers none of them).
fn is_invisible_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{3164}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E007F}'
    )
}

/// Longest remote title kept (characters).
const MAX_TITLE_CHARS: usize = 256;

/// A remote title for our own labels (tab names): control, bidi and zero-width characters
/// dropped, cut to [`MAX_TITLE_CHARS`].
pub(crate) fn clean_title(text: &str) -> String {
    text.chars()
        .filter(|&c| !c.is_control() && !is_invisible_format(c))
        .take(MAX_TITLE_CHARS)
        .collect()
}

/// `text` with every control, bidi and zero-width character escaped (`\n`, `\u{202e}`), cut to
/// `max_chars` source characters with an ellipsis.
pub(crate) fn escape_for_display(text: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(text.len().min(max_chars * 4));
    for (count, c) in text.chars().enumerate() {
        if count == max_chars {
            out.push('…');
            break;
        }
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || is_invisible_format(c) => {
                out.push_str(&format!("\\u{{{:04x}}}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_bidi_and_zero_width_become_visible() {
        assert_eq!(escape_for_display("a\nb\tc\r", 100), "a\\nb\\tc\\r");
        assert_eq!(
            escape_for_display("ok\u{202e}txt.exe", 100),
            "ok\\u{202e}txt.exe"
        );
        assert_eq!(escape_for_display("x\u{200b}y", 100), "x\\u{200b}y");
        assert_eq!(escape_for_display("\u{1b}[31m", 100), "\\u{001b}[31m");
        assert_eq!(escape_for_display("\u{9b}", 100), "\\u{009b}");
    }

    #[test]
    fn separators_fillers_and_tags_become_visible_too() {
        assert_eq!(
            escape_for_display("a\u{2028}b\u{2029}", 100),
            "a\\u{2028}b\\u{2029}"
        );
        assert_eq!(
            escape_for_display("\u{3164}\u{115f}", 100),
            "\\u{3164}\\u{115f}"
        );
        assert_eq!(escape_for_display("x\u{e0041}", 100), "x\\u{e0041}");
        assert_eq!(clean_title("a\u{2028}\u{34f}\u{e007f}b"), "ab");
    }

    #[test]
    fn titles_lose_what_could_disguise_them() {
        assert_eq!(clean_title("build\u{202e}gpj.exe\u{7}\n"), "buildgpj.exe");
        assert_eq!(clean_title(&"x".repeat(1000)).len(), MAX_TITLE_CHARS);
    }

    #[test]
    fn plain_text_stays_and_long_text_is_cut() {
        assert_eq!(escape_for_display("привет 🙂", 100), "привет 🙂");
        assert_eq!(escape_for_display("abcdef", 3), "abc…");
        assert_eq!(escape_for_display("abc", 3), "abc");
    }
}
