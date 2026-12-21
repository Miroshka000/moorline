//! The buttons every panel uses: plain small ones and the "are you sure?" pair.

use gpui::{
    App, ClickEvent, Div, ElementId, InteractiveElement as _, ParentElement, SharedString, Styled,
    Window, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Sizable as _, h_flex};
use rust_i18n::t;

/// A small button with a text label (the panels' default size).
pub fn small_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).small().label(label)
}

/// A unique element id from a prefix and a key (row index, item id).
pub fn element_id(prefix: &str, key: impl std::fmt::Display) -> SharedString {
    format!("{prefix}-{key}").into()
}

/// An inline question with a red confirm button and Cancel: destructive steps never run on the
/// first click, and no modal window opens for them.
pub fn confirm_row(
    id: &str,
    question: impl Into<SharedString>,
    confirm: impl Into<SharedString>,
    on_confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    h_flex()
        .gap_2()
        .child(div().flex_1().text_sm().child(question.into()))
        .child(
            small_button(element_id(id, "yes"), confirm)
                .danger()
                .debug_selector(|| format!("{id}-yes"))
                .on_click(on_confirm),
        )
        .child(
            small_button(element_id(id, "no"), t!("common.cancel").into_owned())
                .ghost()
                .debug_selector(|| format!("{id}-no"))
                .on_click(on_cancel),
        )
}
