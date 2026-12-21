//! Text an agent sent, made safe to show for approval: every character that could hide or
//! reorder what runs (controls, bidi overrides, zero-width and look-alike spaces) becomes a
//! visible escape such as `\n` or `\u{202e}`.

/// One piece of escaped text: plain characters, or the visible escape of one hidden character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplayPiece {
    Text(String),
    /// An escape like `\n` or `\u{202e}`; the view draws it apart from plain text, so a literal
    /// backslash in a command never reads as an escape.
    Escape(String),
}

/// A line of the approval detail: a real line break follows every escaped newline, so a
/// multi-line command looks multi-line and still shows each `\n`.
pub type DisplayLine = Vec<DisplayPiece>;

/// `text` with hidden characters replaced by escapes, as one string (system notifications, logs).
pub fn escape_hidden(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match escape_of(ch) {
            Some(escape) => out.push_str(&escape),
            None => out.push(ch),
        }
    }
    out
}

/// `text` split into display lines of plain and escaped pieces.
pub fn display_lines(text: &str) -> Vec<DisplayLine> {
    let mut lines = Vec::new();
    let mut line = DisplayLine::new();
    let mut plain = String::new();
    for ch in text.chars() {
        let Some(escape) = escape_of(ch) else {
            plain.push(ch);
            continue;
        };
        if !plain.is_empty() {
            line.push(DisplayPiece::Text(std::mem::take(&mut plain)));
        }
        line.push(DisplayPiece::Escape(escape));
        if ch == '\n' {
            lines.push(std::mem::take(&mut line));
        }
    }
    if !plain.is_empty() {
        line.push(DisplayPiece::Text(plain));
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

/// The escape for a hidden character, `None` for a character that shows as itself.
fn escape_of(ch: char) -> Option<String> {
    match ch {
        '\n' => Some("\\n".to_owned()),
        '\r' => Some("\\r".to_owned()),
        '\t' => Some("\\t".to_owned()),
        _ if is_hidden(ch) => Some(format!("\\u{{{:x}}}", u32::from(ch))),
        _ => None,
    }
}

/// Controls, format characters (bidi, zero-width, tags), separators that break lines, invisible
/// fillers and variation selectors, and spaces other than U+0020 (a shell does not split on them).
fn is_hidden(ch: char) -> bool {
    ch.is_control()
        || HIDDEN_RANGES
            .iter()
            .any(|(from, to)| (*from..=*to).contains(&ch))
}

/// Unicode `Cf` (format) characters, `Zl`/`Zp`, non-ASCII spaces and invisible fillers.
const HIDDEN_RANGES: &[(char, char)] = &[
    ('\u{00a0}', '\u{00a0}'),
    ('\u{00ad}', '\u{00ad}'),
    ('\u{034f}', '\u{034f}'),
    ('\u{0600}', '\u{0605}'),
    ('\u{061c}', '\u{061c}'),
    ('\u{06dd}', '\u{06dd}'),
    ('\u{070f}', '\u{070f}'),
    ('\u{0890}', '\u{0891}'),
    ('\u{08e2}', '\u{08e2}'),
    ('\u{115f}', '\u{1160}'),
    ('\u{1680}', '\u{1680}'),
    ('\u{17b4}', '\u{17b5}'),
    ('\u{180b}', '\u{180f}'),
    ('\u{2000}', '\u{200f}'),
    ('\u{2028}', '\u{202f}'),
    ('\u{205f}', '\u{206f}'),
    ('\u{2800}', '\u{2800}'),
    ('\u{3000}', '\u{3000}'),
    ('\u{3164}', '\u{3164}'),
    ('\u{fe00}', '\u{fe0f}'),
    ('\u{feff}', '\u{feff}'),
    ('\u{ffa0}', '\u{ffa0}'),
    ('\u{fff9}', '\u{fffb}'),
    ('\u{110bd}', '\u{110bd}'),
    ('\u{110cd}', '\u{110cd}'),
    ('\u{13430}', '\u{1343f}'),
    ('\u{1bca0}', '\u{1bca3}'),
    ('\u{1d173}', '\u{1d17a}'),
    ('\u{e0000}', '\u{e0fff}'),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bidi_override_and_newline_become_visible() {
        let command = "echo safe\u{202e}fdsa\nrm -rf ~";
        assert_eq!(escape_hidden(command), "echo safe\\u{202e}fdsa\\nrm -rf ~");
    }

    #[test]
    fn plain_commands_stay_as_they_are() {
        for command in [
            "systemctl status nginx",
            "printf 'a\\nb'",
            "ls -la /srv/www",
        ] {
            assert_eq!(escape_hidden(command), command);
        }
    }

    #[test]
    fn invisible_and_look_alike_characters_are_escaped() {
        for (hidden, escape) in [
            ('\u{200b}', "\\u{200b}"),
            ('\u{2066}', "\\u{2066}"),
            ('\u{feff}', "\\u{feff}"),
            ('\u{00a0}', "\\u{a0}"),
            ('\u{2028}', "\\u{2028}"),
            ('\u{1b}', "\\u{1b}"),
            ('\u{85}', "\\u{85}"),
            ('\u{e0041}', "\\u{e0041}"),
            ('\u{fe0f}', "\\u{fe0f}"),
            ('\t', "\\t"),
            ('\r', "\\r"),
        ] {
            assert_eq!(escape_hidden(&format!("a{hidden}b")), format!("a{escape}b"));
        }
    }

    #[test]
    fn letters_of_other_scripts_are_left_alone() {
        assert_eq!(
            escape_hidden("перезапуск nginx 日本"),
            "перезапуск nginx 日本"
        );
    }

    #[test]
    fn each_escaped_newline_ends_a_display_line() {
        let lines = display_lines("cat <<EOF\n\u{202e}x\nEOF");
        assert_eq!(
            lines,
            vec![
                vec![
                    DisplayPiece::Text("cat <<EOF".into()),
                    DisplayPiece::Escape("\\n".into()),
                ],
                vec![
                    DisplayPiece::Escape("\\u{202e}".into()),
                    DisplayPiece::Text("x".into()),
                    DisplayPiece::Escape("\\n".into()),
                ],
                vec![DisplayPiece::Text("EOF".into())],
            ]
        );
    }

    #[test]
    fn literal_backslashes_stay_plain_text() {
        let lines = display_lines("printf 'a\\nb'");
        assert_eq!(
            lines,
            vec![vec![DisplayPiece::Text("printf 'a\\nb'".into())]]
        );
    }

    #[test]
    fn empty_detail_has_one_empty_line() {
        assert_eq!(display_lines(""), vec![Vec::new()]);
    }
}
