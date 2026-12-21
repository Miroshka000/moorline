//! Small layout pieces every panel uses, so the panels share one grid and one look.

use gpui::{App, Div, IntoElement, ParentElement, SharedString, Styled, div};
use gpui_component::{ActiveTheme, v_flex};

/// A labelled form field: the caption above the control, an error under it.
pub fn field(
    caption: impl Into<SharedString>,
    control: impl IntoElement,
    error: Option<SharedString>,
    cx: &App,
) -> Div {
    v_flex()
        .w_full()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(caption.into()),
        )
        .child(control)
        .children(error.map(|error| div().text_xs().text_color(cx.theme().danger).child(error)))
}

/// What an empty list says, where its first row would be. The action that fills it is in the bar
/// above, once.
pub fn empty_state(message: impl Into<SharedString>, cx: &App) -> Div {
    muted(message, cx).p_3()
}

/// Muted secondary text (sizes, dates, addresses).
pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}
