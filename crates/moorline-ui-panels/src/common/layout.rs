//! Small layout pieces every panel uses, so the panels share one grid and one look.

use gpui::{
    AnyElement, App, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
};
use gpui_component::{ActiveTheme, h_flex, v_flex};

/// The header strip of a panel: a title on the left, actions on the right.
pub fn header(title: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .w_full()
        .flex_none()
        .gap_2()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
}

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

/// A titled group of fields inside a form.
pub fn section(title: impl Into<SharedString>, cx: &App) -> Div {
    v_flex().w_full().gap_3().child(
        div()
            .pt_2()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().foreground)
            .child(title.into()),
    )
}

/// What an empty list shows: one sentence and, if there is one, the action that fills it.
pub fn empty_state(message: impl Into<SharedString>, action: Option<AnyElement>, cx: &App) -> Div {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .p_6()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(message.into()),
        )
        .children(action)
}

/// Muted secondary text (sizes, dates, addresses).
pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}
