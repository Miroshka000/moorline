//! Text on its way from the clipboard to the shell: control characters are dropped (an ESC in
//! the clipboard could end bracketed paste early and run the rest), and multi-line text is
//! confirmed first when the shell would run each line as it arrives.

use crate::display_text::escape_for_display;

/// Clipboard text cleaned for the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PasteText {
    text: String,
}

/// Lines shown in the multi-line paste question.
pub(crate) const PREVIEW_LINES: usize = 3;
/// Characters shown per preview line.
const PREVIEW_CHARS: usize = 120;

impl PasteText {
    /// Drops C0 controls except tab, CR and LF, plus DEL and C1 controls.
    pub(crate) fn new(raw: &str) -> Self {
        let text = raw
            .chars()
            .filter(|&c| matches!(c, '\t' | '\n' | '\r') || !c.is_control())
            .collect();
        Self { text }
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.text
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Non-empty lines in the text.
    pub(crate) fn line_count(&self) -> usize {
        self.lines().count()
    }

    fn lines(&self) -> impl Iterator<Item = &str> {
        self.text
            .split(['\n', '\r'])
            .filter(|line| !line.is_empty())
    }

    /// Whether pasting would run lines right away: the text has a line break and the shell did
    /// not turn on bracketed paste.
    pub(crate) fn needs_confirmation(&self, bracketed_paste: bool) -> bool {
        !bracketed_paste && self.text.contains(['\n', '\r'])
    }

    /// The first lines, escaped for display, and how many more there are.
    pub(crate) fn preview(&self) -> (Vec<String>, usize) {
        let shown = self
            .lines()
            .take(PREVIEW_LINES)
            .map(|line| escape_for_display(line, PREVIEW_CHARS))
            .collect();
        (shown, self.line_count().saturating_sub(PREVIEW_LINES))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_and_controls_are_dropped() {
        let text = PasteText::new("ls\u{1b}[201~; rm -rf ~\u{7}\u{9b}\tok\r\n");
        assert_eq!(text.as_str(), "ls[201~; rm -rf ~\tok\r\n");
    }

    #[test]
    fn multi_line_text_asks_only_without_bracketed_paste() {
        let one = PasteText::new("echo hi");
        assert!(!one.needs_confirmation(false));
        let two = PasteText::new("echo a\necho b\n");
        assert!(two.needs_confirmation(false));
        assert!(!two.needs_confirmation(true));
        assert!(PasteText::new("rm -rf /tmp/x\r").needs_confirmation(false));
        assert_eq!(two.line_count(), 2);
        assert_eq!(PasteText::new("a\r\nb").line_count(), 2);
    }

    #[test]
    fn preview_shows_the_first_lines() {
        let text = PasteText::new("one\ntwo\n\nthree\nfour\nfive\u{202e}\n");
        let (lines, more) = text.preview();
        assert_eq!(lines, vec!["one", "two", "three"]);
        assert_eq!(more, 2);
        let (lines, _) = PasteText::new("x\u{202e}y\n").preview();
        assert_eq!(lines, vec!["x\\u{202e}y"]);
    }
}
