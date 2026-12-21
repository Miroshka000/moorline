use gpui::{
    AnimationExt as _, AnyElement, AnyView, App, AppContext as _, Context, CursorStyle, Empty,
    InteractiveElement as _, IntoElement, ParentElement, Pixels, Render,
    StatefulInteractiveElement as _, Styled, Window, div, px,
};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_ui_panels::look::appear;

/// Narrowest and widest the panel gets, and what it leaves the terminal at least.
pub const PANEL_WIDTHS: (Pixels, Pixels) = (px(320.), px(720.));
pub const TERMINAL_MIN: Pixels = px(360.);
/// Width of the strip along the panel's edge that takes a drag.
const EDGE_WIDTH: f32 = 7.;
/// How far the panel slides while it appears.
const SLIDE: f32 = 28.;

/// The panel's edge, while it is dragged to change its width.
#[derive(Debug, Clone, Copy)]
pub struct PanelEdge;

impl Render for PanelEdge {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// `width` as it fits a tab `room` pixels wide: the terminal keeps [`TERMINAL_MIN`], unless that
/// would make the panel narrower than its own least width.
pub fn fitting_width(width: Pixels, room: Pixels) -> Pixels {
    let widest = (room - TERMINAL_MIN)
        .max(PANEL_WIDTHS.0)
        .min(PANEL_WIDTHS.1);
    width.max(PANEL_WIDTHS.0).min(widest)
}

/// The right column: the panel of the focused host, or `empty` (a sentence) when the tab has no
/// host. It takes its place at once and its content slides in, so the terminal next to it is
/// resized once. Its left edge can be dragged; tests find it as `panel-edge`.
pub fn panel_column(
    width: Pixels,
    opening: usize,
    body: Option<AnyView>,
    empty: String,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let content = match body {
        Some(view) => view.into_any_element(),
        None => v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .p_4()
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(empty)
            .into_any_element(),
    };
    let sliding = div().relative().size_full().child(content).with_animation(
        ("panel-opens", opening),
        appear(),
        |content, share| content.left(px(SLIDE * (1. - share))).opacity(share),
    );
    let mark = theme.drag_border;
    let edge = div()
        .id("panel-edge")
        .debug_selector(|| "panel-edge".to_owned())
        .absolute()
        .left(px(-EDGE_WIDTH / 2.))
        .top_0()
        .bottom_0()
        .w(px(EDGE_WIDTH))
        .cursor(CursorStyle::ResizeLeftRight)
        .hover(move |edge| edge.bg(mark.opacity(0.5)))
        .on_drag(PanelEdge, |edge, _, _, cx| cx.new(|_| *edge));
    div()
        .id("context-panel")
        .relative()
        .w(width)
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(div().size_full().overflow_hidden().child(sliding))
        .child(edge)
        .into_any_element()
}

/// The panel of a column that was closed, over the terminal that has its place already: `shown`
/// of it still shows.
pub fn leaving_panel(view: AnyView, width: Pixels, shown: f32, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right(px(-SLIDE * (1. - shown)))
        .w(width)
        .occlude()
        .opacity(shown)
        .border_l_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(view)
        .child(div().absolute().inset_0().occlude())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_fits_next_to_a_usable_terminal() {
        let wide = px(1200.);
        assert_eq!(fitting_width(px(400.), wide), px(400.));
        assert_eq!(fitting_width(px(100.), wide), PANEL_WIDTHS.0);
        assert_eq!(fitting_width(px(2000.), wide), PANEL_WIDTHS.1);
        assert_eq!(fitting_width(px(600.), px(800.)), px(800.) - TERMINAL_MIN);
        let tiny = px(500.);
        assert_eq!(
            fitting_width(px(400.), tiny),
            PANEL_WIDTHS.0,
            "never thinner"
        );
    }
}
