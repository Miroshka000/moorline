//! One setting as every page shows it.

use gpui::{AnyElement, App, Div, IntoElement, ParentElement as _, Styled as _, Window, div};
use gpui_component::ActiveTheme as _;
use gpui_component::switch::Switch;
use gpui_component::{h_flex, v_flex};
use moorline_ui_panels::look::field;

/// Its name, the control, and under it what the choice means.
pub fn setting(name: String, control: impl IntoElement, hint: Option<String>, cx: &App) -> Div {
    field(name, h_flex().child(control), None, cx).children(hint.map(|hint| hint_text(hint, cx)))
}

/// A setting that is on or off: the switch carries its name.
pub fn switch_setting(
    id: &'static str,
    name: String,
    on: bool,
    hint: Option<String>,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let switch = Switch::new(id)
        .checked(on)
        .label(name)
        .on_click(move |on: &bool, window, cx| on_change(*on, window, cx));
    v_flex()
        .gap_1()
        .child(h_flex().child(switch))
        .children(hint.map(|hint| hint_text(hint, cx)))
}

/// A quiet sentence under a control.
pub fn hint_text(text: String, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// A framed list inside a form; `None` for an empty one.
pub fn row_box(rows: Vec<AnyElement>, cx: &App) -> Option<Div> {
    let theme = cx.theme();
    (!rows.is_empty()).then(|| {
        v_flex()
            .w_full()
            .overflow_hidden()
            .rounded(theme.radius)
            .border_1()
            // Every row has a line under it.
            .border_b_0()
            .border_color(theme.border)
            .children(rows)
    })
}
