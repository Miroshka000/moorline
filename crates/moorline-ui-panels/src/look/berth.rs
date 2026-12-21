use super::glider::Glider;
use gpui::{Bounds, ElementId, Hsla, IntoElement, Pixels, Styled as _, canvas};
use std::cell::Cell;
use std::rc::Rc;

/// Which one of several is chosen and where it stands: the chosen one says it itself while it is
/// laid out, and the [`Glider`] under all of them glides there. Make one for every frame.
#[derive(Clone, Default)]
pub struct Berth(Rc<Cell<Option<Chosen>>>);

/// The chosen one of several in one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Chosen {
    pub key: u64,
    pub place: Bounds<Pixels>,
    /// What of the window it can be seen in: a list that scrolls or folds cuts it.
    pub seen_in: Bounds<Pixels>,
}

impl Berth {
    /// Put it into the chosen one; `key` tells that one from the others.
    pub fn here(&self, key: u64) -> impl IntoElement + use<> {
        let chosen = self.0.clone();
        canvas(
            move |place, window, _| {
                chosen.set(Some(Chosen {
                    key,
                    place,
                    seen_in: window.content_mask().bounds,
                }));
            },
            |_, (), _, _| (),
        )
        .absolute()
        .inset_0()
    }

    /// The plate under the chosen one. It goes first into what holds all of them, and that has
    /// to be `relative()` so nothing else moves.
    pub fn glider(&self, id: impl Into<ElementId>, color: Hsla) -> Glider {
        Glider::new(id.into(), self.clone(), color)
    }

    pub(super) fn chosen(&self) -> Option<Chosen> {
        self.0.get()
    }
}
