//! The "are you sure?" pair of buttons, and ids for the buttons of rows.

use crate::look::text_button;
use gpui::{
    App, ClickEvent, Div, InteractiveElement as _, ParentElement, SharedString, Styled, Window, div,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::h_flex;
use rust_i18n::t;

/// A unique element id from a prefix and a key (row index, item id).
pub fn element_id(prefix: &str, key: impl std::fmt::Display) -> SharedString {
    format!("{prefix}-{key}").into()
}

/// An inline question with a red confirm button and Cancel right after it: destructive steps
/// never run on the first click, and no modal window opens for them.
pub fn confirm_row(
    id: &str,
    question: impl Into<SharedString>,
    confirm: impl Into<SharedString>,
    on_confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    h_flex()
        .gap_2()
        .child(
            div()
                .flex_initial()
                .min_w_0()
                .text_sm()
                .child(question.into()),
        )
        .child(
            text_button(element_id(id, "yes"), confirm)
                .danger()
                .debug_selector(|| format!("{id}-yes"))
                .on_click(on_confirm),
        )
        .child(
            text_button(element_id(id, "no"), t!("common.cancel").into_owned())
                .ghost()
                .debug_selector(|| format!("{id}-no"))
                .on_click(on_cancel),
        )
}
