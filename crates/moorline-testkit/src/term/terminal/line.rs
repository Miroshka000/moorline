//! One line of the fake screen as styled runs. Every character takes one cell.

use super::sgr::Pen;
use moorline_api::term::StyledRun;
use std::sync::Arc;

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct LineBuf {
    pub(super) runs: Vec<StyledRun>,
}

impl LineBuf {
    pub(super) fn cells(&self) -> u16 {
        self.runs.iter().map(|run| run.cells).sum()
    }

    pub(super) fn text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }

    /// Writes `c` at `col`: what was at `col` and after is dropped first (a simplification: real
    /// terminals overwrite in place), and a gap is padded with spaces.
    pub(super) fn put(&mut self, col: u16, c: char, pen: &Pen) {
        let cells = self.cells();
        if col < cells {
            self.truncate(col);
        } else if col > cells {
            let gap = " ".repeat(usize::from(col - cells));
            self.push_str(&gap, &Pen::default());
        }
        self.push_str(c.encode_utf8(&mut [0; 4]), pen);
    }

    /// Appends `text` in the pen's style, merging with the last run when the style is the same.
    pub(super) fn push_str(&mut self, text: &str, pen: &Pen) {
        let cells = u16::try_from(text.chars().count()).unwrap_or(u16::MAX);
        if let Some(last) = self.runs.last_mut()
            && same_style(last, pen)
        {
            last.text.push_str(text);
            last.cells = last.cells.saturating_add(cells);
            return;
        }
        let col = self.cells();
        self.runs.push(StyledRun {
            col,
            text: text.to_owned(),
            cells,
            fg: pen.fg,
            bg: pen.bg,
            underline_color: pen.underline_color,
            attrs: pen.attrs,
            hyperlink: pen.hyperlink.clone(),
        });
    }

    /// Drops every cell from `col` on.
    pub(super) fn truncate(&mut self, col: u16) {
        self.runs.retain(|run| run.col < col);
        if let Some(last) = self.runs.last_mut() {
            let keep = usize::from(col - last.col);
            if usize::from(last.cells) > keep {
                last.text = last.text.chars().take(keep).collect();
                last.cells = u16::try_from(keep).unwrap_or(u16::MAX);
            }
        }
    }

    pub(super) fn hyperlink_at(&self, col: u16) -> Option<Arc<str>> {
        self.runs
            .iter()
            .find(|run| run.col <= col && col < run.col + run.cells)
            .and_then(|run| run.hyperlink.clone())
    }
}

fn same_style(run: &StyledRun, pen: &Pen) -> bool {
    run.fg == pen.fg
        && run.bg == pen.bg
        && run.underline_color == pen.underline_color
        && run.attrs == pen.attrs
        && run.hyperlink == pen.hyperlink
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::term::TermColor;

    #[test]
    fn runs_merge_by_style_and_truncate_inside_a_run() {
        let mut line = LineBuf::default();
        let plain = Pen::default();
        let red = Pen {
            fg: TermColor::Indexed(1),
            ..Pen::default()
        };
        for (i, c) in "abc".chars().enumerate() {
            line.put(u16::try_from(i).unwrap(), c, &plain);
        }
        line.put(3, 'X', &red);
        assert_eq!(line.runs.len(), 2);
        assert_eq!(line.text(), "abcX");
        line.put(1, 'z', &plain);
        assert_eq!(line.text(), "az");
        assert_eq!(line.runs.len(), 1);
        line.put(4, '!', &plain);
        assert_eq!(line.text(), "az  !");
        assert_eq!(line.cells(), 5);
    }
}
