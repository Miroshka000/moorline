//! The columns of a file list, by how much room the pane has.

use crate::look::{Column, cell};
use gpui::{Div, Pixels, Styled as _, px};

/// Panes narrower than these leave out the permissions, then the time.
const ROOM_FOR_MODE: Pixels = px(540.);
const ROOM_FOR_DATE: Pixels = px(330.);

pub(super) const SIZE: Column = Column::End(64.);
pub(super) const DATE: Column = Column::Fixed(126.);
pub(super) const MODE: Column = Column::Fixed(84.);

/// Which columns next to the name are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Columns {
    pub date: bool,
    pub mode: bool,
}

impl Columns {
    /// The columns a pane `width` wide has room for.
    pub fn for_width(width: Pixels) -> Self {
        Self {
            date: width >= ROOM_FOR_DATE,
            mode: width >= ROOM_FOR_MODE,
        }
    }

    /// A line of cells in these columns: the title line and every row are made of them.
    pub fn cells(self, name: Div, size: Div, date: Div, mode: Div) -> impl Iterator<Item = Div> {
        [
            Some(name.flex_1().min_w_0().truncate()),
            Some(size),
            self.date.then_some(date),
            self.mode.then_some(mode),
        ]
        .into_iter()
        .flatten()
    }
}

pub(super) fn size_cell() -> Div {
    cell(SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_pane_keeps_the_name_and_the_size() {
        let shown = |width: f32| {
            let columns = Columns::for_width(px(width));
            (columns.date, columns.mode)
        };
        assert_eq!(shown(700.), (true, true));
        assert_eq!(shown(400.), (true, false));
        assert_eq!(shown(300.), (false, false));
    }
}
