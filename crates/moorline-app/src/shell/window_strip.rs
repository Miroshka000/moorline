use super::window_buttons;
use gpui::{
    AnyElement, App, Hsla, IntoElement, ParentElement as _, Pixels, Styled as _, Window, div, px,
};
use gpui_component::{ActiveTheme as _, TitleBar, h_flex};

/// Height of the strip on top of the window.
pub const STRIP_HEIGHT: Pixels = px(38.);

/// The top of the window, which the app draws itself in place of a title bar: `content`, then
/// the window's own buttons. Its empty part moves the window.
pub fn window_strip(
    content: AnyElement,
    background: Hsla,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    TitleBar::new()
        .h(STRIP_HEIGHT)
        .pl_0()
        .border_b_0()
        // The component's own background is a gradient.
        .bg(background)
        .text_color(theme.muted_foreground)
        // It draws its own buttons only where the app does not.
        .window_controls(!cfg!(target_os = "windows"))
        .child(
            // Out of the bar's own layout, which grows with its content: many tabs would push
            // the window's buttons out of the window.
            h_flex()
                .absolute()
                .inset_0()
                .child(div().flex_1().min_w_0().h_full().child(content))
                .children(window_buttons(theme.list_hover, window)),
        )
}
