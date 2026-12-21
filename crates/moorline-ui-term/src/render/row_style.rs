//! The font, size and palette every row of a frame is drawn with.

use super::TermPalette;
use gpui::{Font, FontStyle, FontWeight, Pixels};
use moorline_api::term::CellAttrs;

/// What every row of a frame is drawn with; a change invalidates the row cache.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowStyle {
    pub palette: TermPalette,
    /// Regular face with the ligature setting applied.
    pub font: Font,
    pub font_size: Pixels,
    pub cell_width: Pixels,
}

impl RowStyle {
    /// The face for bold and italic cells.
    pub(crate) fn font_for(&self, attrs: CellAttrs) -> Font {
        let mut font = self.font.clone();
        if attrs.bold {
            font.weight = FontWeight::BOLD;
        }
        if attrs.italic {
            font.style = FontStyle::Italic;
        }
        font
    }
}
