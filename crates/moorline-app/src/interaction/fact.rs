use gpui::{App, Div, ParentElement as _, Styled as _, div, px};
use gpui_component::{ActiveTheme as _, h_flex};
use moorline_ui_panels::look::mono_text;

/// Width of the names, so the values stand under each other.
const NAME_WIDTH: f32 = 116.;

/// One fact a question is about: its name, and the value as a computer writes it. A fingerprint
/// is compared letter by letter, so the letters must not look alike.
pub fn fact(name: String, value: String, cx: &App) -> Div {
    h_flex()
        .items_baseline()
        .gap_3()
        .child(
            div()
                .flex_none()
                .w(px(NAME_WIDTH))
                .text_color(cx.theme().muted_foreground)
                .child(name),
        )
        .child(mono_text(value, cx).flex_1().whitespace_normal())
}
