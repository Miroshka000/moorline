use gpui::{App, Div, ParentElement as _, SharedString, Styled as _, div, px};
use gpui_component::{ActiveTheme as _, h_flex};

/// Height of the bar on top of a page.
const BAR_HEIGHT: f32 = 40.;

/// The bar on top of a page or a panel: what can be done here, from the left. It has no title:
/// the tab and the left column already say which page this is.
pub fn page_bar(cx: &App) -> Div {
    h_flex()
        .w_full()
        .flex_none()
        .min_h(px(BAR_HEIGHT))
        .gap_2()
        .px_3()
        .border_b_1()
        .border_color(cx.theme().border)
}

/// A quiet sentence in a bar that takes the room left (a count, the last result).
pub fn bar_note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}
