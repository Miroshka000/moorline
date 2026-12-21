use gpui::{Axis, Canvas, Pixels, ScrollHandle, Styled as _, canvas, px};
use moorline_ui_panels::look::ListGlide;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// The row of tabs between two frames: where it is scrolled to and how much of the window the
/// tabs, "more" and "+" have.
pub struct TabRow {
    pub(super) glide: ListGlide,
    area: Rc<Cell<Option<Pixels>>>,
}

impl Default for TabRow {
    fn default() -> Self {
        Self {
            glide: ListGlide::new(&ScrollHandle::new(), Axis::Horizontal),
            area: Rc::default(),
        }
    }
}

impl TabRow {
    /// Put into the place all of them share: remembers its width, and asks for another frame
    /// when it is not what this one was drawn for.
    pub(super) fn measure(&self) -> Canvas<()> {
        let area = Rc::clone(&self.area);
        canvas(
            move |bounds, window, _| {
                if area.replace(Some(bounds.size.width)) != Some(bounds.size.width) {
                    window.request_animation_frame();
                }
            },
            |_, (), _, _| (),
        )
        .absolute()
        .inset_0()
    }

    /// The width of that place in the last frame; before the first one there is room for all.
    pub(super) fn area(&self) -> Pixels {
        self.area.get().unwrap_or(Pixels::MAX)
    }

    /// The stretch of the row that is in sight.
    pub(super) fn seen(&self) -> Range<Pixels> {
        let start = px(0.) - self.glide.scroll().offset().x;
        start..start + self.glide.scroll().bounds().size.width
    }
}
