use crate::theme::parse_accent;
use gpui::{App, Hsla};
use gpui_component::ActiveTheme as _;
use moorline_api::model::Host;

/// The host's own color (`#rrggbb` from its appearance), or the theme's muted color.
pub fn host_color(host: &Host, cx: &App) -> Hsla {
    host.appearance
        .color
        .as_deref()
        .and_then(parse_accent)
        .unwrap_or(cx.theme().muted_foreground)
}
