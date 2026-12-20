//! What the model shows, read under one lock: visible lines (reused while nothing changed),
//! cursor, images, selection and where the viewport is.

use crate::search::Viewport;
use moorline_api::term::{Cursor, GridPoint, ImagePlacement, Line, TermSize, TerminalModel};
use std::rc::Rc;

/// What the model shows, read under one lock.
#[derive(Debug, Clone)]
pub(crate) struct Snapshot {
    pub lines: Rc<Vec<Line>>,
    pub cursor: Cursor,
    pub images: Vec<ImagePlacement>,
    pub selection: Option<(GridPoint, GridPoint)>,
    pub viewport: Viewport,
    pub size: TermSize,
}

impl Snapshot {
    /// Reads the model. The lines are read again only when the model reports damage or the
    /// view scrolled; otherwise `previous` is reused.
    pub(crate) fn read(model: &mut dyn TerminalModel, previous: Option<&Snapshot>) -> Self {
        let damage = model.take_damage();
        let viewport = Viewport {
            scrollback_len: model.scrollback_len(),
            scroll_offset: model.scroll_offset(),
            rows: model.size().rows,
        };
        let size = model.size();
        let lines = match previous {
            Some(previous)
                if !damage.full
                    && damage.rows.is_empty()
                    && damage.scrolled_by == 0
                    && previous.viewport == viewport
                    && previous.size == size =>
            {
                previous.lines.clone()
            }
            _ => Rc::new(model.visible_lines()),
        };
        Self {
            lines,
            cursor: model.cursor(),
            images: model.images(),
            selection: model.selection_range(),
            viewport,
            size,
        }
    }

    pub(crate) fn line_at(&self, row: i64) -> Option<&Line> {
        self.lines.iter().find(|line| line.row == row)
    }
}
