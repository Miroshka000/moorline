//! The text of a rendered line with the cell column of every grapheme, so matches found in
//! the text (URLs, the typed command) map back to cells.

use crate::cell_width::graphemes;
use moorline_api::term::Line;

/// Where one grapheme sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cell {
    byte: usize,
    col: u16,
    cells: u16,
}

/// A line as text plus a byte → cell map. Gaps between runs become spaces.
#[derive(Debug, Clone, Default)]
pub(crate) struct LineText {
    text: String,
    cells: Vec<Cell>,
}

impl LineText {
    pub(crate) fn from_line(line: &Line) -> Self {
        let mut out = Self::default();
        let mut next_col = 0u16;
        for run in &line.runs {
            while next_col < run.col {
                out.push(" ", next_col, 1);
                next_col += 1;
            }
            for grapheme in graphemes(&run.text) {
                out.push(grapheme.text, next_col, grapheme.cells);
                next_col = next_col.saturating_add(grapheme.cells);
            }
        }
        out
    }

    fn push(&mut self, text: &str, col: u16, cells: u16) {
        self.cells.push(Cell {
            byte: self.text.len(),
            col,
            cells,
        });
        self.text.push_str(text);
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Byte offset of the grapheme covering `col`, if the line reaches that far.
    pub(crate) fn byte_at_col(&self, col: u16) -> Option<usize> {
        let index = self
            .cells
            .partition_point(|cell| cell.col + cell.cells <= col);
        self.cells
            .get(index)
            .filter(|cell| cell.col <= col)
            .map(|cell| cell.byte)
    }

    /// First and last cell column of the text in `start..end` (bytes, `start < end`).
    pub(crate) fn cols_of(&self, start: usize, end: usize) -> (u16, u16) {
        let first = self.cell_at_byte(start);
        let last = self.cell_at_byte(end.saturating_sub(1));
        (first.col, last.col + last.cells - 1)
    }

    /// Text of the line up to (not including) column `col`.
    pub(crate) fn text_before_col(&self, col: u16) -> &str {
        let index = self.cells.partition_point(|cell| cell.col < col);
        let end = self.cells.get(index).map_or(self.text.len(), |c| c.byte);
        &self.text[..end]
    }

    fn cell_at_byte(&self, byte: usize) -> Cell {
        let index = self.cells.partition_point(|cell| cell.byte <= byte);
        self.cells
            .get(index.saturating_sub(1))
            .copied()
            .unwrap_or(Cell {
                byte: 0,
                col: 0,
                cells: 1,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{line, run};

    #[test]
    fn gaps_become_spaces_and_wide_chars_take_two_columns() {
        let text = LineText::from_line(&line(vec![run(0, "ab"), run(4, "漢x")]));
        assert_eq!(text.text(), "ab  漢x");
        assert_eq!(text.byte_at_col(5), Some(4));
        assert_eq!(text.byte_at_col(6), Some(7));
        assert_eq!(text.byte_at_col(7), None);
        assert_eq!(text.cols_of(4, 8), (4, 6));
        assert_eq!(text.text_before_col(4), "ab  ");
    }
}
