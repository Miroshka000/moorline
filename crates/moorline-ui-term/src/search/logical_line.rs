//! One logical line of terminal text (a hard line with its soft wraps joined) placed back on
//! the cells of the rows it fills, so a regex match in the text maps to absolute lines and
//! columns.

use super::AbsMatch;
use crate::cell_width::graphemes;
use regex::Regex;

/// Text that starts at column 0 of absolute line `first_line`. With `wrap_cols` it goes on to
/// the next row after that many cells, the way the terminal wrapped it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LogicalLine {
    pub first_line: i64,
    pub text: String,
    pub wrap_cols: Option<u16>,
}

/// Where a grapheme sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Placed {
    byte: usize,
    line: i64,
    col: u16,
    cells: u16,
}

impl LogicalLine {
    /// Rows the text fills, at least one.
    pub(crate) fn rows(&self) -> i64 {
        match self.wrap_cols.filter(|&cols| cols > 0) {
            None => 1,
            // Most terminal text: one byte, one cell.
            Some(cols) if self.text.is_ascii() => {
                let len = i64::try_from(self.text.len()).unwrap_or(i64::MAX);
                ((len + i64::from(cols) - 1) / i64::from(cols)).max(1)
            }
            Some(_) => self
                .placed()
                .last()
                .map_or(1, |last| last.line - self.first_line + 1),
        }
    }

    /// Appends the non-empty matches of `re`, oldest first.
    pub(crate) fn find(&self, re: &Regex, out: &mut Vec<AbsMatch>) {
        let mut found = re
            .find_iter(&self.text)
            .filter(|m| !m.is_empty())
            .peekable();
        if found.peek().is_none() {
            return;
        }
        let placed = self.placed();
        for m in found {
            let first = cell_at(&placed, m.start());
            let last = cell_at(&placed, m.end() - 1);
            out.push(AbsMatch {
                start: (first.line, first.col),
                end: (last.line, last.col.saturating_add(last.cells - 1)),
            });
        }
    }

    /// Every grapheme on its row and column, wrapping where the terminal did: a grapheme that
    /// does not fit on the rest of the row starts the next one.
    fn placed(&self) -> Vec<Placed> {
        let cols = self.wrap_cols.filter(|&cols| cols > 0);
        let (mut line, mut col) = (self.first_line, 0u16);
        let mut placed = Vec::new();
        for grapheme in graphemes(&self.text) {
            if let Some(cols) = cols
                && col > 0
                && col.saturating_add(grapheme.cells) > cols
            {
                line += 1;
                col = 0;
            }
            placed.push(Placed {
                byte: grapheme.byte,
                line,
                col,
                cells: grapheme.cells,
            });
            col = col.saturating_add(grapheme.cells);
        }
        placed
    }
}

/// The grapheme whose text holds byte `byte` (`placed` is not empty: a match has text).
fn cell_at(placed: &[Placed], byte: usize) -> Placed {
    let index = placed.partition_point(|p| p.byte <= byte).saturating_sub(1);
    placed.get(index).copied().unwrap_or(Placed {
        byte: 0,
        line: 0,
        col: 0,
        cells: 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, wrap_cols: Option<u16>) -> LogicalLine {
        LogicalLine {
            first_line: 100,
            text: text.to_owned(),
            wrap_cols,
        }
    }

    fn matches(line: &LogicalLine, pattern: &str) -> Vec<AbsMatch> {
        let mut out = Vec::new();
        line.find(&Regex::new(pattern).unwrap(), &mut out);
        out
    }

    #[test]
    fn rows_count_the_wraps() {
        assert_eq!(line("", Some(10)).rows(), 1);
        assert_eq!(line("0123456789", Some(10)).rows(), 1);
        assert_eq!(line("0123456789x", Some(10)).rows(), 2);
        assert_eq!(line("0123456789x", None).rows(), 1);
        // Five wide characters fill a row of ten; the sixth wraps.
        assert_eq!(line("漢漢漢漢漢", Some(10)).rows(), 1);
        assert_eq!(line("漢漢漢漢漢漢", Some(10)).rows(), 2);
        // A wide character never splits: with one cell left it starts the next row.
        assert_eq!(line("abcdefghi漢", Some(10)).rows(), 2);
    }

    #[test]
    fn a_match_across_a_soft_wrap_ends_on_the_next_row() {
        let wrapped = line("0123456789abc", Some(10));
        assert_eq!(
            matches(&wrapped, "89ab"),
            vec![AbsMatch {
                start: (100, 8),
                end: (101, 1)
            }]
        );
    }

    #[test]
    fn wide_characters_take_two_columns() {
        let text = line("ab漢x 漢", None);
        assert_eq!(
            matches(&text, "漢"),
            vec![
                AbsMatch {
                    start: (100, 2),
                    end: (100, 3)
                },
                AbsMatch {
                    start: (100, 6),
                    end: (100, 7)
                }
            ]
        );
        // Empty matches are no matches.
        assert_eq!(
            matches(&text, "x*"),
            vec![AbsMatch {
                start: (100, 4),
                end: (100, 4)
            }]
        );
    }
}
