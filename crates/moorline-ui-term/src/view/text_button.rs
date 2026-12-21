use gpui::{ElementId, Rems, SharedString, Styled as _};
use gpui_component::Sizable as _;
use gpui_component::button::{Button, ButtonVariants as _};

/// Height of a button and the air on both sides of its words: those of every other button of the
/// app (`moorline_ui_panels::look::text_button`), which this crate does not see.
const HEIGHT: Rems = Rems(1.75);
const SIDE: Rems = Rems(0.75);

/// A button with words on it, a quiet one until it is made `primary()`.
pub(super) fn text_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id)
        .label(label)
        .secondary()
        .small()
        .h(HEIGHT)
        .px(SIDE)
}
