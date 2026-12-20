//! How many terminal cells a grapheme takes: one, or two for wide characters (CJK, most emoji).

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// One grapheme of a run: its byte offset in the text, the text and its width in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Grapheme<'a> {
    pub byte: usize,
    pub text: &'a str,
    pub cells: u16,
}

/// The graphemes of `text` with their widths. Every grapheme takes at least one cell: the model
/// puts one grapheme per cell, zero-width ones included.
pub(crate) fn graphemes(text: &str) -> impl Iterator<Item = Grapheme<'_>> {
    text.grapheme_indices(true).map(|(byte, text)| Grapheme {
        byte,
        text,
        cells: if text.width() >= 2 { 2 } else { 1 },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_characters_take_two_cells() {
        let cells: Vec<(usize, u16)> = graphemes("a漢🙂é").map(|g| (g.byte, g.cells)).collect();
        assert_eq!(cells, vec![(0, 1), (1, 2), (4, 2), (8, 1)]);
    }

    #[test]
    fn combining_marks_stay_with_their_base() {
        let texts: Vec<&str> = graphemes("e\u{301}x").map(|g| g.text).collect();
        assert_eq!(texts, vec!["e\u{301}", "x"]);
    }
}
