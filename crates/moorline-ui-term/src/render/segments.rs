//! A run's text split for shaping. Narrow stretches are shaped together so ligatures form;
//! every wide grapheme gets its own two cells, so a fallback font with other metrics cannot
//! shift the rest of the line off the grid.

use crate::cell_width::graphemes;

/// Text placed from `col`, `cells` wide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Segment {
    pub col: u16,
    pub cells: u16,
    pub text: String,
}

impl Segment {
    /// Nothing to draw: only spaces.
    pub(crate) fn is_blank(&self) -> bool {
        self.text.chars().all(|c| c == ' ')
    }

    /// The segment cut into one segment per grapheme, for text whose shaped width does not
    /// match its cells.
    pub(crate) fn per_grapheme(&self) -> Vec<Segment> {
        let mut col = self.col;
        graphemes(&self.text)
            .map(|grapheme| {
                let segment = Segment {
                    col,
                    cells: grapheme.cells,
                    text: grapheme.text.to_owned(),
                };
                col = col.saturating_add(grapheme.cells);
                segment
            })
            .collect()
    }
}

/// `text` starting at column `col`, split into narrow stretches and single wide graphemes.
pub(crate) fn split_text(col: u16, text: &str) -> Vec<Segment> {
    let mut segments: Vec<Segment> = Vec::new();
    // The last segment is a narrow stretch that takes more narrow graphemes.
    let mut open_narrow = false;
    let mut col = col;
    for grapheme in graphemes(text) {
        match segments.last_mut() {
            Some(last) if open_narrow && grapheme.cells == 1 => {
                last.text.push_str(grapheme.text);
                last.cells += 1;
            }
            _ => {
                segments.push(Segment {
                    col,
                    cells: grapheme.cells,
                    text: grapheme.text.to_owned(),
                });
                open_narrow = grapheme.cells == 1;
            }
        }
        col = col.saturating_add(grapheme.cells);
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(col: u16, cells: u16, text: &str) -> Segment {
        Segment {
            col,
            cells,
            text: text.to_owned(),
        }
    }

    #[test]
    fn narrow_text_stays_together_and_wide_graphemes_stand_alone() {
        assert_eq!(
            split_text(3, "a->b漢字!="),
            vec![
                seg(3, 4, "a->b"),
                seg(7, 2, "漢"),
                seg(9, 2, "字"),
                seg(11, 2, "!=")
            ]
        );
        assert_eq!(split_text(0, ""), vec![]);
    }

    #[test]
    fn per_grapheme_and_blank() {
        assert_eq!(
            seg(5, 3, "fi=").per_grapheme(),
            vec![seg(5, 1, "f"), seg(6, 1, "i"), seg(7, 1, "=")]
        );
        assert!(seg(0, 3, "   ").is_blank());
        assert!(!seg(0, 3, " x ").is_blank());
    }
}
