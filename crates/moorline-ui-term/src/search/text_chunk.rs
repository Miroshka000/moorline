//! A run of absolute lines read from the model in one go and split into logical lines. The
//! model joins soft-wrapped rows without a line break; the split works out which rows each
//! logical line fills from its width, and reads the rows one by one when that does not add up.

use super::{LogicalLine, Viewport};
use moorline_api::term::TerminalModel;
use std::ops::Range;

/// The text of absolute `lines` (not empty) of `model`, as logical lines.
pub(crate) fn read_lines(model: &dyn TerminalModel, lines: Range<i64>) -> Vec<LogicalLine> {
    let viewport = Viewport::of(model);
    let text = model.text_in_rows(viewport.row_of(lines.start), viewport.row_of(lines.end - 1));
    let rows = lines.end - lines.start;
    if let Some(split) = split_wrapped(&text, lines.start, rows, model.size().cols) {
        return split;
    }
    // Rows the text does not account for (missing rows, cells it leaves out): one row at a
    // time, without wraps.
    lines
        .map(|line| {
            let row = viewport.row_of(line);
            LogicalLine {
                first_line: line,
                text: model.text_in_rows(row, row),
                wrap_cols: None,
            }
        })
        .collect()
}

/// `text` of `rows` rows from absolute line `first` split at its line breaks, if wrapping each
/// part at `cols` cells fills exactly those rows.
fn split_wrapped(text: &str, first: i64, rows: i64, cols: u16) -> Option<Vec<LogicalLine>> {
    let mut lines = Vec::new();
    let mut next = first;
    for part in text.split('\n') {
        let line = LogicalLine {
            first_line: next,
            text: part.to_owned(),
            wrap_cols: Some(cols),
        };
        next += line.rows();
        lines.push(line);
    }
    (next - first == rows).then_some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::term::TermSize;
    use moorline_testkit::FakeTerminal;

    fn starts(lines: &[LogicalLine]) -> Vec<i64> {
        lines.iter().map(|line| line.first_line).collect()
    }

    #[test]
    fn soft_wraps_account_for_the_rows() {
        let split = split_wrapped("short\n0123456789abc\n\nend", 50, 5, 10).unwrap();
        assert_eq!(starts(&split), vec![50, 51, 53, 54]);
        assert!(split.iter().all(|line| line.wrap_cols == Some(10)));
        assert!(
            split_wrapped("a\nb", 0, 3, 10).is_none(),
            "a row is missing"
        );
    }

    #[test]
    fn rows_that_do_not_add_up_are_read_one_by_one() {
        let size = TermSize {
            cols: 10,
            rows: 4,
            cell_width_px: 8,
            cell_height_px: 16,
        };
        let mut model = FakeTerminal::blank(size, 100);
        // Two lines on a screen of four: the text has no rows below them.
        model.advance(b"one\r\ntwo");
        let lines = read_lines(&model, 0..4);
        assert_eq!(starts(&lines), vec![0, 1, 2, 3]);
        let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, vec!["one", "two", "", ""]);
        assert!(lines.iter().all(|line| line.wrap_cols.is_none()));
    }
}
